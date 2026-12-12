//! Functions as values. A value is 1 real that holds the bits of the
//! address of a block of the C runtime. The block has the address of the
//! code and a copy of each name of the code around the function that the
//! function uses, and it counts the values that use it. The code takes
//! the value itself as its first real, then the values of the call.

use std::collections::HashMap;

use cranelift::{
    codegen::ir::{self, MemFlagsData},
    prelude::{AbiParam, FunctionBuilder, FunctionBuilderContext, InstBuilder, Value},
};
use cranelift_module::{FuncId, Linkage, Module};
use cranelift_object::ObjectModule;

use super::{
    Frame, Generator,
    heap::{Kind, Named, import},
    real_signature, refused,
};
use crate::{
    error::Error,
    typed::{Expr, Function, Type, size},
};

/// The byte of a block the address of its code stands at.
const CODE: i32 = 8;
/// The byte of a block its copies start at.
const COPIES: i64 = 24;
const BYTES: i64 = 8;

/// The functions of the C runtime for function values.
pub(super) struct ClosureCalls {
    new: FuncId,
    pub(super) retain: FuncId,
    pub(super) release: FuncId,
}

impl ClosureCalls {
    pub(super) fn declare(module: &mut ObjectModule, named: &mut Named) -> Result<Self, Error> {
        use Kind::Address as A;
        Ok(Self {
            new: import(module, named, "math_rt_closure_new", &[A, A, A], &[A])?,
            retain: import(module, named, "math_rt_closure_retain", &[A], &[])?,
            release: import(module, named, "math_rt_closure_release", &[A], &[])?,
        })
    }
}

/// The functions that drop the copies of a function value, which the
/// runtime calls when it frees the value. Each is for the types of the
/// copies in their order.
pub(super) struct Drops {
    by_types: HashMap<Vec<Type>, FuncId>,
    /// The types in the order their functions were declared. Each still
    /// needs its code.
    order: Vec<Vec<Type>>,
}

impl Drops {
    pub(super) fn new() -> Self {
        Self {
            by_types: HashMap::new(),
            order: Vec::new(),
        }
    }
}

impl Generator<'_> {
    /// A function as a value: a new block with the code of the function
    /// `symbol` and a copy of each of `captures`.
    pub(super) fn closure(
        &mut self,
        symbol: &str,
        captures: &[Expr],
        frame: &mut Frame,
    ) -> Result<Vec<Value>, Error> {
        let Some(&id) = self.ids.get(symbol) else {
            return Err(refused());
        };
        let mut copies = Vec::new();
        let waiting = frame.waiting.len();
        for capture in captures {
            let values = self.value(capture, frame)?;
            self.wait(capture.ty, &values, frame);
            copies.extend(values);
        }
        frame.waiting.truncate(waiting);
        let types: Vec<Type> = captures.iter().map(|capture| capture.ty).collect();
        let drop = self.drop_address(&types, frame)?;
        let address = self.address();
        let callee = self.module.declare_func_in_func(id, frame.builder.func);
        let code = frame.builder.ins().func_addr(address, callee);
        let count = frame.builder.ins().iconst(address, copies.len() as i64);
        let block = self.call(self.closures.new, &[code, drop, count], frame)[0];
        let place = frame.builder.ins().iadd_imm_s(block, COPIES);
        self.store(place, &copies, frame);
        Ok(vec![self.real_of(block, frame)])
    }

    /// A call of a function that a value holds. A value the call takes
    /// from a local is lent to it, any other one is dropped after it.
    pub(super) fn call_value(
        &mut self,
        function: &Expr,
        args: &[Expr],
        ty: Type,
        frame: &mut Frame,
    ) -> Result<Vec<Value>, Error> {
        let (held, owned) = self.operand(function, frame)?;
        let Some(&real) = held.first() else {
            return Err(refused());
        };
        let waiting = frame.waiting.len();
        if owned {
            self.wait(function.ty, &held, frame);
        }
        let mut values = Vec::new();
        let mut taken = Vec::new();
        for arg in args {
            let (reals, own) = self.operand(arg, frame)?;
            values.extend(reals.iter().copied());
            if own {
                self.wait(arg.ty, &reals, frame);
                // A parameter of a heap takes it, the function drops it.
                if !matches!(arg.ty, Type::Heap(_)) {
                    taken.push((arg.ty, reals));
                }
            }
        }
        frame.waiting.truncate(waiting);
        let results = size(&self.program.structs, ty);
        let results = self.call_held(real, &values, results, frame);
        for (ty, reals) in taken {
            self.release(ty, &reals, frame);
        }
        self.done_with(function.ty, &held, owned, frame);
        Ok(results)
    }

    /// Calls the code of the function value that the real `held` holds,
    /// with these reals behind the value itself. `results` says how many
    /// reals the code gives.
    pub(super) fn call_held(
        &mut self,
        held: Value,
        args: &[Value],
        results: usize,
        frame: &mut Frame,
    ) -> Vec<Value> {
        let block = self.pointer(held, frame);
        let address = self.address();
        let code = frame
            .builder
            .ins()
            .load(address, MemFlagsData::trusted(), block, CODE);
        let mut values = vec![held];
        values.extend_from_slice(args);
        let signature = real_signature(&self.module, values.len(), results);
        let signature = frame.builder.import_signature(signature);
        let call = frame.builder.ins().call_indirect(signature, code, &values);
        frame.builder.inst_results(call).to_vec()
    }

    /// At the start of the code of a function value: each local that is
    /// a copy gets its value from the block of the value, the first local.
    /// It is a copy of its own, dropped at the end like every local that
    /// is no parameter.
    pub(super) fn take_copies(&mut self, function: &Function, frame: &mut Frame) {
        let Some(captures) = &function.captures else {
            return;
        };
        let Some(&itself) = frame.locals.first().and_then(|variables| variables.first()) else {
            return;
        };
        if captures.is_empty() {
            return;
        }
        let real = frame.builder.use_var(itself);
        let block = self.pointer(real, frame);
        let mut at = COPIES;
        for local in captures {
            let variables = frame.locals[*local].clone();
            let place = frame.builder.ins().iadd_imm_s(block, at);
            let values = self.load(place, variables.len(), frame);
            self.retain(function.locals[*local], &values, frame);
            frame.write(&variables, &values);
            at += variables.len() as i64 * BYTES;
        }
    }

    /// The address of the function that drops copies of these types, or
    /// 0 when none of them holds a list, a text or a function.
    fn drop_address(&mut self, types: &[Type], frame: &mut Frame) -> Result<Value, Error> {
        let address = self.address();
        if !types.iter().any(|ty| self.counted(*ty)) {
            return Ok(frame.builder.ins().iconst(address, 0));
        }
        let id = match self.drops.by_types.get(types) {
            Some(id) => *id,
            None => {
                let symbol = format!("math_value_drop_{}", self.drops.order.len());
                let mut signature = self.module.make_signature();
                signature.params.push(AbiParam::new(address));
                let id = self
                    .module
                    .declare_function(&symbol, Linkage::Local, &signature)
                    .map_err(Error::backend)?;
                self.ids.insert(symbol.clone(), id);
                self.symbols.insert(id.as_u32(), symbol);
                self.drops.by_types.insert(types.to_vec(), id);
                self.drops.order.push(types.to_vec());
                id
            }
        };
        let callee = self.module.declare_func_in_func(id, frame.builder.func);
        Ok(frame.builder.ins().func_addr(address, callee))
    }

    /// Makes the code of every function that drops copies.
    pub(super) fn define_drops(
        &mut self,
        builder_context: &mut FunctionBuilderContext,
    ) -> Result<(), Error> {
        for at in 0..self.drops.order.len() {
            let types = self.drops.order[at].clone();
            let id = self.drops.by_types[&types];
            let mut context = self.module.make_context();
            context.func.signature = self.module.make_signature();
            context
                .func
                .signature
                .params
                .push(AbiParam::new(self.address()));
            self.drop_code(&mut context.func, &types, builder_context);
            self.module
                .define_function(id, &mut context)
                .map_err(Error::backend)?;
        }
        Ok(())
    }

    /// The code that drops the copies at an address, which are of these
    /// types.
    fn drop_code(
        &mut self,
        code: &mut ir::Function,
        types: &[Type],
        builder_context: &mut FunctionBuilderContext,
    ) {
        let mut builder = FunctionBuilder::new(code, builder_context);
        let entry = builder.create_block();
        builder.append_block_params_for_function_params(entry);
        builder.switch_to_block(entry);
        builder.seal_block(entry);
        let address = builder.block_params(entry)[0];
        let mut frame = Frame::plain(builder);
        let structs = &self.program.structs;
        let widths: Vec<usize> = types.iter().map(|ty| size(structs, *ty)).collect();
        let values = self.load(address, widths.iter().sum(), &mut frame);
        let mut at = 0;
        for (ty, width) in types.iter().zip(widths) {
            self.release(*ty, &values[at..at + width], &mut frame);
            at += width;
        }
        frame.builder.ins().return_(&[]);
        frame.builder.finalize(self.module.target_config());
    }
}

//! Functions as values. A value is the address of a block of the C
//! runtime: a count of the values that use it, the address of the table of
//! its function, then a copy of each name of the code around the function
//! that the function uses. The table holds the address of the code, the
//! function that drops the copies and the bytes of the copies. The code
//! takes the value itself first, then the values of the call.

use std::collections::HashMap;

use cranelift::{
    codegen::ir::{self, MemFlagsData},
    prelude::{AbiParam, FunctionBuilder, FunctionBuilderContext, InstBuilder, Value, types},
};
use cranelift_module::{DataDescription, DataId, FuncId, Linkage, Module};
use cranelift_object::ObjectModule;

use super::{
    Frame, Generator,
    heap::{Arg, Named, import},
    kinds_signature, refused, refused_code,
};
use crate::{
    error::Error,
    layout::{Kind, tuple},
    typed::{Expr, Function, Type},
};

/// The byte of a block the address of its table stands at.
const TABLE: i32 = 0;
/// The byte of a block its copies start at.
const COPIES: i64 = 8;

/// The functions of the C runtime for function values.
pub(super) struct ClosureCalls {
    new: FuncId,
    pub(super) clone: FuncId,
    pub(super) release: FuncId,
}

impl ClosureCalls {
    pub(super) fn declare(module: &mut ObjectModule, named: &mut Named) -> Result<Self, Error> {
        use Arg::Address as A;
        Ok(Self {
            new: import(module, named, "math_rt_closure_new", &[A], &[A])?,
            clone: import(module, named, "math_rt_closure_clone", &[A], &[A])?,
            release: import(module, named, "math_rt_closure_release", &[A], &[])?,
        })
    }
}

/// The functions that drop the copies of a function value, which the
/// runtime calls when it frees the value. Each is for the types of the
/// copies in their order.
pub(super) struct Drops {
    /// The function that drops copies and the one that copies them where
    /// they stand, by their types and the ones that are lent.
    by_types: HashMap<(Vec<Type>, Vec<bool>), (FuncId, FuncId)>,
    /// The types in the order their functions were declared. Each still
    /// needs its code.
    order: Vec<(Vec<Type>, Vec<bool>)>,
    /// The table of each function with the types of its copies.
    tables: HashMap<(String, Vec<Type>, Vec<bool>), DataId>,
}

impl Drops {
    pub(super) fn new() -> Self {
        Self {
            by_types: HashMap::new(),
            order: Vec::new(),
            tables: HashMap::new(),
        }
    }
}

impl Generator<'_> {
    /// A function as a value: a new block with the table of the function
    /// `symbol` and a copy of each of `captures`. A copy that `lent` marks
    /// holds the bits of a name that stays where it is.
    pub(super) fn closure(
        &mut self,
        symbol: &str,
        captures: &[Expr],
        lent: &[bool],
        frame: &mut Frame,
    ) -> Result<Vec<Value>, Error> {
        let mut copies = Vec::new();
        let waiting = frame.waiting.len();
        for (capture, lent) in captures.iter().zip(lent) {
            if *lent {
                copies.push(self.operand(capture, frame)?.0);
                continue;
            }
            let values = self.value(capture, frame)?;
            self.wait(capture.ty, &values, frame);
            copies.push(values);
        }
        frame.waiting.truncate(waiting);
        let types: Vec<Type> = captures.iter().map(|capture| capture.ty).collect();
        let table = self.closure_table(symbol, &types, lent, frame)?;
        let block = self.call(self.closures.new, &[table], frame)[0];
        let layout = tuple(&self.program.structs, &types);
        let mut at = 0;
        for (ty, values) in types.iter().zip(&copies) {
            let start = layout.parts.get(at).map_or(0, |part| part.offset);
            let place = frame
                .builder
                .ins()
                .iadd_imm_s(block, COPIES + i64::from(start));
            self.store(*ty, place, values, frame);
            at += values.len();
        }
        Ok(vec![block])
    }

    /// The address of the table of the function `symbol` with copies of
    /// these types.
    fn closure_table(
        &mut self,
        symbol: &str,
        types: &[Type],
        lent: &[bool],
        frame: &mut Frame,
    ) -> Result<Value, Error> {
        let key = (symbol.to_string(), types.to_vec(), lent.to_vec());
        let id = match self.drops.tables.get(&key) {
            Some(id) => *id,
            None => {
                let Some(&code) = self.ids.get(symbol) else {
                    return Err(refused());
                };
                let helpers = self.drop_id(types, lent)?;
                let size = i64::from(tuple(&self.program.structs, types).size);
                let mut bytes = vec![0; 16];
                bytes.extend_from_slice(&size.to_ne_bytes());
                bytes.extend_from_slice(&[0; 8]);
                let mut data = DataDescription::new();
                data.define(bytes.into_boxed_slice());
                let reference = self.module.declare_func_in_data(code, &mut data);
                data.write_function_addr(0, reference);
                if let Some((drop, clone)) = helpers {
                    let reference = self.module.declare_func_in_data(drop, &mut data);
                    data.write_function_addr(8, reference);
                    let reference = self.module.declare_func_in_data(clone, &mut data);
                    data.write_function_addr(24, reference);
                }
                let id = self
                    .module
                    .declare_anonymous_data(false, false)
                    .map_err(Error::backend)?;
                self.module.define_data(id, &data).map_err(Error::backend)?;
                self.drops.tables.insert(key, id);
                id
            }
        };
        let global = self.module.declare_data_in_func(id, frame.builder.func);
        Ok(frame.builder.ins().symbol_value(types::I64, global))
    }

    /// A call of a function that a value holds. A value the call takes
    /// from a local is lent to it, any other one is dropped after it.
    pub(super) fn call_value(
        &mut self,
        function: &Expr,
        args: &[Expr],
        frame: &mut Frame,
    ) -> Result<Vec<Value>, Error> {
        let (held, owned) = self.operand(function, frame)?;
        let (Some(&block), Type::Function(made)) = (held.first(), function.ty) else {
            return Err(refused());
        };
        let waiting = frame.waiting.len();
        if owned {
            self.wait(function.ty, &held, frame);
        }
        let mut values = Vec::new();
        let mut taken = Vec::new();
        for arg in args {
            let (parts, own) = self.operand(arg, frame)?;
            values.extend(parts.iter().copied());
            if own {
                self.wait(arg.ty, &parts, frame);
                // A parameter of a heap takes it, the function drops it.
                if !matches!(arg.ty, Type::Heap(_)) {
                    taken.push((arg.ty, parts));
                }
            }
        }
        frame.waiting.truncate(waiting);
        let results = self.call_held(block, &values, made, frame);
        for (ty, parts) in taken {
            self.release(ty, &parts, frame);
        }
        self.done_with(function.ty, &held, owned, frame);
        Ok(results)
    }

    /// Calls the code of the function value `block` of the function type at
    /// `made` in `Program::callables`, with these parts behind the value
    /// itself.
    pub(super) fn call_held(
        &mut self,
        block: Value,
        args: &[Value],
        made: usize,
        frame: &mut Frame,
    ) -> Vec<Value> {
        let (takes, gives) = self.program.callables[made].clone();
        self.call_with(block, args, &takes, gives, frame)
    }

    /// Calls the code of the function value `block`, which takes values of
    /// the types `takes` and gives one of the type `gives`.
    pub(super) fn call_with(
        &mut self,
        block: Value,
        args: &[Value],
        takes: &[Type],
        gives: Type,
        frame: &mut Frame,
    ) -> Vec<Value> {
        let flags = MemFlagsData::trusted();
        let table = frame.builder.ins().load(types::I64, flags, block, TABLE);
        let code = frame.builder.ins().load(types::I64, flags, table, 0);
        let mut values = vec![block];
        values.extend_from_slice(args);
        let mut params = vec![Kind::I64];
        params.extend(self.kinds_of(takes));
        let signature = kinds_signature(&self.module, &params, &self.kinds(gives));
        let signature = frame.builder.import_signature(signature);
        let call = frame.builder.ins().call_indirect(signature, code, &values);
        frame.builder.inst_results(call).to_vec()
    }

    /// At the start of the code of a function value: each local that is
    /// a copy gets its value from the block of the value, the first local.
    /// The value stays in the block, so the call never drops the local.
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
        let block = frame.builder.use_var(itself);
        let types: Vec<Type> = captures
            .iter()
            .map(|local| function.locals[*local])
            .collect();
        let layout = tuple(&self.program.structs, &types);
        let mut at = 0;
        for (local, ty) in captures.iter().zip(&types) {
            let variables = frame.locals[*local].clone();
            let start = layout.parts.get(at).map_or(0, |part| part.offset);
            let place = frame
                .builder
                .ins()
                .iadd_imm_s(block, COPIES + i64::from(start));
            let values = self.load(*ty, place, frame);
            frame.write(&variables, &values);
            at += variables.len();
        }
    }

    /// The function that drops copies of these types, None when none of
    /// them holds a list, a text or a function.
    fn drop_id(
        &mut self,
        types: &[Type],
        lent: &[bool],
    ) -> Result<Option<(FuncId, FuncId)>, Error> {
        let owned = types
            .iter()
            .zip(lent)
            .any(|(ty, lent)| !lent && self.counted(*ty));
        if !owned {
            return Ok(None);
        }
        let key = (types.to_vec(), lent.to_vec());
        if let Some(ids) = self.drops.by_types.get(&key) {
            return Ok(Some(*ids));
        }
        let number = self.drops.order.len();
        let mut made = Vec::new();
        for word in ["drop", "clone"] {
            let symbol = format!("math_value_{word}_{number}");
            let mut signature = self.module.make_signature();
            signature.params.push(AbiParam::new(types::I64));
            let id = self
                .module
                .declare_function(&symbol, Linkage::Local, &signature)
                .map_err(Error::backend)?;
            self.ids.insert(symbol.clone(), id);
            self.symbols.insert(id.as_u32(), symbol);
            made.push(id);
        }
        let ids = (made[0], made[1]);
        self.drops.by_types.insert(key.clone(), ids);
        self.drops.order.push(key);
        Ok(Some(ids))
    }

    /// Makes the code of every function that drops copies.
    pub(super) fn define_drops(
        &mut self,
        builder_context: &mut FunctionBuilderContext,
    ) -> Result<(), Error> {
        for at in 0..self.drops.order.len() {
            let key = self.drops.order[at].clone();
            let (drop, clone) = self.drops.by_types[&key];
            let (types, lent) = key;
            for (id, up) in [(drop, false), (clone, true)] {
                let mut context = self.module.make_context();
                context.func.signature = self.module.make_signature();
                context
                    .func
                    .signature
                    .params
                    .push(AbiParam::new(types::I64));
                self.drop_code(&mut context.func, &types, &lent, up, builder_context);
                self.module
                    .define_function(id, &mut context)
                    .map_err(|error| refused_code(error, &context.func))?;
            }
        }
        Ok(())
    }

    /// The code that drops the copies at an address, which are of these
    /// types, or with `up` copies them where they stand. A copy `lent`
    /// marks is the value of a name that stays where it is, so it is left.
    fn drop_code(
        &mut self,
        code: &mut ir::Function,
        types: &[Type],
        lent: &[bool],
        up: bool,
        builder_context: &mut FunctionBuilderContext,
    ) {
        let mut builder = FunctionBuilder::new(code, builder_context);
        let entry = builder.create_block();
        builder.append_block_params_for_function_params(entry);
        builder.switch_to_block(entry);
        builder.seal_block(entry);
        let address = builder.block_params(entry)[0];
        let mut frame = Frame::plain(builder);
        let layout = tuple(&self.program.structs, types);
        let mut at = 0;
        for (ty, lent) in types.iter().zip(lent) {
            let count = self.layout(*ty).parts.len();
            if *lent {
                at += count;
                continue;
            }
            let start = layout.parts.get(at).map_or(0, |part| part.offset);
            let values = self.load_at(*ty, address, start, &mut frame);
            if up {
                let copy = self.cloned(*ty, &values, &mut frame);
                let place = frame.builder.ins().iadd_imm_s(address, i64::from(start));
                self.store(*ty, place, &copy, &mut frame);
            } else {
                self.release(*ty, &values, &mut frame);
            }
            at += count;
        }
        frame.builder.ins().return_(&[]);
        frame.builder.finalize(self.module.target_config());
    }
}

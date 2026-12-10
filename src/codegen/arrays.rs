//! The built in methods of an array. The C runtime does the ones that
//! need only the elements as they lie in memory. A method that takes a
//! function is a loop of the program itself, which calls the function for
//! each element.

use std::collections::HashMap;

use cranelift::{
    codegen::ir,
    prelude::{
        AbiParam, FloatCC, FunctionBuilder, FunctionBuilderContext, InstBuilder, IntCC, Signature,
        Value, types,
    },
};
use cranelift_module::{FuncId, Linkage, Module};
use cranelift_object::ObjectModule;

use super::{
    Frame, Generator,
    heap::{Kind, Named, import},
    refused,
};
use crate::{
    error::Error,
    typed::{ArrayOp, Expr, Place, Type, size},
};

/// The functions of the C runtime for the methods of an array.
pub(super) struct ArrayCalls {
    remove_at: FuncId,
    insert_at: FuncId,
    pop: FuncId,
    /// The first or the last element.
    edge: FuncId,
    index_of: FuncId,
    slice: FuncId,
    sorted: FuncId,
    sorted_by: FuncId,
    reversed: FuncId,
    join: FuncId,
}

impl ArrayCalls {
    pub(super) fn declare(module: &mut ObjectModule, named: &mut Named) -> Result<Self, Error> {
        use Kind::{Address as A, Real as R, Whole as W};
        let mut add = |symbol, params: &[Kind], results: &[Kind]| {
            import(module, named, symbol, params, results)
        };
        Ok(Self {
            remove_at: add("math_rt_remove_at", &[A, R], &[])?,
            insert_at: add("math_rt_insert_at", &[A, R], &[A])?,
            pop: add("math_rt_pop", &[A], &[A])?,
            edge: add("math_rt_edge", &[A, W], &[A])?,
            index_of: add("math_rt_index_of", &[A, A, A], &[R])?,
            slice: add("math_rt_slice", &[A, R, R], &[A])?,
            sorted: add("math_rt_sorted", &[A, W], &[A])?,
            sorted_by: add("math_rt_sorted_by", &[A, A, A], &[A])?,
            reversed: add("math_rt_reversed", &[A], &[A])?,
            join: add("math_rt_texts_join", &[A, A], &[A])?,
        })
    }
}

/// The functions the runtime asks while it sorts by a function of the
/// program, 1 for each element type. Each takes the function value and
/// the addresses of 2 elements, and says if the first one goes in front.
pub(super) struct Lesses {
    by_type: HashMap<Type, FuncId>,
    /// The types in the order their functions were declared. Each still
    /// needs its code.
    order: Vec<Type>,
}

impl Lesses {
    pub(super) fn new() -> Self {
        Self {
            by_type: HashMap::new(),
            order: Vec::new(),
        }
    }
}

/// The number the runtime knows the order of an element type by. None for
/// a type `sorted` has no order for.
fn order(element: Type) -> Option<i64> {
    match element {
        Type::Real | Type::Float32 => Some(0),
        Type::Whole(whole) => Some(match (whole.wide(), whole.signed) {
            (false, true) => 1,
            (false, false) => 2,
            (true, true) => 3,
            (true, false) => 4,
        }),
        Type::Text => Some(5),
        _ => None,
    }
}

impl Generator<'_> {
    /// A built in method of an array, which is the first of `args`.
    pub(super) fn array_builtin(
        &mut self,
        op: ArrayOp,
        args: &[Expr],
        changed: Option<&Place>,
        ty: Type,
        frame: &mut Frame,
    ) -> Result<Vec<Value>, Error> {
        let [list_expr, rest @ ..] = args else {
            return Err(refused());
        };
        let Type::Array(at) = list_expr.ty else {
            return Err(refused());
        };
        let element = self.program.arrays[at];
        if let Some(place) = changed {
            return self.array_change(op, rest, place, element, ty, frame);
        }
        let (list, owned) = self.operand(list_expr, frame)?;
        let waiting = frame.waiting.len();
        if owned {
            self.wait(list_expr.ty, &list, frame);
        }
        let pointer = self.pointer(list[0], frame);
        let result = match (op, rest) {
            (ArrayOp::First | ArrayOp::Last, []) => {
                let last = i64::from(op == ArrayOp::Last);
                let last = frame.builder.ins().iconst(types::I64, last);
                let found = self.call(self.arrays.edge, &[pointer, last], frame)[0];
                let missing = frame.builder.ins().icmp_imm_s(IntCC::Equal, found, 0);
                self.optional(found, missing, element, ty, true, frame)
            }
            (ArrayOp::Sorted, []) => {
                let kind = order(element).ok_or_else(refused)?;
                let kind = frame.builder.ins().iconst(types::I64, kind);
                self.made(self.arrays.sorted, &[pointer, kind], frame)
            }
            (ArrayOp::Reversed, []) => self.made(self.arrays.reversed, &[pointer], frame),
            (ArrayOp::Contains | ArrayOp::IndexOf, [value]) => {
                self.index_of(op, pointer, value, element, frame)?
            }
            (ArrayOp::Slice, [from, to]) => {
                let from = self.index(from, frame)?;
                let to = self.index(to, frame)?;
                self.made(self.arrays.slice, &[pointer, from, to], frame)
            }
            (ArrayOp::Join, [separator]) => {
                let (text, own) = self.operand(separator, frame)?;
                let between = self.pointer(text[0], frame);
                let joined = self.made(self.arrays.join, &[pointer, between], frame);
                self.done_with(separator.ty, &text, own, frame);
                joined
            }
            (ArrayOp::SortedBy, [function]) => {
                let (held, own) = self.operand(function, frame)?;
                let less = self.less_address(element, frame)?;
                let closure = self.pointer(held[0], frame);
                let sorted = self.made(self.arrays.sorted_by, &[pointer, less, closure], frame);
                self.done_with(function.ty, &held, own, frame);
                sorted
            }
            (
                ArrayOp::Map | ArrayOp::Filter | ArrayOp::Find | ArrayOp::Any | ArrayOp::All,
                [function],
            ) => self.each_element(op, pointer, function, element, ty, frame)?,
            (ArrayOp::Fold, [start, function]) => {
                self.fold(pointer, start, function, element, ty, frame)?
            }
            _ => return Err(refused()),
        };
        frame.waiting.truncate(waiting);
        self.done_with(list_expr.ty, &list, owned, frame);
        Ok(result)
    }

    /// The value a runtime function makes: a new list or a new text.
    fn made(&mut self, function: FuncId, args: &[Value], frame: &mut Frame) -> Vec<Value> {
        let made = self.call(function, args, frame)[0];
        vec![self.real_of(made, frame)]
    }

    /// `remove`, `insert` or `pop`, which change the array at `place`.
    /// The values of the call are computed in front of the change.
    fn array_change(
        &mut self,
        op: ArrayOp,
        rest: &[Expr],
        place: &Place,
        element: Type,
        ty: Type,
        frame: &mut Frame,
    ) -> Result<Vec<Value>, Error> {
        let index = match rest.first() {
            Some(index) => Some(self.index(index, frame)?),
            None => None,
        };
        let value = match rest.get(1) {
            Some(value) => Some(self.value(value, frame)?),
            None => None,
        };
        let spot = self.reach(place, false, frame)?;
        let old = self.read_spot(&spot, frame);
        let pointer = self.pointer(old[0], frame);
        let list = self.call(self.heap.unique, &[pointer], frame)[0];
        let real = self.real_of(list, frame);
        self.write_spot(&spot, &[real], frame);
        match (op, index, value) {
            (ArrayOp::Remove, Some(index), None) => {
                self.call(self.arrays.remove_at, &[list, index], frame);
                Ok(Vec::new())
            }
            // The array takes the new value over.
            (ArrayOp::Insert, Some(index), Some(value)) => {
                let slot = self.call(self.arrays.insert_at, &[list, index], frame)[0];
                self.store(slot, &value, frame);
                Ok(Vec::new())
            }
            // The value moves out of the array, so it is not counted up.
            (ArrayOp::Pop, None, None) => {
                let slot = self.call(self.arrays.pop, &[list], frame)[0];
                let missing = frame.builder.ins().icmp_imm_s(IntCC::Equal, slot, 0);
                Ok(self.optional(slot, missing, element, ty, false, frame))
            }
            _ => Err(refused()),
        }
    }

    /// `contains` or `index_of`: the runtime looks for the first element
    /// that is the same as a value.
    fn index_of(
        &mut self,
        op: ArrayOp,
        list: Value,
        value: &Expr,
        element: Type,
        frame: &mut Frame,
    ) -> Result<Vec<Value>, Error> {
        let wanted = self.value(value, frame)?;
        let place = self.in_memory(&wanted, frame);
        let [_, same] = self.key_addresses(element, frame)?;
        let index = self.call(self.arrays.index_of, &[list, place, same], frame)[0];
        self.release(value.ty, &wanted, frame);
        let zero = frame.builder.ins().f64const(0.0);
        let one = frame.builder.ins().f64const(1.0);
        let found = frame
            .builder
            .ins()
            .fcmp(FloatCC::GreaterThanOrEqual, index, zero);
        if op == ArrayOp::Contains {
            return Ok(vec![frame.builder.ins().select(found, one, zero)]);
        }
        // `Some` is case 0 of `Option` and `None` case 1.
        let whole = Self::counted_whole(index, frame);
        let case = frame.builder.ins().select(found, zero, one);
        Ok(vec![case, frame.builder.ins().select(found, whole, zero)])
    }

    /// A new array of elements of the type `element`, with room for
    /// `count` of them, which the caller fills.
    fn new_array(
        &mut self,
        element: Type,
        count: Value,
        frame: &mut Frame,
    ) -> Result<Value, Error> {
        let [retain, release] = self.helper_addresses(element, frame)?;
        let width = size(&self.program.structs, element);
        let width = frame.builder.ins().iconst(self.address(), width as i64);
        let list = self.call(self.heap.array_new, &[width, count, retain, release], frame)[0];
        Ok(self.real_of(list, frame))
    }

    /// `map`, `filter`, `find`, `any` or `all`: a loop that calls a
    /// function for each element of the array at `list`. `ty` is the type
    /// of what the method gives.
    fn each_element(
        &mut self,
        op: ArrayOp,
        list: Value,
        function: &Expr,
        element: Type,
        ty: Type,
        frame: &mut Frame,
    ) -> Result<Vec<Value>, Error> {
        let (held, own) = self.operand(function, frame)?;
        let (Some(&code), Type::Function(made)) = (held.first(), function.ty) else {
            return Err(refused());
        };
        let structs = &self.program.structs;
        let width = size(structs, element);
        let gives = size(structs, self.program.callables[made].1);
        let reals = size(structs, ty);
        let address = self.address();
        let zero = frame.builder.ins().f64const(0.0);
        let one = frame.builder.ins().f64const(1.0);
        // What the method gives when the array has no element.
        let start = match (op, ty) {
            (ArrayOp::Map, Type::Array(at)) => {
                let count = self.call(self.heap.count, &[list], frame)[0];
                let count = frame.builder.ins().fcvt_to_sint_sat(address, count);
                vec![self.new_array(self.program.arrays[at], count, frame)?]
            }
            (ArrayOp::Filter, _) => {
                let none = frame.builder.ins().iconst(address, 0);
                vec![self.new_array(element, none, frame)?]
            }
            // `None` is case 1 of `Option`.
            (ArrayOp::Find, _) => {
                let mut row = vec![one];
                row.resize(reals, zero);
                row
            }
            (ArrayOp::Any, _) => vec![zero],
            (ArrayOp::All, _) => vec![one],
            _ => return Err(refused()),
        };
        let result = frame.variables(reals);
        frame.write(&result, &start);
        self.scan(list, frame, |generator, place, index, frame| {
            let item = generator.load(place, width, frame);
            let given = generator.call_held(code, &item, gives, frame);
            let Some(&answer) = given.first() else {
                return Err(refused());
            };
            let holds = frame.builder.ins().fcmp(FloatCC::NotEqual, answer, zero);
            match op {
                ArrayOp::Map => {
                    let made = frame.read(&result)[0];
                    let made = generator.pointer(made, frame);
                    let slot = generator.call(generator.heap.at, &[made, index], frame)[0];
                    generator.store(slot, &given, frame);
                    Ok(None)
                }
                ArrayOp::Any => {
                    frame.write(&result, &[answer]);
                    Ok(Some(holds))
                }
                ArrayOp::All => {
                    frame.write(&result, &[answer]);
                    Ok(Some(frame.builder.ins().bxor_imm_u(holds, 1)))
                }
                // `filter` and `find` keep a copy of an element the
                // function says `true` for.
                _ => {
                    let keep = frame.builder.create_block();
                    let after = frame.builder.create_block();
                    frame.builder.ins().brif(holds, keep, &[], after, &[]);
                    frame.builder.switch_to_block(keep);
                    frame.builder.seal_block(keep);
                    generator.retain(element, &item, frame);
                    if op == ArrayOp::Filter {
                        let made = frame.read(&result)[0];
                        let made = generator.pointer(made, frame);
                        let slot = generator.call(generator.heap.push, &[made], frame)[0];
                        generator.store(slot, &item, frame);
                    } else {
                        let mut row = vec![zero];
                        row.extend(item);
                        row.resize(reals, zero);
                        frame.write(&result, &row);
                    }
                    frame.builder.ins().jump(after, &[]);
                    frame.builder.switch_to_block(after);
                    frame.builder.seal_block(after);
                    Ok((op == ArrayOp::Find).then_some(holds))
                }
            }
        })?;
        self.done_with(function.ty, &held, own, frame);
        Ok(frame.read(&result))
    }

    /// `fold`: a loop that gives the value so far and each element to a
    /// function, which gives the next value. `ty` is the type of the value.
    fn fold(
        &mut self,
        list: Value,
        start: &Expr,
        function: &Expr,
        element: Type,
        ty: Type,
        frame: &mut Frame,
    ) -> Result<Vec<Value>, Error> {
        let first = self.value(start, frame)?;
        let waiting = frame.waiting.len();
        self.wait(ty, &first, frame);
        let (held, own) = self.operand(function, frame)?;
        frame.waiting.truncate(waiting);
        let Some(&code) = held.first() else {
            return Err(refused());
        };
        let width = size(&self.program.structs, element);
        let total = frame.variables(first.len());
        frame.write(&total, &first);
        self.scan(list, frame, |generator, place, _, frame| {
            let so_far = frame.read(&total);
            let mut values = so_far.clone();
            values.extend(generator.load(place, width, frame));
            let next = generator.call_held(code, &values, so_far.len(), frame);
            generator.release(ty, &so_far, frame);
            frame.write(&total, &next);
            Ok(None)
        })?;
        self.done_with(function.ty, &held, own, frame);
        Ok(frame.read(&total))
    }

    /// A loop over the elements of the array at `list`. `each` makes the
    /// code of 1 step, from the address of the element and its index. It
    /// can give a flag of the machine, and the loop ends when that holds.
    fn scan(
        &mut self,
        list: Value,
        frame: &mut Frame,
        mut each: impl FnMut(&mut Self, Value, Value, &mut Frame) -> Result<Option<Value>, Error>,
    ) -> Result<(), Error> {
        let count = self.call(self.heap.count, &[list], frame)[0];
        let index = frame.builder.declare_var(types::F64);
        let zero = frame.builder.ins().f64const(0.0);
        frame.builder.def_var(index, zero);
        let test = frame.builder.create_block();
        let inside = frame.builder.create_block();
        let step = frame.builder.create_block();
        let exit = frame.builder.create_block();
        frame.builder.ins().jump(test, &[]);
        frame.builder.switch_to_block(test);
        let at = frame.builder.use_var(index);
        let holds = frame.builder.ins().fcmp(FloatCC::LessThan, at, count);
        frame.builder.ins().brif(holds, inside, &[], exit, &[]);
        frame.builder.switch_to_block(inside);
        frame.builder.seal_block(inside);
        let address = self.call(self.heap.at, &[list, at], frame)[0];
        match each(self, address, at, frame)? {
            Some(stop) => frame.builder.ins().brif(stop, exit, &[], step, &[]),
            None => frame.builder.ins().jump(step, &[]),
        };
        frame.builder.switch_to_block(step);
        frame.builder.seal_block(step);
        let at = frame.builder.use_var(index);
        let one = frame.builder.ins().f64const(1.0);
        let next = frame.builder.ins().fadd(at, one);
        frame.builder.def_var(index, next);
        frame.builder.ins().jump(test, &[]);
        frame.builder.seal_block(test);
        frame.builder.switch_to_block(exit);
        frame.builder.seal_block(exit);
        Ok(())
    }

    /// What a function looks like that the runtime asks while it sorts.
    fn less_signature(&self) -> Signature {
        let mut signature = self.module.make_signature();
        let address = AbiParam::new(self.address());
        signature.params.extend([address, address, address]);
        signature.returns.push(AbiParam::new(types::I64));
        signature
    }

    /// The address of the function the runtime asks while it sorts
    /// elements of the type by a function of the program.
    fn less_address(&mut self, element: Type, frame: &mut Frame) -> Result<Value, Error> {
        let id = match self.lesses.by_type.get(&element) {
            Some(id) => *id,
            None => {
                let symbol = format!("math_value_less_{}", self.lesses.order.len());
                let signature = self.less_signature();
                let id = self
                    .module
                    .declare_function(&symbol, Linkage::Local, &signature)
                    .map_err(Error::backend)?;
                self.ids.insert(symbol.clone(), id);
                self.symbols.insert(id.as_u32(), symbol);
                self.lesses.by_type.insert(element, id);
                self.lesses.order.push(element);
                id
            }
        };
        let callee = self.module.declare_func_in_func(id, frame.builder.func);
        Ok(frame.builder.ins().func_addr(self.address(), callee))
    }

    /// Makes the code of every function the runtime asks while it sorts.
    pub(super) fn define_lesses(
        &mut self,
        builder_context: &mut FunctionBuilderContext,
    ) -> Result<(), Error> {
        for at in 0..self.lesses.order.len() {
            let element = self.lesses.order[at];
            let id = self.lesses.by_type[&element];
            let mut context = self.module.make_context();
            context.func.signature = self.less_signature();
            self.less_code(&mut context.func, element, builder_context);
            self.module
                .define_function(id, &mut context)
                .map_err(Error::backend)?;
        }
        Ok(())
    }

    /// The code that gives 2 elements at 2 addresses to a function value
    /// and says with 1 or 0 what the function gave.
    fn less_code(
        &mut self,
        code: &mut ir::Function,
        element: Type,
        builder_context: &mut FunctionBuilderContext,
    ) {
        let mut builder = FunctionBuilder::new(code, builder_context);
        let entry = builder.create_block();
        builder.append_block_params_for_function_params(entry);
        builder.switch_to_block(entry);
        builder.seal_block(entry);
        let taken = builder.block_params(entry).to_vec();
        let mut frame = Frame::plain(builder);
        let width = size(&self.program.structs, element);
        let held = self.real_of(taken[0], &mut frame);
        let mut values = self.load(taken[1], width, &mut frame);
        values.extend(self.load(taken[2], width, &mut frame));
        let given = self.call_held(held, &values, 1, &mut frame);
        let zero = frame.builder.ins().f64const(0.0);
        let holds = frame.builder.ins().fcmp(FloatCC::NotEqual, given[0], zero);
        let answer = frame.builder.ins().uextend(types::I64, holds);
        frame.builder.ins().return_(&[answer]);
        frame.builder.finalize(self.module.target_config());
    }
}

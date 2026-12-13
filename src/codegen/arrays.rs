//! The built in methods of an array. The C runtime does the ones that
//! need only the elements as they lie in memory. A method that takes a
//! function is a loop of the program itself, which calls the function for
//! each element.

use std::collections::HashMap;

use cranelift::{
    codegen::ir,
    prelude::{
        AbiParam, FunctionBuilder, FunctionBuilderContext, InstBuilder, IntCC, Signature, Value,
        types,
    },
};
use cranelift_module::{FuncId, Linkage, Module};
use cranelift_object::ObjectModule;

use super::{
    Frame, Generator,
    heap::{Arg, HEADER, Named, import},
    refused, refused_code,
};
use crate::{
    error::Error,
    typed::{ArrayOp, Expr, Place, Type},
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
    reserve: FuncId,
    shrink_to_fit: FuncId,
}

impl ArrayCalls {
    pub(super) fn declare(module: &mut ObjectModule, named: &mut Named) -> Result<Self, Error> {
        use Arg::{Address as A, Whole as W};
        let mut add = |symbol, params: &[Arg], results: &[Arg]| {
            import(module, named, symbol, params, results)
        };
        Ok(Self {
            remove_at: add("math_rt_remove_at", &[A, W, A], &[])?,
            insert_at: add("math_rt_insert_at", &[A, W, A], &[A])?,
            pop: add("math_rt_pop", &[A, A], &[A])?,
            edge: add("math_rt_edge", &[A, W, A], &[A])?,
            index_of: add("math_rt_index_of", &[A, A, A, A], &[W])?,
            slice: add("math_rt_slice", &[A, W, W, A], &[A])?,
            sorted: add("math_rt_sorted", &[A, W, A], &[A])?,
            sorted_by: add("math_rt_sorted_by", &[A, A, A, A], &[A])?,
            reversed: add("math_rt_reversed", &[A, A], &[A])?,
            join: add("math_rt_texts_join", &[A, A], &[A])?,
            reserve: add("math_rt_reserve", &[A, W, A], &[])?,
            shrink_to_fit: add("math_rt_shrink_to_fit", &[A, A], &[])?,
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

/// The number the runtime knows the order of an element type by. A whole
/// number of up to 64 bits has as many bytes as the table of the array
/// says. None for a type `sorted` has no order for.
fn order(element: Type) -> Option<i64> {
    match element {
        Type::Real => Some(0),
        Type::Float32 => Some(6),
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
            return self.array_change(op, rest, place, list_expr.ty, ty, frame);
        }
        let (list, owned) = self.operand(list_expr, frame)?;
        let waiting = frame.waiting.len();
        if owned {
            self.wait(list_expr.ty, &list, frame);
        }
        let pointer = list[0];
        let table = self.table(list_expr.ty, frame)?;
        let result = match (op, rest) {
            (ArrayOp::First | ArrayOp::Last, []) => {
                let last = i64::from(op == ArrayOp::Last);
                let last = frame.builder.ins().iconst(types::I64, last);
                let found = self.call(self.arrays.edge, &[pointer, last, table], frame)[0];
                let missing = frame.builder.ins().icmp_imm_s(IntCC::Equal, found, 0);
                self.optional(found, missing, element, ty, true, frame)
            }
            (ArrayOp::Sorted, []) => {
                let kind = order(element).ok_or_else(refused)?;
                let kind = frame.builder.ins().iconst(types::I64, kind);
                self.call(self.arrays.sorted, &[pointer, kind, table], frame)
            }
            (ArrayOp::Reversed, []) => self.call(self.arrays.reversed, &[pointer, table], frame),
            (ArrayOp::Contains | ArrayOp::IndexOf, [value]) => {
                self.index_of(op, (pointer, table), value, element, ty, frame)?
            }
            (ArrayOp::Slice, [from, to]) => {
                let from = self.index(from, frame)?;
                let to = self.index(to, frame)?;
                self.call(self.arrays.slice, &[pointer, from, to, table], frame)
            }
            (ArrayOp::Join, [separator]) => {
                let (text, own) = self.operand(separator, frame)?;
                let joined = self.call(self.arrays.join, &[pointer, text[0]], frame);
                self.done_with(separator.ty, &text, own, frame);
                joined
            }
            (ArrayOp::SortedBy, [function]) => {
                let (held, own) = self.operand(function, frame)?;
                let less = self.less_address(element, frame)?;
                let args = [pointer, less, held[0], table];
                let sorted = self.call(self.arrays.sorted_by, &args, frame);
                self.done_with(function.ty, &held, own, frame);
                sorted
            }
            (
                ArrayOp::Map | ArrayOp::Filter | ArrayOp::Find | ArrayOp::Any | ArrayOp::All,
                [function],
            ) => self.each_element(op, (pointer, list_expr.ty), function, element, ty, frame)?,
            (ArrayOp::Fold, [start, function]) => {
                self.fold(pointer, start, function, element, ty, frame)?
            }
            _ => return Err(refused()),
        };
        frame.waiting.truncate(waiting);
        self.done_with(list_expr.ty, &list, owned, frame);
        Ok(result)
    }

    /// `remove`, `insert`, `pop`, `reserve` or `shrink_to_fit`, which change
    /// the array of the type
    /// `list_type` at `place`. The values of the call are computed in front
    /// of the change.
    fn array_change(
        &mut self,
        op: ArrayOp,
        rest: &[Expr],
        place: &Place,
        list_type: Type,
        ty: Type,
        frame: &mut Frame,
    ) -> Result<Vec<Value>, Error> {
        let Type::Array(at) = list_type else {
            return Err(refused());
        };
        let element = self.program.arrays[at];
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
        let table = self.table(list_type, frame)?;
        let list = self.call(self.heap.unique, &[old[0], table], frame)[0];
        match (op, index, value) {
            (ArrayOp::Remove, Some(index), None) => {
                self.write_spot(&spot, &[list], frame);
                self.call(self.arrays.remove_at, &[list, index, table], frame);
                Ok(Vec::new())
            }
            // The array takes the new value over.
            (ArrayOp::Insert, Some(index), Some(value)) => {
                let (moved, slot) =
                    self.growing(self.arrays.insert_at, list, &[index, table], frame);
                self.write_spot(&spot, &[moved], frame);
                self.store(element, slot[0], &value, frame);
                Ok(Vec::new())
            }
            (ArrayOp::Reserve, Some(count), None) => {
                let (moved, _) = self.growing(self.arrays.reserve, list, &[count, table], frame);
                self.write_spot(&spot, &[moved], frame);
                Ok(Vec::new())
            }
            (ArrayOp::ShrinkToFit, None, None) => {
                let (moved, _) = self.growing(self.arrays.shrink_to_fit, list, &[table], frame);
                self.write_spot(&spot, &[moved], frame);
                Ok(Vec::new())
            }
            // The value moves out of the array, so it is not counted up.
            (ArrayOp::Pop, None, None) => {
                self.write_spot(&spot, &[list], frame);
                let slot = self.call(self.arrays.pop, &[list, table], frame)[0];
                let missing = frame.builder.ins().icmp_imm_s(IntCC::Equal, slot, 0);
                Ok(self.optional(slot, missing, element, ty, false, frame))
            }
            _ => Err(refused()),
        }
    }

    /// `contains` or `index_of`: the runtime looks for the first element
    /// that is the same as a value. `ty` is what the method gives.
    fn index_of(
        &mut self,
        op: ArrayOp,
        (list, table): (Value, Value),
        value: &Expr,
        element: Type,
        ty: Type,
        frame: &mut Frame,
    ) -> Result<Vec<Value>, Error> {
        let wanted = self.value(value, frame)?;
        let place = self.in_memory(element, &wanted, frame);
        let same = self.same_address(element, frame)?;
        let index = self.call(self.arrays.index_of, &[list, place, same, table], frame)[0];
        self.release(value.ty, &wanted, frame);
        let found = frame
            .builder
            .ins()
            .icmp_imm_s(IntCC::SignedGreaterThanOrEqual, index, 0);
        if op == ArrayOp::Contains {
            return Ok(vec![found]);
        }
        let some = self.variant(ty, 0, &[index], frame);
        let none = self.variant(ty, 1, &[], frame);
        Ok(some
            .into_iter()
            .zip(none)
            .map(|(one, other)| frame.builder.ins().select(found, one, other))
            .collect())
    }

    /// A new array of the type `ty` with room for `count` elements, which
    /// the caller fills.
    fn new_array(&mut self, ty: Type, count: Value, frame: &mut Frame) -> Result<Value, Error> {
        let table = self.table(ty, frame)?;
        Ok(self.call(self.heap.array_new, &[count, table], frame)[0])
    }

    /// `map`, `filter`, `find`, `any` or `all`: a loop that calls a
    /// function for each element of the array `list` of the type
    /// `list_type`. `ty` is the type of what the method gives.
    fn each_element(
        &mut self,
        op: ArrayOp,
        (list, list_type): (Value, Type),
        function: &Expr,
        element: Type,
        ty: Type,
        frame: &mut Frame,
    ) -> Result<Vec<Value>, Error> {
        let (held, own) = self.operand(function, frame)?;
        let (Some(&code), Type::Function(made)) = (held.first(), function.ty) else {
            return Err(refused());
        };
        let gives = self.program.callables[made].1;
        // What the method gives when the array has no element.
        let start = match op {
            ArrayOp::Map => {
                let count = self.call(self.heap.count, &[list], frame)[0];
                vec![self.new_array(ty, count, frame)?]
            }
            ArrayOp::Filter => {
                let none = frame.builder.ins().iconst(types::I64, 0);
                vec![self.new_array(list_type, none, frame)?]
            }
            ArrayOp::Find => self.variant(ty, 1, &[], frame),
            ArrayOp::Any => vec![frame.builder.ins().iconst(types::I8, 0)],
            ArrayOp::All => vec![frame.builder.ins().iconst(types::I8, 1)],
            _ => return Err(refused()),
        };
        let result = self.variables(ty, frame);
        frame.write(&result, &start);
        let table = if op == ArrayOp::Filter {
            Some(self.table(list_type, frame)?)
        } else {
            None
        };
        let width = self.bytes(gives);
        self.over(element, list, frame, |generator, place, index, frame| {
            let item = generator.load(element, place, frame);
            let given = generator.call_held(code, &item, made, frame);
            let Some(&answer) = given.first() else {
                return Err(refused());
            };
            if op == ArrayOp::Map {
                let made = frame.read(&result)[0];
                let start = frame.builder.ins().imul_imm_s(index, width);
                let start = frame.builder.ins().iadd_imm_s(start, HEADER);
                let slot = frame.builder.ins().iadd(made, start);
                generator.store(gives, slot, &given, frame);
                return Ok(None);
            }
            // Every other method takes a function that gives a `Bool`.
            let holds = frame.builder.ins().icmp_imm_s(IntCC::NotEqual, answer, 0);
            match op {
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
                    if let Some(table) = table {
                        let made = frame.read(&result)[0];
                        let (moved, slot) =
                            generator.growing(generator.heap.push, made, &[table], frame);
                        frame.write(&result, &[moved]);
                        generator.store(element, slot[0], &item, frame);
                    } else {
                        let row = generator.variant(ty, 0, &item, frame);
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
        let (Some(&code), Type::Function(made)) = (held.first(), function.ty) else {
            return Err(refused());
        };
        let total = self.variables(ty, frame);
        frame.write(&total, &first);
        self.over(element, list, frame, |generator, place, _, frame| {
            let so_far = frame.read(&total);
            let mut values = so_far.clone();
            values.extend(generator.load(element, place, frame));
            let next = generator.call_held(code, &values, made, frame);
            generator.release(ty, &so_far, frame);
            frame.write(&total, &next);
            Ok(None)
        })?;
        self.done_with(function.ty, &held, own, frame);
        Ok(frame.read(&total))
    }

    /// What a function looks like that the runtime asks while it sorts.
    fn less_signature(&self) -> Signature {
        let mut signature = self.module.make_signature();
        let address = AbiParam::new(types::I64);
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
        Ok(frame.builder.ins().func_addr(types::I64, callee))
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
                .map_err(|error| refused_code(error, &context.func))?;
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
        let mut values = self.load(element, taken[1], &mut frame);
        values.extend(self.load(element, taken[2], &mut frame));
        let given = self.call_with(
            taken[0],
            &values,
            &[element, element],
            Type::Bool,
            &mut frame,
        );
        let answer = frame.builder.ins().uextend(types::I64, given[0]);
        frame.builder.ins().return_(&[answer]);
        frame.builder.finalize(self.module.target_config());
    }
}

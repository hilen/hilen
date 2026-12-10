//! Arrays and dictionaries. A value of either is 1 real that holds the bits
//! of the address of a list of the C runtime. The list counts the values
//! that use it, so a value that is read from a place counts it up, and a
//! value that is dropped counts it down. A list that 2 values use is copied
//! before a change.

use std::collections::HashMap;

use cranelift::{
    codegen::ir::{self, MemFlagsData},
    prelude::{
        AbiParam, FloatCC, FunctionBuilder, FunctionBuilderContext, InstBuilder, IntCC,
        StackSlotData, StackSlotKind, Value, types,
    },
};
use cranelift_module::{FuncId, Linkage, Module};
use cranelift_object::ObjectModule;

use super::{Frame, Generator, refused};
use crate::{
    error::Error,
    typed::{Builtin, Expr, Place, Type, size},
};

/// The functions of the C runtime for lists, by their symbols.
pub(super) struct Heap {
    pub(super) retain: FuncId,
    pub(super) release: FuncId,
    pub(super) unique: FuncId,
    pub(super) count: FuncId,
    pub(super) array_new: FuncId,
    data: FuncId,
    pub(super) at: FuncId,
    pub(super) push: FuncId,
    join: FuncId,
    dict_new: FuncId,
    pub(super) dict_slot: FuncId,
    dict_put: FuncId,
    dict_find: FuncId,
    pub(super) dict_at: FuncId,
    dict_remove: FuncId,
    pub(super) dict_keys: FuncId,
}

/// A kind of value a runtime function takes or gives.
#[derive(Clone, Copy)]
pub(super) enum Kind {
    Real,
    Address,
    /// A whole number of 64 bits, like a hash.
    Whole,
}

/// Functions of the runtime by their symbols.
pub(super) type Named = Vec<(&'static str, FuncId)>;

/// Declares a function of the runtime in the module and notes its symbol
/// in `named`, the list of every function a build can name.
pub(super) fn import(
    module: &mut ObjectModule,
    named: &mut Named,
    symbol: &'static str,
    params: &[Kind],
    results: &[Kind],
) -> Result<FuncId, Error> {
    let pointer = module.target_config().pointer_type();
    let kind = |kind: &Kind| match kind {
        Kind::Real => AbiParam::new(types::F64),
        Kind::Address => AbiParam::new(pointer),
        Kind::Whole => AbiParam::new(types::I64),
    };
    let mut signature = module.make_signature();
    signature.params.extend(params.iter().map(kind));
    signature.returns.extend(results.iter().map(kind));
    let id = module
        .declare_function(symbol, Linkage::Import, &signature)
        .map_err(Error::backend)?;
    named.push((symbol, id));
    Ok(id)
}

impl Heap {
    /// Declares the runtime functions for lists in the module, and notes
    /// them in `named`.
    pub(super) fn declare(module: &mut ObjectModule, named: &mut Named) -> Result<Self, Error> {
        use Kind::{Address as A, Real as R};
        let mut add = |symbol, params: &[Kind], results: &[Kind]| {
            import(module, named, symbol, params, results)
        };
        Ok(Self {
            retain: add("math_rt_retain", &[A], &[])?,
            release: add("math_rt_release", &[A], &[])?,
            unique: add("math_rt_unique", &[A], &[A])?,
            count: add("math_rt_count", &[A], &[R])?,
            array_new: add("math_rt_array_new", &[A, A, A, A], &[A])?,
            data: add("math_rt_data", &[A], &[A])?,
            at: add("math_rt_at", &[A, R], &[A])?,
            push: add("math_rt_push", &[A], &[A])?,
            join: add("math_rt_join", &[A, A], &[A])?,
            dict_new: add("math_rt_dict_new", &[A, A, A, A, A, A, A, A, A], &[A])?,
            dict_slot: add("math_rt_dict_slot", &[A, A], &[A])?,
            dict_put: add("math_rt_dict_put", &[A, A, A], &[])?,
            dict_find: add("math_rt_dict_find", &[A, A], &[A])?,
            dict_at: add("math_rt_dict_at", &[A, A], &[A])?,
            dict_remove: add("math_rt_dict_remove", &[A, A], &[])?,
            dict_keys: add("math_rt_dict_keys", &[A], &[A])?,
        })
    }
}

/// The 2 functions that count up and count down the lists inside 1 value
/// of a type, which the runtime calls for each element of a list.
pub(super) struct Helpers {
    by_type: HashMap<Type, (FuncId, FuncId)>,
    /// The types in the order their helpers were declared. Each still
    /// needs its code.
    order: Vec<Type>,
}

impl Helpers {
    pub(super) fn new() -> Self {
        Self {
            by_type: HashMap::new(),
            order: Vec::new(),
        }
    }
}

const BYTES: i64 = 8;

impl Generator<'_> {
    /// A value of the type holds a list, a text or a function somewhere,
    /// which counts the values that use it.
    pub(super) fn counted(&self, ty: Type) -> bool {
        let program = self.program;
        match ty {
            Type::Array(_) | Type::Dict(_) | Type::Text | Type::Function(_) => true,
            Type::Struct(index) => {
                let item = &program.structs[index];
                let fields = item.fields.iter().map(|field| field.ty);
                let cases = item.cases.iter().flat_map(|case| case.data.iter().copied());
                fields.chain(cases).any(|inner| self.counted(inner))
            }
            Type::Real
            | Type::Float32
            | Type::Whole(_)
            | Type::Bool
            | Type::Handle(_)
            | Type::Unit
            | Type::Unknown
            | Type::Open(_)
            | Type::Meta(_)
            | Type::Args(_) => false,
        }
    }

    pub(super) fn address(&self) -> types::Type {
        self.module.target_config().pointer_type()
    }

    /// The address a list value or a text holds.
    pub(super) fn pointer(&self, real: Value, frame: &mut Frame) -> Value {
        let address = self.address();
        frame
            .builder
            .ins()
            .bitcast(address, MemFlagsData::new(), real)
    }

    /// A list value that holds the address.
    pub(super) fn real_of(&self, pointer: Value, frame: &mut Frame) -> Value {
        frame
            .builder
            .ins()
            .bitcast(types::F64, MemFlagsData::new(), pointer)
    }

    pub(super) fn load(&self, address: Value, reals: usize, frame: &mut Frame) -> Vec<Value> {
        (0..reals)
            .map(|at| {
                let offset = i32::try_from(at as i64 * BYTES).unwrap_or(i32::MAX);
                frame
                    .builder
                    .ins()
                    .load(types::F64, MemFlagsData::trusted(), address, offset)
            })
            .collect()
    }

    pub(super) fn store(&self, address: Value, values: &[Value], frame: &mut Frame) {
        for (at, value) in values.iter().enumerate() {
            let offset = i32::try_from(at as i64 * BYTES).unwrap_or(i32::MAX);
            frame
                .builder
                .ins()
                .store(MemFlagsData::trusted(), *value, address, offset);
        }
    }

    /// The address of a place on the stack that holds the values.
    pub(super) fn in_memory(&self, values: &[Value], frame: &mut Frame) -> Value {
        let bytes = u32::try_from(values.len().max(1) * 8).unwrap_or(u32::MAX);
        let slot = frame.builder.create_sized_stack_slot(StackSlotData::new(
            StackSlotKind::ExplicitSlot,
            bytes,
            3,
        ));
        let address = frame.builder.ins().stack_addr(self.address(), slot, 0);
        self.store(address, values, frame);
        address
    }

    /// Counts up the lists and texts of a value of the type: the value is
    /// read from a place and kept in a second one.
    pub(super) fn retain(&mut self, ty: Type, values: &[Value], frame: &mut Frame) {
        if self.counted(ty) {
            self.walk(ty, values, true, frame);
        }
    }

    /// Counts down the lists and texts of a value of the type: the value
    /// is dropped.
    pub(super) fn release(&mut self, ty: Type, values: &[Value], frame: &mut Frame) {
        if self.counted(ty) {
            self.walk(ty, values, false, frame);
        }
    }

    /// Calls the runtime for each list and text in a value. The ones of an
    /// enum depend on its case, which shows only when the program runs.
    fn walk(&mut self, ty: Type, values: &[Value], up: bool, frame: &mut Frame) {
        let program = self.program;
        match ty {
            Type::Array(_) | Type::Dict(_) | Type::Text | Type::Function(_) => {
                let Some(&real) = values.first() else {
                    return;
                };
                let pointer = self.pointer(real, frame);
                let function = match (ty, up) {
                    (Type::Text, true) => self.text.retain,
                    (Type::Text, false) => self.text.release,
                    (Type::Function(_), true) => self.closures.retain,
                    (Type::Function(_), false) => self.closures.release,
                    (_, true) => self.heap.retain,
                    (_, false) => self.heap.release,
                };
                self.call(function, &[pointer], frame);
            }
            Type::Struct(index) if program.structs[index].cases.is_empty() => {
                let mut at = 0;
                for field in &program.structs[index].fields {
                    let reals = size(&program.structs, field.ty);
                    if self.counted(field.ty) {
                        self.walk(field.ty, &values[at..at + reals], up, frame);
                    }
                    at += reals;
                }
            }
            Type::Struct(index) => {
                let Some(&number) = values.first() else {
                    return;
                };
                let after = frame.builder.create_block();
                for (case_at, case) in program.structs[index].cases.iter().enumerate() {
                    if !case.data.iter().any(|ty| self.counted(*ty)) {
                        continue;
                    }
                    let here = frame.builder.create_block();
                    let next = frame.builder.create_block();
                    let tried = frame.builder.ins().f64const(case_at as f64);
                    let holds = frame.builder.ins().fcmp(FloatCC::Equal, number, tried);
                    frame.builder.ins().brif(holds, here, &[], next, &[]);
                    frame.builder.switch_to_block(here);
                    frame.builder.seal_block(here);
                    let mut at = 1;
                    for data in &case.data {
                        let reals = size(&program.structs, *data);
                        if self.counted(*data) {
                            self.walk(*data, &values[at..at + reals], up, frame);
                        }
                        at += reals;
                    }
                    frame.builder.ins().jump(after, &[]);
                    frame.builder.switch_to_block(next);
                    frame.builder.seal_block(next);
                }
                frame.builder.ins().jump(after, &[]);
                frame.builder.switch_to_block(after);
                frame.builder.seal_block(after);
            }
            Type::Real
            | Type::Float32
            | Type::Whole(_)
            | Type::Bool
            | Type::Handle(_)
            | Type::Unit
            | Type::Unknown
            | Type::Open(_)
            | Type::Meta(_)
            | Type::Args(_) => {}
        }
    }

    /// The addresses of the 2 helpers of an element type, or 2 zeros when
    /// an element holds no list and no text.
    pub(super) fn helper_addresses(
        &mut self,
        ty: Type,
        frame: &mut Frame,
    ) -> Result<[Value; 2], Error> {
        let address = self.address();
        if !self.counted(ty) {
            let zero = frame.builder.ins().iconst(address, 0);
            return Ok([zero, zero]);
        }
        let (retain, release) = match self.helpers.by_type.get(&ty) {
            Some(found) => *found,
            None => {
                let number = self.helpers.order.len();
                let mut signature = self.module.make_signature();
                signature.params.push(AbiParam::new(address));
                let mut made = Vec::new();
                for word in ["retain", "release"] {
                    let symbol = format!("math_list_{word}_{number}");
                    let id = self
                        .module
                        .declare_function(&symbol, Linkage::Local, &signature)
                        .map_err(Error::backend)?;
                    self.ids.insert(symbol.clone(), id);
                    self.symbols.insert(id.as_u32(), symbol);
                    made.push(id);
                }
                let pair = (made[0], made[1]);
                self.helpers.by_type.insert(ty, pair);
                self.helpers.order.push(ty);
                pair
            }
        };
        let found = [retain, release].map(|id| {
            let callee = self.module.declare_func_in_func(id, frame.builder.func);
            frame.builder.ins().func_addr(address, callee)
        });
        Ok(found)
    }

    /// Makes the code of every helper that was declared.
    pub(super) fn define_helpers(
        &mut self,
        builder_context: &mut FunctionBuilderContext,
    ) -> Result<(), Error> {
        let mut done = 0;
        // A helper can need no other one, but the list grows while it is
        // read, so it is read by its places.
        while done < self.helpers.order.len() {
            let ty = self.helpers.order[done];
            let (retain, release) = self.helpers.by_type[&ty];
            for (id, up) in [(retain, true), (release, false)] {
                let mut context = self.module.make_context();
                context.func.signature = self.module.make_signature();
                context
                    .func
                    .signature
                    .params
                    .push(AbiParam::new(self.address()));
                self.helper(&mut context.func, ty, up, builder_context);
                self.module
                    .define_function(id, &mut context)
                    .map_err(Error::backend)?;
            }
            done += 1;
        }
        Ok(())
    }

    fn helper(
        &mut self,
        code: &mut ir::Function,
        ty: Type,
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
        let values = self.load(address, size(&self.program.structs, ty), &mut frame);
        self.walk(ty, &values, up, &mut frame);
        frame.builder.ins().return_(&[]);
        frame.builder.finalize(self.module.target_config());
    }

    /// The value of an expression and whether it is a copy of its own,
    /// which the caller drops after use. A local and a field of it are
    /// read as they are, with no count.
    pub(super) fn operand(
        &mut self,
        expr: &Expr,
        frame: &mut Frame,
    ) -> Result<(Vec<Value>, bool), Error> {
        if let Some(values) = self.borrowed(expr, frame) {
            return Ok((values, false));
        }
        Ok((self.value(expr, frame)?, true))
    }

    /// Drops an operand when it was a copy of its own.
    pub(super) fn done_with(&mut self, ty: Type, values: &[Value], owned: bool, frame: &mut Frame) {
        if owned {
            self.release(ty, values, frame);
        }
    }

    /// An array value: the elements are computed, then put into a new list.
    pub(super) fn array(
        &mut self,
        elements: &[Expr],
        ty: Type,
        frame: &mut Frame,
    ) -> Result<Vec<Value>, Error> {
        let Type::Array(at) = ty else {
            return Err(refused());
        };
        let element = self.program.arrays[at];
        let width = size(&self.program.structs, element);
        let mut values = Vec::with_capacity(elements.len());
        let waiting = frame.waiting.len();
        for expr in elements {
            let reals = self.value(expr, frame)?;
            self.wait(element, &reals, frame);
            values.push(reals);
        }
        frame.waiting.truncate(waiting);
        let [retain, release] = self.helper_addresses(element, frame)?;
        let address = self.address();
        let width_value = frame.builder.ins().iconst(address, width as i64);
        let count = frame.builder.ins().iconst(address, values.len() as i64);
        let list = self.call(
            self.heap.array_new,
            &[width_value, count, retain, release],
            frame,
        )[0];
        let data = self.call(self.heap.data, &[list], frame)[0];
        for (at, reals) in values.iter().enumerate() {
            let place = frame
                .builder
                .ins()
                .iadd_imm_s(data, at as i64 * width as i64 * BYTES);
            self.store(place, reals, frame);
        }
        Ok(vec![self.real_of(list, frame)])
    }

    /// A dictionary value: the keys and the values are computed, then put
    /// into a new list.
    pub(super) fn dict(
        &mut self,
        entries: &[(Expr, Expr)],
        ty: Type,
        frame: &mut Frame,
    ) -> Result<Vec<Value>, Error> {
        let Type::Dict(at) = ty else {
            return Err(refused());
        };
        let (key, value) = self.program.dicts[at];
        let structs = &self.program.structs;
        let (key_width, value_width) = (size(structs, key), size(structs, value));
        let mut computed = Vec::with_capacity(entries.len());
        let waiting = frame.waiting.len();
        for (key_expr, value_expr) in entries {
            let key_reals = self.value(key_expr, frame)?;
            self.wait(key, &key_reals, frame);
            let value_reals = self.value(value_expr, frame)?;
            self.wait(value, &value_reals, frame);
            computed.push((key_reals, value_reals));
        }
        frame.waiting.truncate(waiting);
        let [retain, release] = self.helper_addresses(value, frame)?;
        let [key_retain, key_release] = self.helper_addresses(key, frame)?;
        let [hash, same] = self.key_addresses(key, frame)?;
        let address = self.address();
        let numbers = [key_width, value_width, computed.len()]
            .map(|number| frame.builder.ins().iconst(address, number as i64));
        let list = self.call(
            self.heap.dict_new,
            &[
                numbers[0],
                numbers[1],
                numbers[2],
                retain,
                release,
                key_retain,
                key_release,
                hash,
                same,
            ],
            frame,
        )[0];
        for (key_values, value) in computed {
            let place = self.in_memory(&key_values, frame);
            let value = self.in_memory(&value, frame);
            self.call(self.heap.dict_put, &[list, place, value], frame);
            // The dictionary keeps a copy of its own of a new key.
            self.release(key, &key_values, frame);
        }
        Ok(vec![self.real_of(list, frame)])
    }

    /// The element of an array at an index, or the value of a key of a
    /// dictionary, counted up as a copy of its own.
    pub(super) fn item(
        &mut self,
        base: &Expr,
        index: &Expr,
        ty: Type,
        frame: &mut Frame,
    ) -> Result<Vec<Value>, Error> {
        let (list, owned) = self.operand(base, frame)?;
        let waiting = frame.waiting.len();
        if owned {
            self.wait(base.ty, &list, frame);
        }
        let pointer = self.pointer(list[0], frame);
        let found = match base.ty {
            Type::Array(_) => {
                let index = self.index(index, frame)?;
                self.call(self.heap.at, &[pointer, index], frame)[0]
            }
            _ => {
                let key = self.value(index, frame)?;
                let place = self.in_memory(&key, frame);
                let found = self.call(self.heap.dict_at, &[pointer, place], frame)[0];
                self.release(index.ty, &key, frame);
                found
            }
        };
        frame.waiting.truncate(waiting);
        let values = self.load(found, size(&self.program.structs, ty), frame);
        self.retain(ty, &values, frame);
        self.done_with(base.ty, &list, owned, frame);
        Ok(values)
    }

    /// A built in method of an array or a dictionary.
    pub(super) fn builtin(
        &mut self,
        op: Builtin,
        args: &[Expr],
        changed: Option<&Place>,
        ty: Type,
        frame: &mut Frame,
    ) -> Result<Vec<Value>, Error> {
        let [list_expr, rest @ ..] = args else {
            return Err(refused());
        };
        if let Some(place) = changed {
            let value = match rest.first() {
                Some(value) => self.value(value, frame)?,
                None => return Err(refused()),
            };
            let spot = self.reach(place, false, frame)?;
            let old = self.read_spot(&spot, frame);
            let pointer = self.pointer(old[0], frame);
            let list = self.call(self.heap.unique, &[pointer], frame)[0];
            if op == Builtin::Append {
                let slot = self.call(self.heap.push, &[list], frame)[0];
                self.store(slot, &value, frame);
            } else {
                let key = self.in_memory(&value, frame);
                self.call(self.heap.dict_remove, &[list, key], frame);
                if let Some(key) = rest.first() {
                    self.release(key.ty, &value, frame);
                }
            }
            let real = self.real_of(list, frame);
            self.write_spot(&spot, &[real], frame);
            return Ok(Vec::new());
        }
        let (list, owned) = self.operand(list_expr, frame)?;
        let waiting = frame.waiting.len();
        if owned {
            self.wait(list_expr.ty, &list, frame);
        }
        let pointer = self.pointer(list[0], frame);
        let result = match op {
            Builtin::Count => {
                let count = self.call(self.heap.count, &[pointer], frame)[0];
                vec![Self::counted_whole(count, frame)]
            }
            Builtin::Empty => {
                let count = self.call(self.heap.count, &[pointer], frame)[0];
                let zero = frame.builder.ins().f64const(0.0);
                let empty = frame.builder.ins().fcmp(FloatCC::Equal, count, zero);
                let one = frame.builder.ins().f64const(1.0);
                vec![frame.builder.ins().select(empty, one, zero)]
            }
            Builtin::Keys => {
                let keys = self.call(self.heap.dict_keys, &[pointer], frame)[0];
                vec![self.real_of(keys, frame)]
            }
            Builtin::Join => {
                let Some(other) = rest.first() else {
                    return Err(refused());
                };
                let (second, second_owned) = self.operand(other, frame)?;
                let second_pointer = self.pointer(second[0], frame);
                let joined = self.call(self.heap.join, &[pointer, second_pointer], frame)[0];
                self.done_with(other.ty, &second, second_owned, frame);
                vec![self.real_of(joined, frame)]
            }
            Builtin::Contains | Builtin::Get => {
                let Some(key_expr) = rest.first() else {
                    return Err(refused());
                };
                let key = self.value(key_expr, frame)?;
                let place = self.in_memory(&key, frame);
                let found = self.call(self.heap.dict_find, &[pointer, place], frame)[0];
                let missing = frame.builder.ins().icmp_imm_s(IntCC::Equal, found, 0);
                let result = if op == Builtin::Contains {
                    let one = frame.builder.ins().f64const(1.0);
                    let zero = frame.builder.ins().f64const(0.0);
                    vec![frame.builder.ins().select(missing, zero, one)]
                } else {
                    let Type::Dict(at) = list_expr.ty else {
                        return Err(refused());
                    };
                    let value = self.program.dicts[at].1;
                    self.optional(found, missing, value, ty, true, frame)
                };
                self.release(key_expr.ty, &key, frame);
                result
            }
            Builtin::Append
            | Builtin::Remove
            | Builtin::Text(_)
            | Builtin::File(_)
            | Builtin::Array(_)
            | Builtin::Random
            | Builtin::Seed
            | Builtin::Time(_)
            | Builtin::System(_) => {
                return Err(refused());
            }
        };
        frame.waiting.truncate(waiting);
        self.done_with(list_expr.ty, &list, owned, frame);
        Ok(result)
    }

    /// An `Option` of the type `ty`: `Some` with the value at `found`, or
    /// `None` when `missing` holds. `value` is the type of the value. With
    /// `copy` the value stays where it is too, so it is counted up. `Some`
    /// is case 0 of `Option` and `None` case 1.
    pub(super) fn optional(
        &mut self,
        found: Value,
        missing: Value,
        value: Type,
        ty: Type,
        copy: bool,
        frame: &mut Frame,
    ) -> Vec<Value> {
        let structs = &self.program.structs;
        let (reals, value_reals) = (size(structs, ty), size(structs, value));
        let result = frame.variables(reals);
        let some = frame.builder.create_block();
        let none = frame.builder.create_block();
        let after = frame.builder.create_block();
        frame.builder.ins().brif(missing, none, &[], some, &[]);
        frame.builder.switch_to_block(some);
        frame.builder.seal_block(some);
        let mut row = vec![frame.builder.ins().f64const(0.0)];
        let loaded = self.load(found, value_reals, frame);
        if copy {
            self.retain(value, &loaded, frame);
        }
        row.extend(loaded);
        while row.len() < reals {
            row.push(frame.builder.ins().f64const(0.0));
        }
        frame.write(&result, &row);
        frame.builder.ins().jump(after, &[]);
        frame.builder.switch_to_block(none);
        frame.builder.seal_block(none);
        let mut row = vec![frame.builder.ins().f64const(1.0)];
        while row.len() < reals {
            row.push(frame.builder.ins().f64const(0.0));
        }
        frame.write(&result, &row);
        frame.builder.ins().jump(after, &[]);
        frame.builder.switch_to_block(after);
        frame.builder.seal_block(after);
        frame.read(&result)
    }

    /// A loop over the elements of the array at `list`. `each` makes the
    /// code of 1 step, from the address of the element and its index.
    pub(super) fn over(
        &mut self,
        list: Value,
        frame: &mut Frame,
        mut each: impl FnMut(&mut Self, Value, Value, &mut Frame) -> Result<(), Error>,
    ) -> Result<(), Error> {
        let count = self.call(self.heap.count, &[list], frame)[0];
        let index = frame.builder.declare_var(types::F64);
        let zero = frame.builder.ins().f64const(0.0);
        frame.builder.def_var(index, zero);
        let test = frame.builder.create_block();
        let inside = frame.builder.create_block();
        let exit = frame.builder.create_block();
        frame.builder.ins().jump(test, &[]);
        frame.builder.switch_to_block(test);
        let at = frame.builder.use_var(index);
        let holds = frame.builder.ins().fcmp(FloatCC::LessThan, at, count);
        frame.builder.ins().brif(holds, inside, &[], exit, &[]);
        frame.builder.switch_to_block(inside);
        frame.builder.seal_block(inside);
        let address = self.call(self.heap.at, &[list, at], frame)[0];
        each(self, address, at, frame)?;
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
}

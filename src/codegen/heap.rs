//! Arrays and dictionaries. A value of either is the address of a list of
//! the C runtime: a header that counts the values that use it, with the
//! elements right behind it. A value that is read from a place counts it
//! up, and a value that is dropped counts it down. A list that 2 values
//! use is copied before a change.
//!
//! Each list type has a table in the program, which tells the runtime the
//! size of an element and the functions that count up and drop one. The
//! code gives the table in each call. A call that can grow a list can
//! move it, so it takes the address of the place of the list and leaves
//! the new address there.

use std::collections::HashMap;

use cranelift::{
    codegen::ir::{self, MemFlagsData},
    prelude::{
        AbiParam, FunctionBuilder, FunctionBuilderContext, InstBuilder, IntCC, StackSlotData,
        StackSlotKind, Value, types,
    },
};
use cranelift_module::{DataDescription, FuncId, Linkage, Module};
use cranelift_object::ObjectModule;

use super::{Frame, Generator, refused, refused_code};
use crate::{
    error::Error,
    typed::{Builtin, Expr, Place, Type},
};

/// The functions of the C runtime for lists, by their symbols.
pub(super) struct Heap {
    pub(super) retain: FuncId,
    pub(super) release: FuncId,
    pub(super) unique: FuncId,
    pub(super) count: FuncId,
    pub(super) array_new: FuncId,
    pub(super) at: FuncId,
    pub(super) real_index: FuncId,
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
pub(super) enum Arg {
    Real,
    Address,
    /// A whole number of 64 bits, like a count or a hash.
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
    params: &[Arg],
    results: &[Arg],
) -> Result<FuncId, Error> {
    let kind = |kind: &Arg| match kind {
        Arg::Real => AbiParam::new(types::F64),
        Arg::Address | Arg::Whole => AbiParam::new(types::I64),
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
        use Arg::{Address as A, Real as R, Whole as W};
        let mut add = |symbol, params: &[Arg], results: &[Arg]| {
            import(module, named, symbol, params, results)
        };
        Ok(Self {
            retain: add("math_rt_retain", &[A], &[])?,
            release: add("math_rt_release", &[A, A], &[])?,
            unique: add("math_rt_unique", &[A, A], &[A])?,
            count: add("math_rt_count", &[A], &[W])?,
            array_new: add("math_rt_array_new", &[W, A], &[A])?,
            at: add("math_rt_at", &[A, W, A], &[A])?,
            real_index: add("math_rt_real_index", &[R], &[W])?,
            push: add("math_rt_push", &[A, A], &[A])?,
            join: add("math_rt_join", &[A, A, A], &[A])?,
            dict_new: add("math_rt_dict_new", &[W, A], &[A])?,
            dict_slot: add("math_rt_dict_slot", &[A, A, A], &[A])?,
            dict_put: add("math_rt_dict_put", &[A, A, A, A], &[])?,
            dict_find: add("math_rt_dict_find", &[A, A, A], &[A])?,
            dict_at: add("math_rt_dict_at", &[A, A, A], &[A])?,
            dict_remove: add("math_rt_dict_remove", &[A, A, A], &[])?,
            dict_keys: add("math_rt_dict_keys", &[A, A], &[A])?,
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

/// The bytes of the header of a list, in front of its elements.
pub(super) const HEADER: i64 = 24;

fn align_up(at: i64, align: i64) -> i64 {
    (at + align - 1) / align * align
}

impl Generator<'_> {
    /// A value of the type holds a list, a text or a function somewhere,
    /// which counts the values that use it.
    pub(super) fn counted(&self, ty: Type) -> bool {
        let program = self.program;
        match ty {
            Type::Array(_)
            | Type::Dict(_)
            | Type::Text
            | Type::Function(_)
            | Type::Heap(_)
            | Type::Weak(_) => true,
            Type::Struct(index) => {
                let item = &program.structs[index];
                if item.drop.is_some() || item.copy.is_some() {
                    return true;
                }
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

    /// The 2 helpers of an element type, None when an element holds no
    /// list and no text.
    pub(super) fn helper_ids(&mut self, ty: Type) -> Result<Option<(FuncId, FuncId)>, Error> {
        if !self.counted(ty) {
            return Ok(None);
        }
        if let Some(found) = self.helpers.by_type.get(&ty) {
            return Ok(Some(*found));
        }
        let number = self.helpers.order.len();
        let mut signature = self.module.make_signature();
        signature.params.push(AbiParam::new(types::I64));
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
        Ok(Some(pair))
    }

    /// The address of the helper that drops a value of the type, or 0
    /// when it holds no list and no text.
    pub(super) fn release_address(&mut self, ty: Type, frame: &mut Frame) -> Result<Value, Error> {
        Ok(match self.helper_ids(ty)? {
            Some((_, release)) => {
                let callee = self
                    .module
                    .declare_func_in_func(release, frame.builder.func);
                frame.builder.ins().func_addr(types::I64, callee)
            }
            None => frame.builder.ins().iconst(types::I64, 0),
        })
    }

    /// Makes the code of every helper that was declared.
    pub(super) fn define_helpers(
        &mut self,
        builder_context: &mut FunctionBuilderContext,
    ) -> Result<(), Error> {
        let mut done = 0;
        // A helper can need another one, so the list grows while it is
        // read, and it is read by its places.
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
                    .push(AbiParam::new(types::I64));
                self.helper(&mut context.func, ty, up, builder_context);
                self.module
                    .define_function(id, &mut context)
                    .map_err(|error| refused_code(error, &context.func))?;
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
        let values = self.load(ty, address, &mut frame);
        self.walk(ty, &values, up, &mut frame);
        frame.builder.ins().return_(&[]);
        frame.builder.finalize(self.module.target_config());
    }

    /// The address of the table of the array or dictionary type `ty`.
    pub(super) fn table(&mut self, ty: Type, frame: &mut Frame) -> Result<Value, Error> {
        let (key, value) = match ty {
            Type::Array(at) => (None, self.program.arrays[at]),
            Type::Dict(at) => {
                let (key, value) = self.program.dicts[at];
                (Some(key), value)
            }
            _ => return Err(refused()),
        };
        self.table_of(key, value, frame)
    }

    /// The address of the table of a list of values of the type `value`,
    /// with a key of the type `key` for a dictionary: the bytes of a value,
    /// the bytes of a key, where a value starts in the slot of its key and
    /// the bytes of a slot, then the helpers that count a value up and
    /// down, the ones of a key, and the hash and the compare of a key.
    pub(super) fn table_of(
        &mut self,
        key: Option<Type>,
        value: Type,
        frame: &mut Frame,
    ) -> Result<Value, Error> {
        let id = match self.tables.get(&(key, value)) {
            Some(id) => *id,
            None => {
                let value_layout = self.layout(value);
                let size = i64::from(value_layout.size);
                let (key_size, value_at, slot) = match key {
                    Some(key) => {
                        let key_layout = self.layout(key);
                        let align = i64::from(value_layout.align.max(key_layout.align));
                        let value_at =
                            align_up(i64::from(key_layout.size), i64::from(value_layout.align));
                        (
                            i64::from(key_layout.size),
                            value_at,
                            align_up(value_at + size, align),
                        )
                    }
                    None => (0, 0, size),
                };
                let mut bytes = Vec::with_capacity(80);
                for number in [size, key_size, value_at, slot] {
                    bytes.extend_from_slice(&number.to_ne_bytes());
                }
                bytes.resize(80, 0);
                let mut functions = Vec::new();
                if let Some((retain, release)) = self.helper_ids(value)? {
                    functions.push((32, retain));
                    functions.push((40, release));
                }
                if let Some(key) = key {
                    if let Some((retain, release)) = self.helper_ids(key)? {
                        functions.push((48, retain));
                        functions.push((56, release));
                    }
                    let (hash, same) = self.key_ids(key)?;
                    functions.push((64, hash));
                    functions.push((72, same));
                }
                let mut data = DataDescription::new();
                data.define(bytes.into_boxed_slice());
                for (offset, function) in functions {
                    let reference = self.module.declare_func_in_data(function, &mut data);
                    data.write_function_addr(offset, reference);
                }
                let id = self
                    .module
                    .declare_anonymous_data(false, false)
                    .map_err(Error::backend)?;
                self.module.define_data(id, &data).map_err(Error::backend)?;
                self.tables.insert((key, value), id);
                id
            }
        };
        let global = self.module.declare_data_in_func(id, frame.builder.func);
        Ok(frame.builder.ins().symbol_value(types::I64, global))
    }

    /// Calls a runtime function that can move the list `list`: it takes
    /// the address of a place that holds the list, then `rest`. Gives the
    /// address of the list after the call and what the call gives.
    pub(super) fn growing(
        &mut self,
        function: FuncId,
        list: Value,
        rest: &[Value],
        frame: &mut Frame,
    ) -> (Value, Vec<Value>) {
        let slot = frame.builder.create_sized_stack_slot(StackSlotData::new(
            StackSlotKind::ExplicitSlot,
            8,
            3,
        ));
        let holder = frame.builder.ins().stack_addr(types::I64, slot, 0);
        frame
            .builder
            .ins()
            .store(MemFlagsData::trusted(), list, holder, 0);
        let mut args = vec![holder];
        args.extend_from_slice(rest);
        let given = self.call(function, &args, frame);
        let moved = frame
            .builder
            .ins()
            .load(types::I64, MemFlagsData::trusted(), holder, 0);
        (moved, given)
    }

    /// The value of an expression and whether it is a copy of its own,
    /// which the caller drops after use. A local and a field of it are
    /// read as they are, with no count. A value read in a heap is a copy,
    /// since the code that runs before its use can change the heap, but
    /// one that holds a heap cannot be copied and is read as it is.
    pub(super) fn operand(
        &mut self,
        expr: &Expr,
        frame: &mut Frame,
    ) -> Result<(Vec<Value>, bool), Error> {
        if (!Self::through_heap(expr) || self.holds_heap(expr.ty))
            && let Some(values) = self.borrowed(expr, frame)?
        {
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
        let width = self.bytes(element);
        let mut values = Vec::with_capacity(elements.len());
        let waiting = frame.waiting.len();
        for expr in elements {
            let parts = self.value(expr, frame)?;
            self.wait(element, &parts, frame);
            values.push(parts);
        }
        frame.waiting.truncate(waiting);
        let table = self.table(ty, frame)?;
        let count = frame.builder.ins().iconst(types::I64, values.len() as i64);
        let list = self.call(self.heap.array_new, &[count, table], frame)[0];
        for (at, parts) in values.iter().enumerate() {
            let place = frame
                .builder
                .ins()
                .iadd_imm_s(list, HEADER + at as i64 * width);
            self.store(element, place, parts, frame);
        }
        Ok(vec![list])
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
        let mut computed = Vec::with_capacity(entries.len());
        let waiting = frame.waiting.len();
        for (key_expr, value_expr) in entries {
            let key_parts = self.value(key_expr, frame)?;
            self.wait(key, &key_parts, frame);
            let value_parts = self.value(value_expr, frame)?;
            self.wait(value, &value_parts, frame);
            computed.push((key_parts, value_parts));
        }
        frame.waiting.truncate(waiting);
        let table = self.table(ty, frame)?;
        let count = frame
            .builder
            .ins()
            .iconst(types::I64, computed.len() as i64);
        let mut list = self.call(self.heap.dict_new, &[count, table], frame)[0];
        for (key_values, value_values) in computed {
            let place = self.in_memory(key, &key_values, frame);
            let held = self.in_memory(value, &value_values, frame);
            list = self
                .growing(self.heap.dict_put, list, &[place, held, table], frame)
                .0;
            // The dictionary keeps a copy of its own of a new key.
            self.release(key, &key_values, frame);
        }
        Ok(vec![list])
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
        let found = self.in_list_at(base.ty, list[0], index, frame)?;
        frame.waiting.truncate(waiting);
        let values = self.load(ty, found, frame);
        self.retain(ty, &values, frame);
        self.done_with(base.ty, &list, owned, frame);
        Ok(values)
    }

    /// The address of the element at an index of the array `list` of the
    /// type `ty`, or of the value of a key of a dictionary, which has to be
    /// there.
    pub(super) fn in_list_at(
        &mut self,
        ty: Type,
        list: Value,
        index: &Expr,
        frame: &mut Frame,
    ) -> Result<Value, Error> {
        let table = self.table(ty, frame)?;
        Ok(match ty {
            Type::Array(_) => {
                let index = self.index(index, frame)?;
                self.call(self.heap.at, &[list, index, table], frame)[0]
            }
            _ => {
                let key = self.value(index, frame)?;
                let place = self.in_memory(index.ty, &key, frame);
                let found = self.call(self.heap.dict_at, &[list, place, table], frame)[0];
                self.release(index.ty, &key, frame);
                found
            }
        })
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
            let Some(given) = rest.first() else {
                return Err(refused());
            };
            let value = self.value(given, frame)?;
            let spot = self.reach(place, false, frame)?;
            let old = self.read_spot(&spot, frame);
            let table = self.table(list_expr.ty, frame)?;
            let mut list = self.call(self.heap.unique, &[old[0], table], frame)[0];
            if op == Builtin::Append {
                let (moved, slot) = self.growing(self.heap.push, list, &[table], frame);
                list = moved;
                self.store(given.ty, slot[0], &value, frame);
            } else {
                let key = self.in_memory(given.ty, &value, frame);
                self.call(self.heap.dict_remove, &[list, key, table], frame);
                self.release(given.ty, &value, frame);
            }
            self.write_spot(&spot, &[list], frame);
            return Ok(Vec::new());
        }
        let (list, owned) = self.operand(list_expr, frame)?;
        let waiting = frame.waiting.len();
        if owned {
            self.wait(list_expr.ty, &list, frame);
        }
        let pointer = list[0];
        let result = match op {
            Builtin::Count => self.call(self.heap.count, &[pointer], frame),
            Builtin::Empty => {
                let count = self.call(self.heap.count, &[pointer], frame)[0];
                vec![frame.builder.ins().icmp_imm_s(IntCC::Equal, count, 0)]
            }
            Builtin::Keys => {
                let table = self.table(list_expr.ty, frame)?;
                self.call(self.heap.dict_keys, &[pointer, table], frame)
            }
            Builtin::Join => {
                let Some(other) = rest.first() else {
                    return Err(refused());
                };
                let (second, second_owned) = self.operand(other, frame)?;
                let table = self.table(list_expr.ty, frame)?;
                let joined = self.call(self.heap.join, &[pointer, second[0], table], frame);
                self.done_with(other.ty, &second, second_owned, frame);
                joined
            }
            Builtin::Contains | Builtin::Get => {
                let Some(key_expr) = rest.first() else {
                    return Err(refused());
                };
                let key = self.value(key_expr, frame)?;
                let place = self.in_memory(key_expr.ty, &key, frame);
                let table = self.table(list_expr.ty, frame)?;
                let found = self.call(self.heap.dict_find, &[pointer, place, table], frame)[0];
                let missing = frame.builder.ins().icmp_imm_s(IntCC::Equal, found, 0);
                let result = if op == Builtin::Contains {
                    vec![frame.builder.ins().bxor_imm_u(missing, 1)]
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
    /// `copy` the value stays where it is too, so it is counted up.
    pub(super) fn optional(
        &mut self,
        found: Value,
        missing: Value,
        value: Type,
        ty: Type,
        copy: bool,
        frame: &mut Frame,
    ) -> Vec<Value> {
        let result = self.variables(ty, frame);
        let some = frame.builder.create_block();
        let none = frame.builder.create_block();
        let after = frame.builder.create_block();
        frame.builder.ins().brif(missing, none, &[], some, &[]);
        frame.builder.switch_to_block(some);
        frame.builder.seal_block(some);
        let loaded = self.load(value, found, frame);
        if copy {
            self.retain(value, &loaded, frame);
        }
        let row = self.variant(ty, 0, &loaded, frame);
        frame.write(&result, &row);
        frame.builder.ins().jump(after, &[]);
        frame.builder.switch_to_block(none);
        frame.builder.seal_block(none);
        let row = self.variant(ty, 1, &[], frame);
        frame.write(&result, &row);
        frame.builder.ins().jump(after, &[]);
        frame.builder.switch_to_block(after);
        frame.builder.seal_block(after);
        frame.read(&result)
    }

    /// A loop over the elements of the type `element` of the array `list`.
    /// `each` makes the code of 1 step, from the address of the element
    /// and its index. It can give a flag of the machine, and the loop
    /// ends when that holds.
    pub(super) fn over(
        &mut self,
        element: Type,
        list: Value,
        frame: &mut Frame,
        mut each: impl FnMut(&mut Self, Value, Value, &mut Frame) -> Result<Option<Value>, Error>,
    ) -> Result<(), Error> {
        let width = self.bytes(element);
        let count = self.call(self.heap.count, &[list], frame)[0];
        let index = frame.builder.declare_var(types::I64);
        let zero = frame.builder.ins().iconst(types::I64, 0);
        frame.builder.def_var(index, zero);
        let test = frame.builder.create_block();
        let inside = frame.builder.create_block();
        let step = frame.builder.create_block();
        let exit = frame.builder.create_block();
        frame.builder.ins().jump(test, &[]);
        frame.builder.switch_to_block(test);
        let at = frame.builder.use_var(index);
        let holds = frame.builder.ins().icmp(IntCC::SignedLessThan, at, count);
        frame.builder.ins().brif(holds, inside, &[], exit, &[]);
        frame.builder.switch_to_block(inside);
        frame.builder.seal_block(inside);
        let start = frame.builder.ins().imul_imm_s(at, width);
        let start = frame.builder.ins().iadd_imm_s(start, HEADER);
        let address = frame.builder.ins().iadd(list, start);
        match each(self, address, at, frame)? {
            Some(stop) => frame.builder.ins().brif(stop, exit, &[], step, &[]),
            None => frame.builder.ins().jump(step, &[]),
        };
        frame.builder.switch_to_block(step);
        frame.builder.seal_block(step);
        let at = frame.builder.use_var(index);
        let next = frame.builder.ins().iadd_imm_s(at, 1);
        frame.builder.def_var(index, next);
        frame.builder.ins().jump(test, &[]);
        frame.builder.seal_block(test);
        frame.builder.switch_to_block(exit);
        frame.builder.seal_block(exit);
        Ok(())
    }
}

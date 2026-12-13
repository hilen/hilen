//! Arrays and dictionaries. A value of either is the address of a list of
//! the runtime: a count, the room, then the elements. Each list type has a
//! table, which tells the runtime the bytes of an element and the
//! functions that copy and drop one. A call that can grow a list can move
//! it, so it takes the address of the place of the list.

use super::{
    Writer,
    emit::{CExpr, Frame, Held, pointer},
    value::refused,
};
use crate::{
    error::Error,
    typed::{ArrayOp, Builtin, Expr, Place, Type},
};

/// The number the runtime knows the order of an element type by. None for
/// a type `sorted` has no order for.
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

impl Writer<'_> {
    /// An array value: the elements are computed, then put into a new list.
    pub(super) fn array(
        &mut self,
        elements: &[Expr],
        ty: Type,
        f: &mut Frame,
    ) -> Result<CExpr, Error> {
        let Type::Array(at) = ty else {
            return Err(refused());
        };
        let element = self.program.arrays[at];
        let mut held = Vec::with_capacity(elements.len());
        let waiting = f.waiting.len();
        for expr in elements {
            let value = self.value(expr, f)?;
            self.wait(element, &value, f);
            held.push(f.hold(value, self.c_type(element)));
        }
        f.waiting.truncate(waiting);
        let values = f.settle(held);
        let table = self.table(ty);
        let list = f.temp(
            "math_rt_list *",
            "list",
            &format!("math_rt_array_new({}, &{table})", values.len()),
            true,
        );
        let c_type = pointer(&self.c_type(element));
        for (at, value) in values.iter().enumerate() {
            if element == Type::Unit {
                continue;
            }
            f.line(format!("(({c_type}){}->data)[{at}] = {value};", list.text));
        }
        Ok(list)
    }

    /// A dictionary value: the keys and the values are computed, then put
    /// into a new list.
    pub(super) fn dict(
        &mut self,
        entries: &[(Expr, Expr)],
        ty: Type,
        f: &mut Frame,
    ) -> Result<CExpr, Error> {
        let Type::Dict(at) = ty else {
            return Err(refused());
        };
        let (key, value) = self.program.dicts[at];
        let mut held = Vec::with_capacity(entries.len() * 2);
        let waiting = f.waiting.len();
        for (key_expr, value_expr) in entries {
            let computed = self.value(key_expr, f)?;
            self.wait(key, &computed, f);
            held.push(f.hold(computed, self.c_type(key)));
            let computed = self.value(value_expr, f)?;
            self.wait(value, &computed, f);
            held.push(f.hold(computed, self.c_type(value)));
        }
        f.waiting.truncate(waiting);
        let values = f.settle(held);
        let table = self.table(ty);
        let list = f.temp(
            "math_rt_list *",
            "dict",
            &format!("math_rt_dict_new({}, &{table})", entries.len()),
            true,
        );
        for pair in values.chunks(2) {
            let [key_value, value_value] = pair else {
                continue;
            };
            let placed = self.in_memory(key, CExpr::fixed(key_value.clone()), f);
            let held = self.in_memory(value, CExpr::fixed(value_value.clone()), f);
            f.call(format!(
                "math_rt_dict_put(&{}, &{placed}, &{held}, &{table});",
                list.text
            ));
        }
        Ok(list)
    }

    /// The element of an array at an index, or the value of a key of a
    /// dictionary, as a copy of its own.
    pub(super) fn item(
        &mut self,
        base: &Expr,
        index: &Expr,
        ty: Type,
        f: &mut Frame,
    ) -> Result<CExpr, Error> {
        let (list, owned) = self.operand(base, f)?;
        let list = if owned {
            self.fixed(list, base.ty, "list", f)
        } else {
            list
        };
        let waiting = f.waiting.len();
        if owned {
            self.wait(base.ty, &list, f);
        }
        let found = self.in_list_at(base.ty, &list, index, ty, f)?;
        f.waiting.truncate(waiting);
        let read = CExpr {
            text: format!("(*{found})"),
            reads: Vec::new(),
            memory: true,
        };
        let read = self.cloned(ty, read, f);
        let read = self.fixed(read, ty, "item", f);
        self.done_with(base.ty, &list.text, owned, f);
        Ok(read)
    }

    /// The address of the element at an index of the array `list` of the
    /// type `ty`, or of the value of a key of a dictionary, which has to be
    /// there. `of` is the type of the element or the value.
    pub(super) fn in_list_at(
        &mut self,
        ty: Type,
        list: &CExpr,
        index: &Expr,
        of: Type,
        f: &mut Frame,
    ) -> Result<String, Error> {
        let table = self.table(ty);
        let c_type = pointer(&self.c_type(of));
        let held = f.hold(list.clone(), self.c_type(ty));
        Ok(match ty {
            Type::Array(_) => {
                let at = self.index(index, f)?;
                let list = f.settle_one(held);
                f.temp(
                    &c_type,
                    "at",
                    &format!("math_rt_at({list}, {at}, &{table})"),
                    false,
                )
                .text
            }
            _ => {
                let (key, owned) = self.operand(index, f)?;
                let key = if owned {
                    self.fixed(key, index.ty, "key", f)
                } else {
                    key
                };
                let placed = self.in_memory(index.ty, key.clone(), f);
                let list = f.settle_one(held);
                let found = f
                    .temp(
                        &c_type,
                        "at",
                        &format!("math_rt_dict_at({list}, &{placed}, &{table})"),
                        false,
                    )
                    .text;
                self.done_with(index.ty, &key.text, owned, f);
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
        f: &mut Frame,
    ) -> Result<CExpr, Error> {
        let [list_expr, rest @ ..] = args else {
            return Err(refused());
        };
        if let Some(place) = changed {
            let Some(given) = rest.first() else {
                return Err(refused());
            };
            let value = self.value(given, f)?;
            let held = f.hold(value, self.c_type(given.ty));
            let spot = self.reach(place, false, f)?;
            let table = self.table(list_expr.ty);
            let value = f.settle_one(held);
            if op == Builtin::Append {
                let c_type = pointer(&self.c_type(given.ty));
                let line = format!(
                    "*({c_type})math_rt_push(&{}, &{table}) = {value};",
                    spot.text()
                );
                self.changed_spot(&spot, line, f);
            } else {
                let key = self.in_memory(given.ty, CExpr::fixed(value.clone()), f);
                f.call(format!(
                    "math_rt_dict_remove({}, &{key}, &{table});",
                    spot.text()
                ));
                self.release(given.ty, &value, f);
            }
            return Ok(CExpr::none());
        }
        let (list, owned) = self.operand(list_expr, f)?;
        let list = self.named(list, list_expr.ty, "list", f);
        let waiting = f.waiting.len();
        if owned {
            self.wait(list_expr.ty, &list, f);
        }
        let list_held = f.hold(list.clone(), self.c_type(list_expr.ty));
        let result = match op {
            Builtin::Count => {
                let pointer_text = f.now(&list_held);
                f.temp(
                    "int64_t",
                    "count",
                    &format!("math_rt_count({pointer_text})"),
                    false,
                )
            }
            Builtin::Empty => {
                let pointer_text = f.now(&list_held);
                f.temp(
                    "uint8_t",
                    "empty",
                    &format!("(uint8_t)(math_rt_count({pointer_text}) == 0)"),
                    false,
                )
            }
            Builtin::Keys => {
                let table = self.table(list_expr.ty);
                let pointer_text = f.now(&list_held);
                f.temp(
                    "math_rt_list *",
                    "keys",
                    &format!("math_rt_dict_keys({pointer_text}, &{table})"),
                    true,
                )
            }
            Builtin::Join => {
                let Some(other) = rest.first() else {
                    return Err(refused());
                };
                let (second, second_owned) = self.operand(other, f)?;
                let second = self.named(second, other.ty, "second", f);
                let table = self.table(list_expr.ty);
                let pointer_text = f.now(&list_held);
                let joined = f.temp(
                    "math_rt_list *",
                    "joined",
                    &format!("math_rt_join({pointer_text}, {}, &{table})", second.text),
                    true,
                );
                self.done_with(other.ty, &second.text, second_owned, f);
                joined
            }
            Builtin::Contains | Builtin::Get => {
                let Some(key_expr) = rest.first() else {
                    return Err(refused());
                };
                let (key, key_owned) = self.operand(key_expr, f)?;
                let key = if key_owned {
                    self.fixed(key, key_expr.ty, "key", f)
                } else {
                    key
                };
                let placed = self.in_memory(key_expr.ty, key.clone(), f);
                let table = self.table(list_expr.ty);
                let pointer_text = f.now(&list_held);
                let found = f
                    .temp(
                        "void *",
                        "found",
                        &format!("math_rt_dict_find({pointer_text}, &{placed}, &{table})"),
                        false,
                    )
                    .text;
                let result = if op == Builtin::Contains {
                    f.temp(
                        "uint8_t",
                        "has",
                        &format!("(uint8_t)({found} != NULL)"),
                        false,
                    )
                } else {
                    let Type::Dict(at) = list_expr.ty else {
                        return Err(refused());
                    };
                    let value = self.program.dicts[at].1;
                    self.optional(&found, value, ty, true, f)
                };
                self.done_with(key_expr.ty, &key.text, key_owned, f);
                result
            }
            _ => return Err(refused()),
        };
        f.waiting.truncate(waiting);
        self.done_with(list_expr.ty, &list.text, owned, f);
        Ok(result)
    }

    /// A line that changes the list at `spot` in place, which can move it.
    fn changed_spot(&self, spot: &super::places::Spot, line: String, f: &mut Frame) {
        match spot.local() {
            Some(local) => f.assign(local, line),
            None => f.call(line),
        }
    }

    /// An `Option` of the type `ty`: `Some` with the value of the type
    /// `value` at `found`, or `None` when `found` is NULL. With `copy` the
    /// value stays where it is too, so the `Some` holds a copy of it.
    pub(super) fn optional(
        &mut self,
        found: &str,
        value: Type,
        ty: Type,
        copy: bool,
        f: &mut Frame,
    ) -> CExpr {
        let c_type = self.c_type(ty);
        let result = f.slot(&c_type, "option", &self.zero_init(ty));
        f.open();
        let read = CExpr {
            text: format!("(*({}){found})", pointer(&self.c_type(value))),
            reads: Vec::new(),
            memory: true,
        };
        let read = if copy {
            self.cloned(value, read, f)
        } else {
            read
        };
        let some = self.variant(ty, 0, &[read.text]);
        f.line(format!("{result} = {some};"));
        let there = f.close();
        f.open();
        let none = self.variant(ty, 1, &[]);
        f.line(format!("{result} = {none};"));
        let missing = f.close();
        f.nest(vec![
            (format!("if ({found} != NULL)"), there),
            ("else".to_string(), missing),
        ]);
        CExpr::fixed(result)
    }

    /// A built in method of an array, which is the first of `args`.
    pub(super) fn array_builtin(
        &mut self,
        op: ArrayOp,
        args: &[Expr],
        changed: Option<&Place>,
        ty: Type,
        f: &mut Frame,
    ) -> Result<CExpr, Error> {
        let [list_expr, rest @ ..] = args else {
            return Err(refused());
        };
        let Type::Array(at) = list_expr.ty else {
            return Err(refused());
        };
        let element = self.program.arrays[at];
        if let Some(place) = changed {
            return self.array_change(op, rest, place, list_expr.ty, ty, f);
        }
        let (list, owned) = self.operand(list_expr, f)?;
        let list = self.named(list, list_expr.ty, "list", f);
        let waiting = f.waiting.len();
        if owned {
            self.wait(list_expr.ty, &list, f);
        }
        let list_held = f.hold(list.clone(), self.c_type(list_expr.ty));
        let table = self.table(list_expr.ty);
        let result = match (op, rest) {
            (ArrayOp::First | ArrayOp::Last, []) => {
                let pointer_text = f.now(&list_held);
                let last = i64::from(op == ArrayOp::Last);
                let found = f
                    .temp(
                        "void *",
                        "found",
                        &format!("math_rt_edge({pointer_text}, {last}, &{table})"),
                        false,
                    )
                    .text;
                self.optional(&found, element, ty, true, f)
            }
            (ArrayOp::Sorted, []) => {
                let kind = order(element).ok_or_else(refused)?;
                let pointer_text = f.now(&list_held);
                f.temp(
                    "math_rt_list *",
                    "sorted",
                    &format!("math_rt_sorted({pointer_text}, {kind}, &{table})"),
                    true,
                )
            }
            (ArrayOp::Reversed, []) => {
                let pointer_text = f.now(&list_held);
                f.temp(
                    "math_rt_list *",
                    "reversed",
                    &format!("math_rt_reversed({pointer_text}, &{table})"),
                    true,
                )
            }
            (ArrayOp::Contains | ArrayOp::IndexOf, [value]) => {
                self.index_of(op, (&list_held, &table), value, element, ty, f)?
            }
            (ArrayOp::Slice, [from, to]) => {
                let from = self.index(from, f)?;
                let from = f.temp("int64_t", "from", &from, false).text;
                let to = self.index(to, f)?;
                let pointer_text = f.now(&list_held);
                f.temp(
                    "math_rt_list *",
                    "slice",
                    &format!("math_rt_slice({pointer_text}, {from}, {to}, &{table})"),
                    true,
                )
            }
            (ArrayOp::Join, [separator]) => {
                let (text, own) = self.operand(separator, f)?;
                let text = self.named(text, separator.ty, "separator", f);
                let pointer_text = f.now(&list_held);
                let joined = f.temp(
                    "math_rt_text *",
                    "joined",
                    &format!("math_rt_texts_join({pointer_text}, {})", text.text),
                    true,
                );
                self.done_with(separator.ty, &text.text, own, f);
                joined
            }
            (ArrayOp::SortedBy, [function]) => {
                let (held, own) = self.operand(function, f)?;
                let held = self.named(held, function.ty, "function", f);
                let less = self.less_helper(element);
                let pointer_text = f.now(&list_held);
                let sorted = f.temp(
                    "math_rt_list *",
                    "sorted",
                    &format!(
                        "math_rt_sorted_by({pointer_text}, {less}, {}, &{table})",
                        held.text
                    ),
                    true,
                );
                self.done_with(function.ty, &held.text, own, f);
                sorted
            }
            (
                ArrayOp::Map | ArrayOp::Filter | ArrayOp::Find | ArrayOp::Any | ArrayOp::All,
                [function],
            ) => self.each_element(op, (&list_held, list_expr.ty), function, element, ty, f)?,
            (ArrayOp::Fold, [start, function]) => {
                self.fold(&list_held, start, function, element, ty, f)?
            }
            _ => return Err(refused()),
        };
        f.waiting.truncate(waiting);
        self.done_with(list_expr.ty, &list.text, owned, f);
        Ok(result)
    }

    /// `remove`, `insert`, `pop`, `reserve` or `shrink_to_fit`, which change
    /// the array of the type `list_type` at `place`. The values of the
    /// call are computed in front of the change.
    fn array_change(
        &mut self,
        op: ArrayOp,
        rest: &[Expr],
        place: &Place,
        list_type: Type,
        ty: Type,
        f: &mut Frame,
    ) -> Result<CExpr, Error> {
        let Type::Array(at) = list_type else {
            return Err(refused());
        };
        let element = self.program.arrays[at];
        let index = match rest.first() {
            Some(index) => {
                let at = self.index(index, f)?;
                Some(f.temp("int64_t", "index", &at, false).text)
            }
            None => None,
        };
        let value = match rest.get(1) {
            Some(value) => {
                let computed = self.value(value, f)?;
                Some(self.fixed(computed, value.ty, "value", f).text)
            }
            None => None,
        };
        let spot = self.reach(place, false, f)?;
        let table = self.table(list_type);
        let list = spot.text().to_string();
        match (op, index, value) {
            (ArrayOp::Remove, Some(index), None) => {
                f.call(format!("math_rt_remove_at({list}, {index}, &{table});"));
                Ok(CExpr::none())
            }
            // The array takes the new value over.
            (ArrayOp::Insert, Some(index), Some(value)) => {
                let c_type = pointer(&self.c_type(element));
                let line =
                    format!("*({c_type})math_rt_insert_at(&{list}, {index}, &{table}) = {value};");
                self.changed_spot(&spot, line, f);
                Ok(CExpr::none())
            }
            (ArrayOp::Reserve, Some(count), None) => {
                let line = format!("math_rt_reserve(&{list}, {count}, &{table});");
                self.changed_spot(&spot, line, f);
                Ok(CExpr::none())
            }
            (ArrayOp::ShrinkToFit, None, None) => {
                let line = format!("math_rt_shrink_to_fit(&{list}, &{table});");
                self.changed_spot(&spot, line, f);
                Ok(CExpr::none())
            }
            // The value moves out of the array, so it is not copied.
            (ArrayOp::Pop, None, None) => {
                let slot = f
                    .temp(
                        "void *",
                        "last",
                        &format!("math_rt_pop({list}, &{table})"),
                        true,
                    )
                    .text;
                Ok(self.optional(&slot, element, ty, false, f))
            }
            _ => Err(refused()),
        }
    }

    /// `contains` or `index_of`: the runtime looks for the first element
    /// that is the same as a value. `ty` is what the method gives.
    fn index_of(
        &mut self,
        op: ArrayOp,
        (list, table): (&Held, &str),
        value: &Expr,
        element: Type,
        ty: Type,
        f: &mut Frame,
    ) -> Result<CExpr, Error> {
        let wanted = self.value(value, f)?;
        let wanted = self.fixed(wanted, value.ty, "wanted", f);
        let placed = self.in_memory(element, wanted.clone(), f);
        let same = self.same_helper(element);
        let list = f.now(list);
        let index = f
            .temp(
                "int64_t",
                "index",
                &format!("math_rt_index_of({list}, &{placed}, {same}, &{table})"),
                false,
            )
            .text;
        self.release(value.ty, &wanted.text, f);
        if op == ArrayOp::Contains {
            return Ok(f.temp("uint8_t", "has", &format!("(uint8_t)({index} >= 0)"), false));
        }
        let some = self.variant(ty, 0, std::slice::from_ref(&index));
        let none = self.variant(ty, 1, &[]);
        let c_type = self.c_type(ty);
        Ok(f.temp(
            &c_type,
            "found",
            &format!("{index} >= 0 ? {some} : {none}"),
            false,
        ))
    }

    /// `map`, `filter`, `find`, `any` or `all`: a loop that calls a
    /// function for each element of the array `list` of the type
    /// `list_type`. `ty` is the type of what the method gives.
    fn each_element(
        &mut self,
        op: ArrayOp,
        (list, list_type): (&Held, Type),
        function: &Expr,
        element: Type,
        ty: Type,
        f: &mut Frame,
    ) -> Result<CExpr, Error> {
        let (held, own) = self.operand(function, f)?;
        let held = self.named(held, function.ty, "function", f);
        let list = f.now(list);
        let list = list.as_str();
        let Type::Function(made) = function.ty else {
            return Err(refused());
        };
        let gives = self.program.callables[made].1;
        let c_type = self.c_type(ty);
        // What the method gives when the array has no element.
        let start = match op {
            ArrayOp::Map => {
                let table = self.table(ty);
                format!("math_rt_array_new(math_rt_count({list}), &{table})")
            }
            ArrayOp::Filter => {
                let table = self.table(list_type);
                format!("math_rt_array_new(0, &{table})")
            }
            ArrayOp::Find => self.variant(ty, 1, &[]),
            ArrayOp::Any => "0".to_string(),
            ArrayOp::All => "1".to_string(),
            _ => return Err(refused()),
        };
        let base = match op {
            ArrayOp::Map => "mapped",
            ArrayOp::Filter => "kept",
            ArrayOp::Find => "found",
            ArrayOp::Any => "any",
            _ => "all",
        };
        let result = f.slot(&c_type, base, &start);
        let count = f
            .temp("int64_t", "count", &format!("math_rt_count({list})"), false)
            .text;
        let index = f.names.local("at");
        let element_type = self.c_type(element);
        f.open();
        let item = f
            .temp(
                &element_type,
                "item",
                &format!("(({}){list}->data)[{index}]", pointer(&element_type)),
                false,
            )
            .text;
        let call = self.held_call(&held.text, made, std::slice::from_ref(&item));
        let gives_type = self.c_type(gives);
        let given = f.temp(&gives_type, "given", &call, true).text;
        match op {
            ArrayOp::Map => {
                f.line(format!(
                    "(({}){result}->data)[{index}] = {given};",
                    pointer(&gives_type)
                ));
            }
            ArrayOp::Any => {
                f.line(format!("{result} = {given};"));
                f.line(format!("if ({given} != 0) break;"));
            }
            ArrayOp::All => {
                f.line(format!("{result} = {given};"));
                f.line(format!("if ({given} == 0) break;"));
            }
            // `filter` and `find` keep a copy of an element the function
            // says `true` for.
            _ => {
                f.open();
                let copy = self.cloned(element, CExpr::fixed(item.clone()), f);
                if op == ArrayOp::Filter {
                    let table = self.table(list_type);
                    f.line(format!(
                        "*({})math_rt_push(&{result}, &{table}) = {};",
                        pointer(&element_type),
                        copy.text
                    ));
                } else {
                    let some = self.variant(ty, 0, std::slice::from_ref(&copy.text));
                    f.line(format!("{result} = {some};"));
                    f.line("break;");
                }
                let keep = f.close();
                f.nest(vec![(format!("if ({given} != 0)"), keep)]);
            }
        }
        let inside = f.close();
        f.nest(vec![(
            format!("for (int64_t {index} = 0; {index} < {count}; {index}++)"),
            inside,
        )]);
        self.done_with(function.ty, &held.text, own, f);
        Ok(CExpr::fixed(result))
    }

    /// `fold`: a loop that gives the value so far and each element to a
    /// function, which gives the next value. `ty` is the type of the value.
    fn fold(
        &mut self,
        list: &Held,
        start: &Expr,
        function: &Expr,
        element: Type,
        ty: Type,
        f: &mut Frame,
    ) -> Result<CExpr, Error> {
        let first = self.value(start, f)?;
        let waiting = f.waiting.len();
        self.wait(ty, &first, f);
        let first: Held = f.hold(first, self.c_type(ty));
        let (held, own) = self.operand(function, f)?;
        let held = self.named(held, function.ty, "function", f);
        f.waiting.truncate(waiting);
        let first = f.settle_one(first);
        let list = f.now(list);
        let list = list.as_str();
        let Type::Function(made) = function.ty else {
            return Err(refused());
        };
        let c_type = self.c_type(ty);
        let total = f.slot(&c_type, "total", &first);
        let count = f
            .temp("int64_t", "count", &format!("math_rt_count({list})"), false)
            .text;
        let index = f.names.local("at");
        let element_type = self.c_type(element);
        f.open();
        let item = format!("(({}){list}->data)[{index}]", pointer(&element_type));
        let call = self.held_call(&held.text, made, &[total.clone(), item]);
        let next = f.temp(&c_type, "next", &call, true).text;
        self.release(ty, &total, f);
        f.line(format!("{total} = {next};"));
        let inside = f.close();
        f.nest(vec![(
            format!("for (int64_t {index} = 0; {index} < {count}; {index}++)"),
            inside,
        )]);
        self.done_with(function.ty, &held.text, own, f);
        Ok(CExpr::fixed(total))
    }
}

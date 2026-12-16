//! Calls: of a function of the program, of a function value and of a C
//! function. A value a call takes from a local is lent to it, any other one is
//! dropped after the call.

use std::ptr;

use super::{
    Writer,
    emit::{CExpr, Effect, Frame, Held, address_of, declare, pointer},
    import_c::{Access, gives_address},
    numbers::letters_of,
    texts::{VIEW, is_literal_text, is_view_local, literal_view, view_of},
    value::refused,
};
use crate::{
    error::Error,
    library::shared_method,
    typed::{CKind, Expr, ExprKind, Place, Type, c_kind, heap::HeapOp},
};

#[derive(Clone, Copy, PartialEq, Eq)]
pub(super) enum Use {
    Read,
    Own,
    Discard,
}

impl Writer<'_> {
    /// A call of a function of the program. With `discard` what it gives
    /// is not kept, so the call is a line of its own.
    pub(super) fn invoke(
        &mut self,
        function: usize,
        args: &[Expr],
        changed: Option<&Place>,
        usage: Use,
        f: &mut Frame,
    ) -> Result<CExpr, Error> {
        let discard = usage == Use::Discard;
        let mut owns_receiver = false;
        let given = if changed.is_some() {
            args.get(1..).unwrap_or_default()
        } else {
            args
        };
        // `+=` of a text grows the text where it is, and a text in quotes
        // adds its bytes with no text made for it.
        if let Some(place) = changed
            && self.function_at(function).import_c.as_deref() == Some("Text_add_assign")
        {
            return self.text_append(given, place, f);
        }
        if let Some(Expr {
            kind: ExprKind::Local(local),
            ..
        }) = args.first()
            && f.atomics.get(*local).is_some_and(Option::is_some)
        {
            return self.local_atomic_call(function, *local, &args[1..], discard, f);
        }
        let asynchronous =
            f.function < self.program.functions.len() && self.function_at(f.function).asynchronous;
        let mut direct = self
            .function_at(function)
            .import_c
            .clone()
            .filter(|symbol| !shared_method(symbol));
        if usage == Use::Read && direct.as_deref() == Some("Array_slice") {
            direct = Some("Array_slice_view".to_string());
        }
        if direct.is_some() {
            self.direct.borrow_mut().insert(function);
        } else {
            self.ask(function);
        }
        let mut held: Vec<Held> = Vec::new();
        // The type of each value and whether the function reads it as a
        // view, for a call of C in place of the function.
        let mut kinds: Vec<(Type, bool)> = Vec::new();
        let mut taken = Vec::new();
        let waiting = f.waiting.len();
        let holds = f.holds.len();
        let first = usize::from(changed.is_some());
        let taking = self.function_at(function).taking.clone();
        let views: Vec<bool> = (0..given.len())
            .map(|at| self.is_view(function, first + at))
            .collect();
        let callee = self.function_at(function);
        let read_only: Vec<bool> = (0..given.len())
            .map(|at| {
                let local = first + at;
                local < callee.params && !callee.owns(local) && !(local == 0 && callee.changing)
            })
            .collect();
        let mut viewed = Vec::new();
        let mut writes = Vec::new();
        let mut exclusive = Vec::new();
        for (at, arg) in given.iter().enumerate() {
            if self.function_at(function).mutates(first + at) {
                let address = match &arg.kind {
                    ExprKind::Mutable(place) => {
                        let spot = self.reach(place, false, f)?;
                        writes.push(place.local);
                        if let Some(block) = spot.block() {
                            f.call(format!("{block}->busy += 1;"));
                            f.holds.push(block.to_string());
                            exclusive.push(block.to_string());
                        }
                        address_of(spot.text())
                    }
                    _ => self.temporary_argument(arg, &mut taken, f)?,
                };
                held.push(f.hold(CExpr::fixed(address), pointer(&self.c_type(arg.ty))));
                viewed.push(false);
                kinds.push((arg.ty, false));
                continue;
            }
            if views[at]
                && let Some(letters) = letters_of(arg)
            {
                held.push(f.hold(CExpr::fixed(literal_view(letters)), VIEW.to_string()));
                viewed.push(false);
                kinds.push((arg.ty, true));
                continue;
            }
            // A value read from the struct that changes is a copy, so the
            // change cannot reach it. A value that holds a heap is never
            // copied, it is lent, and so is every other value.
            let inside = changed.is_some_and(|place| root_local(arg) == Some(place.local));
            let others = given
                .iter()
                .enumerate()
                .filter(|(other, _)| *other != at)
                .map(|(_, other)| other);
            let (read, owned) = if inside && !self.holds_heap(arg.ty) {
                (self.value(arg, f)?, true)
            } else if read_only[at]
                && self.viewable(arg, others, &[], f)
                && !changed.is_some_and(|place| {
                    self.view_roots(arg, f)
                        .is_some_and(|roots| roots.contains(&place.local))
                })
            {
                self.operand_read(arg, f)?
            } else {
                self.operand(arg, f)?
            };
            // A part of a heap that is lent keeps the heap from a change
            // while the call runs.
            if !owned
                && Self::through_heap(arg)
                && let Some(block) = self.held_block(arg, f)?
            {
                f.call(format!("{block}->busy += 1;"));
                f.holds.push(block);
            }
            if owned {
                owns_receiver |= at == 0;
                self.wait(arg.ty, &read, f);
                // A parameter written as a heap takes it, the function
                // drops it.
                if !taking.contains(&(first + at)) {
                    taken.push((arg.ty, read.text.clone()));
                }
            }
            if arg.ty != Type::Unit {
                // A text this function only reads, given to a function that
                // keeps or changes it, becomes a text of its own there.
                let read = if arg.ty == Type::Text && !views[at] && is_view_local(&read.text, f) {
                    let own = if taking.contains(&(first + at)) {
                        format!("Text_clone({})", read.text)
                    } else {
                        format!("(Text){{{}, 0}}", read.text)
                    };
                    CExpr::fixed(own)
                } else {
                    read
                };
                held.push(f.hold(read, self.c_type(arg.ty)));
                viewed.push(views[at]);
                kinds.push((arg.ty, views[at]));
            }
        }
        f.waiting.truncate(waiting);
        let mut values = f.settle(held);
        for (value, view) in values.iter_mut().zip(&viewed) {
            if *view {
                *value = view_of(value, f);
            }
        }
        let name = self.functions[function].clone();
        let result = self.function_at(function).result;
        let address = direct.as_deref().is_some_and(gives_address);
        let typed = |values: Vec<String>| -> Vec<(String, Type)> {
            values
                .into_iter()
                .zip(kinds.iter().map(|(ty, _)| *ty))
                .collect()
        };
        let mut read_as_views: Vec<bool> = kinds.iter().map(|(_, view)| *view).collect();
        for block in &exclusive {
            f.call(format!("{block}->moved = 1;"));
        }
        let gives = if let Some(place) = changed {
            let spot = self.reach(place, false, f)?;
            // The value of a heap is moved out while the method runs.
            if let Some(block) = spot.block() {
                f.call(format!("{block}->moved = 1;"));
            }
            let me = spot.text();
            let call = match &direct {
                Some(symbol) => {
                    let receiver = args.first().map_or(Type::Unit, |arg| arg.ty);
                    let mut given = vec![(me.to_string(), receiver)];
                    given.extend(typed(values));
                    read_as_views.insert(0, false);
                    let mut places = vec![false; given.len()];
                    places[0] = true;
                    self.c_call(symbol, &given, (&read_as_views, &places), f)?
                }
                None => {
                    values.insert(0, address_of(me));
                    format!("{name}({})", values.join(", "))
                }
            };
            let effect = Effect {
                writes: spot.local().into_iter().chain(writes).collect(),
                memory: true,
            };
            let gives = if result == Type::Unit || discard {
                f.line_with(format!("{call};"), effect);
                CExpr::none()
            } else {
                let changes = root_name(&f.locals[place.local]);
                let c_type = if address {
                    "Option".to_string()
                } else {
                    self.c_type(result)
                };
                let given = f.given_changing(&c_type, &call, &changes, effect);
                if address {
                    // A method that changes the list takes the element over.
                    self.addressed(&given.text, result, Access::Read, f)?
                } else {
                    given
                }
            };
            if let Some(block) = spot.block() {
                f.call(format!("{block}->moved = 0;"));
            }
            gives
        } else if direct.as_deref() == Some("Heap_take") {
            self.take_heap(&typed(values), f)?
        } else {
            let call = match &direct {
                Some(symbol) => {
                    let places = vec![false; read_as_views.len()];
                    self.c_call(symbol, &typed(values), (&read_as_views, &places), f)?
                }
                None => {
                    if self.function_at(function).struct_method {
                        values[0] = self.receiver(function, &values[0], f);
                    }
                    format!("{name}({})", values.join(", "))
                }
            };
            if !writes.is_empty() {
                let effect = Effect {
                    writes,
                    memory: true,
                };
                if result == Type::Unit || discard {
                    f.line_with(format!("{call};"), effect);
                    CExpr::none()
                } else {
                    let result_name = f.names.local("result");
                    let declaration = declare(&self.c_type(result), &result_name);
                    f.line_with(format!("{declaration} = {call};"), effect);
                    CExpr::fixed(result_name)
                }
            } else if result == Type::Unit || discard {
                f.call(format!("{call};"));
                CExpr::none()
            } else if address {
                let given = f.temp("Option", "address", &call, false);
                let access = if owns_receiver {
                    Access::Take
                } else if usage == Use::Read {
                    Access::Read
                } else {
                    Access::Copy
                };
                self.addressed(&given.text, result, access, f)?
            } else {
                let c_type = self.c_type(result);
                f.given(&c_type, &call)
            }
        };
        for block in exclusive {
            f.call(format!("{block}->moved = 0;"));
        }
        for block in f.holds.split_off(holds) {
            f.call(format!("{block}->busy -= 1;"));
        }
        for (ty, value) in taken {
            self.release(ty, &value, f);
        }
        let target = self.function_at(function);
        let suspends = target.asynchronous
            || matches!(
                target.import_c.as_deref(),
                Some("Future_await" | "Task_await" | "DetachedTask_await" | "MutexLock_await")
            );
        if asynchronous && suspends {
            self.cancel_point(result, &gives, f);
        }
        Ok(gives)
    }

    pub(super) fn function_value(
        &mut self,
        symbol: &str,
        captures: &[Expr],
        lent: &[bool],
        f: &mut Frame,
    ) -> Result<CExpr, Error> {
        let at = self.by_symbol(symbol).ok_or_else(refused)?;
        let Type::Function(made) = self.function_at(at).locals[0] else {
            return Err(refused());
        };
        let at = self.direct_target(at).unwrap_or(at);
        self.ask(at);
        if !self.signatures[made].captured {
            return Ok(CExpr::fixed(self.functions[at].clone()));
        }
        if !self.has_copies(at) {
            return Ok(CExpr::fixed(format!(
                "(hilen_closure){{ .function = (void (*)(void)){} }}",
                self.functions[at]
            )));
        }
        let mut held = Vec::new();
        let waiting = f.waiting.len();
        for (capture, lent) in captures.iter().zip(lent) {
            let read = if *lent {
                self.operand(capture, f)?.0
            } else {
                let value = self.value(capture, f)?;
                self.wait(capture.ty, &value, f);
                value
            };
            held.push(f.hold(read, self.c_type(capture.ty)));
        }
        f.waiting.truncate(waiting);
        let copies = f.settle(held);
        let table = self.closure_table(at, lent);
        let made = f.temp(
            "hilen_closure",
            "closure",
            &format!("hilen_closure_new(&{table})"),
            true,
        );
        let names = self.copy_names(at);
        let copies_type = self.copies_type(at);
        for ((value, name), capture) in copies.iter().zip(&names).zip(captures) {
            if capture.ty == Type::Unit {
                continue;
            }
            // A view the value only reads is kept as a text with no block.
            let value = if is_view_local(value, f) {
                format!("(Text){{{value}, 0}}")
            } else {
                value.clone()
            };
            f.line(format!(
                "(({copies_type} *){}.copies)->{name} = {value};",
                made.text
            ));
        }
        Ok(made)
    }

    /// The names of the copies of the function value at `at`, the names
    /// its code reads them by.
    fn copy_names(&self, at: usize) -> Vec<String> {
        let function = self.function_at(at);
        function
            .captures
            .iter()
            .flatten()
            .map(|local| {
                super::names::clean(function.names.get(*local).map_or("copy", String::as_str))
            })
            .collect()
    }

    /// At the start of the code of a function value: each local that is
    /// a copy gets its value from the block of the value, the first local.
    pub(super) fn take_copies(&mut self, at: usize, f: &mut Frame) {
        let function = self.function_at(at);
        let Some(captures) = &function.captures else {
            return;
        };
        if !self.has_copies(at) {
            return;
        }
        let copies_type = self.copies_type(at);
        let itself = f.locals[0].clone();
        for (local, name) in captures.iter().zip(self.copy_names(at)) {
            if f.types[*local] == Type::Unit {
                continue;
            }
            let target = f.locals[*local].clone();
            f.assign(
                *local,
                format!("{target} = (({copies_type} *){itself}->copies)->{name};"),
            );
        }
    }

    /// A call of a function that a value holds. A value the call takes
    /// from a local is lent to it, any other one is dropped after it.
    pub(super) fn call_value(
        &mut self,
        function: &Expr,
        args: &[Expr],
        f: &mut Frame,
    ) -> Result<CExpr, Error> {
        let (read, owned) = self.operand(function, f)?;
        let read = self.named(read, function.ty, "function", f);
        let Type::Function(made) = function.ty else {
            return Err(refused());
        };
        let waiting = f.waiting.len();
        if owned {
            self.wait(function.ty, &read, f);
        }
        let function_held = f.hold(read.clone(), self.c_type(function.ty));
        let mut held = Vec::new();
        let mut taken = Vec::new();
        let mut viewed = Vec::new();
        for arg in args {
            // The code of a function value only reads a text, as its view.
            if arg.ty == Type::Text
                && let Some(letters) = letters_of(arg)
            {
                held.push(f.hold(CExpr::fixed(literal_view(letters)), VIEW.to_string()));
                viewed.push(false);
                continue;
            }
            let others = args
                .iter()
                .filter(|other| !ptr::eq(*other, arg))
                .chain([function]);
            let (value, own) = if arg.ty == Type::Text && self.viewable(arg, others, &[], f) {
                self.operand_read(arg, f)?
            } else {
                self.operand(arg, f)?
            };
            if own {
                self.wait(arg.ty, &value, f);
                // A parameter of a heap takes it, the function drops it.
                if !matches!(arg.ty, Type::Heap(_)) {
                    taken.push((arg.ty, value.text.clone()));
                }
            }
            held.push(f.hold(value, self.c_type(arg.ty)));
            viewed.push(arg.ty == Type::Text);
        }
        f.waiting.truncate(waiting);
        let mut values = f.settle(held);
        for (value, view) in values.iter_mut().zip(&viewed) {
            if *view {
                *value = view_of(value, f);
            }
        }
        let block = f.settle_one(function_held);
        let gives = self.program.callables[made].1;
        let call = self.held_call(&block, made, &values);
        let result = if gives == Type::Unit {
            f.call(format!("{call};"));
            CExpr::none()
        } else {
            let c_type = self.c_type(gives);
            f.given(&c_type, &call)
        };
        for (ty, value) in taken {
            self.release(ty, &value, f);
        }
        self.done_with(function.ty, &read.text, owned, f);
        Ok(result)
    }

    pub(super) fn held_call(&self, block: &str, made: usize, values: &[String]) -> String {
        let kind = self.signatures[made];
        if !kind.captured {
            return format!("{block}({})", values.join(", "));
        }
        let name = self.callable(made);
        let mut all = vec![format!("&{block}")];
        all.extend(values.iter().cloned());
        let code = format!("{block}.type->code");
        let captured = format!("((closure_{name}){code})({})", all.join(", "));
        if !kind.plain {
            return captured;
        }
        let plain = format!("(({name}){block}.function)({})", values.join(", "));
        format!("({block}.type ? {captured} : {plain})")
    }

    pub(super) fn callable(&self, made: usize) -> String {
        if let Some(name) = self.callables.borrow().get(&made) {
            return name.clone();
        }
        let name = self.tag(Type::Function(made));
        self.callables.borrow_mut().insert(made, name.clone());
        name
    }

    pub(super) fn write_callable(&self, made: usize, out: &mut super::emit::Out) {
        let name = self.callable(made);
        out.gap();
        let (takes, gives) = &self.program.callables[made];
        let mut params: Vec<_> = takes
            .iter()
            .filter(|ty| **ty != Type::Unit)
            .map(|ty| match ty {
                Type::Text => VIEW.to_string(),
                _ => self.c_type(*ty),
            })
            .collect();
        let result = gives_prefix(&self.c_type(*gives));
        let kind = self.signatures[made];
        if !kind.captured || kind.plain {
            out.line(&format!(
                "typedef {result}(*{name})({});",
                params.join(", ")
            ));
        }
        if kind.captured {
            params.insert(0, "hilen_closure *".to_string());
            out.line(&format!(
                "typedef {result}(*closure_{name})({});",
                params.join(", ")
            ));
        }
    }

    pub(super) fn write_copies(&self, at: usize, out: &mut super::emit::Out) {
        let function = self.function_at(at);
        let Some(captures) = &function.captures else {
            return;
        };
        let copies = self.copies_name(at);
        out.line(&format!("typedef struct {copies} {{"));
        for (local, name) in captures.iter().zip(self.copy_names(at)) {
            let ty = function.locals[*local];
            if ty == Type::Unit {
                continue;
            }
            out.line(&format!("    {};", declare(&self.c_type(ty), &name)));
        }
        out.line(&format!("}} {copies};"));
    }

    /// A call of a C function of an `import C` block. `args` are the
    /// values of the parameters that C does not give back through, `outs`
    /// the places of the others.
    pub(super) fn foreign_call(
        &mut self,
        index: usize,
        args: &[Expr],
        outs: &[Place],
        f: &mut Frame,
    ) -> Result<CExpr, Error> {
        self.ask(index);
        let program = self.program;
        let function = &program.functions[index];
        let foreign = function.foreign.as_ref().ok_or_else(refused)?;
        let mut held = Vec::new();
        let mut taken = Vec::new();
        let waiting = f.waiting.len();
        for arg in args {
            let (read, owned) = self.operand(arg, f)?;
            if owned {
                self.wait(arg.ty, &read, f);
                taken.push((arg.ty, read.text.clone()));
            }
            held.push((arg.ty, f.hold(read, self.c_type(arg.ty))));
        }
        f.waiting.truncate(waiting);
        let (types, held): (Vec<Type>, Vec<Held>) = held.into_iter().unzip();
        let given = f.settle(held);
        let mut values = Vec::with_capacity(function.params);
        let mut slots = Vec::new();
        let mut copies = Vec::new();
        let mut inputs = types.iter().zip(&given);
        for (at, out) in foreign.outs.iter().enumerate() {
            if *out {
                let kind = c_kind(&program.structs, function.locals[at]).ok_or_else(refused)?;
                let kept = foreign.kept.get(at).copied().unwrap_or(false);
                let slot = f.slot(&self.c_side(kind, kept), "out", "nullptr");
                values.push(format!("&{slot}"));
                slots.push(slot);
            } else {
                let (ty, value) = inputs.next().ok_or_else(refused)?;
                values.push(self.c_value(*ty, value, &mut copies, f)?);
            }
        }
        if foreign.constant {
            let kind = c_kind(&program.structs, function.result).ok_or_else(refused)?;
            if !matches!(kind, CKind::Text { .. }) {
                return Ok(CExpr::fixed(function.symbol.clone()));
            }
        }
        let call = if foreign.constant {
            function.symbol.clone()
        } else {
            format!("{}({})", function.symbol, values.join(", "))
        };
        let raw = if function.result == Type::Unit {
            f.call(format!("{call};"));
            None
        } else {
            let kind = c_kind(&program.structs, function.result).ok_or_else(refused)?;
            // A number goes on as it is, so the call goes into the line that
            // reads it where it can. A text or a handle is read more than
            // once, so it gets a local. C gives a text as `char *`, `const
            // char *` or `const unsigned char *`, so its local takes the
            // type of the call.
            Some(match kind {
                CKind::Real | CKind::Single | CKind::Whole(_) | CKind::Bool => {
                    f.given(&self.c_side(kind, false), &call).text
                }
                CKind::Text { .. } => f.temp("auto", "raw", &call, true).text,
                CKind::Handle { .. } => f.temp(&self.c_side(kind, false), "raw", &call, true).text,
            })
        };
        let free = foreign.frees.clone().unwrap_or_else(|| FREE.to_string());
        let owned_at = |at: usize, kind: CKind| {
            matches!(kind, CKind::Text { .. }) && !foreign.kept.get(at).copied().unwrap_or(true)
        };
        let mut places = outs.iter().zip(slots);
        for (at, out) in foreign.outs.iter().enumerate() {
            if !*out {
                continue;
            }
            let (place, slot) = places.next().ok_or_else(refused)?;
            let kind = c_kind(&program.structs, place.ty).ok_or_else(refused)?;
            let freed = owned_at(at, kind).then_some(free.as_str());
            let made = self.of_c(place.ty, &slot, freed, &function.symbol, f)?;
            self.set(place, made, f)?;
        }
        let made = match raw {
            Some(raw) => {
                let kind = c_kind(&program.structs, function.result).ok_or_else(refused)?;
                let freed = owned_at(function.params, kind).then_some(free.as_str());
                self.of_c(function.result, &raw, freed, &function.symbol, f)?
            }
            None => CExpr::none(),
        };
        // A text C gives back can point into a value the call took.
        for (ty, value) in taken {
            self.release(ty, &value, f);
        }
        for copy in copies {
            f.call(format!("Text_drop({copy});"));
        }
        Ok(made)
    }

    /// A value of Hilen as C takes it: a text as the address of its bytes,
    /// which is null for the `None` of a `Text?`. C reads a text up to a 0
    /// byte, which only a text in quotes or a constant is sure to have, so
    /// any other text gets one from `hilen_terminated`, with the copy it
    /// may need in a local of `copies`.
    fn c_value(
        &self,
        ty: Type,
        value: &str,
        copies: &mut Vec<String>,
        f: &mut Frame,
    ) -> Result<String, Error> {
        let kind = c_kind(&self.program.structs, ty).ok_or_else(refused)?;
        Ok(match kind {
            CKind::Text { .. } if is_literal_text(value) => format!("{}.bytes", view_of(value, f)),
            CKind::Text { .. } => {
                let copy = f.slot("Text", "held", "{}");
                let bytes = format!("hilen_terminated({}, &{copy})", view_of(value, f));
                copies.push(copy);
                bytes
            }
            _ => value.to_string(),
        })
    }

    /// A value of Hilen from what C gave. A text is copied, and `free`
    /// frees the one of C after its copy when the program owns it.
    fn of_c(
        &mut self,
        ty: Type,
        raw: &str,
        free: Option<&str>,
        name: &str,
        f: &mut Frame,
    ) -> Result<CExpr, Error> {
        let kind = c_kind(&self.program.structs, ty).ok_or_else(refused)?;
        Ok(match kind {
            CKind::Real | CKind::Single | CKind::Whole(_) => CExpr::fixed(raw),
            CKind::Bool => CExpr::fixed(format!("(bool){raw}")),
            CKind::Text { optional } | CKind::Handle { optional, .. } => {
                let (held, address) = if matches!(kind, CKind::Text { .. }) {
                    let copy = f.temp(
                        "Text",
                        "text",
                        &format!("Text_of_c((const char *){raw})"),
                        true,
                    );
                    if let Some(free) = free {
                        if free == FREE {
                            self.include(STDLIB_H);
                        }
                        f.call(format!("{free}({raw});"));
                    }
                    let bytes = format!("{}.view.bytes", copy.text);
                    (copy, bytes)
                } else {
                    (CExpr::fixed(raw), raw.to_string())
                };
                if !optional {
                    f.call(format!(
                        "hilen_refuse_null({address}, {});",
                        super::places::c_string(name)
                    ));
                }
                held
            }
        })
    }

    /// The C type of a value a C function takes or gives. A `CText`,
    /// `kept`, is a text C keeps for itself.
    fn c_side(&self, kind: CKind, kept: bool) -> String {
        match kind {
            CKind::Real => "double".to_string(),
            CKind::Single => "float".to_string(),
            CKind::Whole(whole) => super::types::whole_type(whole).to_string(),
            CKind::Bool => "bool".to_string(),
            CKind::Text { .. } if kept => "const char *".to_string(),
            CKind::Text { .. } => "char *".to_string(),
            CKind::Handle { at, .. } => self.handle_type(at),
        }
    }
}

/// The function of the C library that frees a text C gives, when its
/// `import C` block names no other one.
const FREE: &str = "free";
/// The header of C that declares `free`.
pub(super) const STDLIB_H: &str = "stdlib.h";

/// A C type in front of a name, with the space C puts there.
pub(super) fn gives_prefix(c_type: &str) -> String {
    if c_type.ends_with('*') {
        c_type.to_string()
    } else {
        format!("{c_type} ")
    }
}

/// The local a value is read from, when it is a local or a part of one.
fn root_local(expr: &Expr) -> Option<usize> {
    match &expr.kind {
        ExprKind::Local(local) => Some(*local),
        ExprKind::Part { base, .. }
        | ExprKind::Element { base, .. }
        | ExprKind::Value { base, .. }
        | ExprKind::Unwrap { value: base, .. }
        | ExprKind::Heap(HeapOp::Deref { base, .. }) => root_local(base),
        _ => None,
    }
}

/// The C local of a local of Hilen, `self` for the `(*self)` of a method
/// that changes its struct.
fn root_name(place: &str) -> String {
    let place = place.strip_prefix("(*").unwrap_or(place);
    place
        .chars()
        .take_while(|letter| letter.is_ascii_alphanumeric() || *letter == '_')
        .collect()
}

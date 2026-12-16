//! The C of a function: its head, its locals, its statements and the
//! drops where the code leaves a block or the function.

use std::rc::Rc;

use super::{
    Writer,
    calls::Use,
    emit::{CExpr, Effect, Frame, Held, Loop, Node, declare, member, pointer},
    numbers::letters_of,
    print::Line,
    quoted::{Locals, local_kinds},
    texts::{VIEW, literal_view, view_of},
    value::{refused, wrapped},
};
use crate::{
    error::Error,
    typed::{Block, Expr, ExprKind, Place, Statement, Type},
};

impl Writer<'_> {
    /// The C of the function at `at`.
    pub(super) fn function(&mut self, at: usize) -> Result<Vec<Node>, Error> {
        if let Some(symbol) = self.function_at(at).import_c.clone() {
            return self.import_c(at, &symbol);
        }
        let function = self.function_at(at);
        let body = function.body.as_ref().ok_or_else(refused)?;
        let (params, lines) = self.function_parts(at, false)?;
        let params = params.join(", ");
        let gives = self.gives_type(at);
        let linkage = if self.linked(at) { "" } else { "static " };
        let head = format!(
            "{linkage}{}",
            declare(&gives, &format!("{}({params})", self.functions[at]))
        );
        let mine = function.pos.origin == self.origin;
        Ok(vec![Node::Nest {
            arms: vec![(head, lines)],
            effect: Effect::default(),
            mark: mine.then_some(function.pos.line),
            end: body
                .lines
                .as_ref()
                .and_then(|lines| lines.end)
                .filter(|_| mine),
        }])
    }

    pub(super) fn function_parts(
        &mut self,
        at: usize,
        hook: bool,
    ) -> Result<(Vec<String>, Vec<Node>), Error> {
        let function = self.function_at(at);
        let body = function.body.as_ref().ok_or_else(refused)?;
        let mut f = Frame::new(self.names.clone(), at);
        if hook {
            f.names.keep("self");
            if let Some(owner) = function.method_of
                && self.program.structs[owner].drop == Some(at)
            {
                f.drop_exit = Some(false);
            }
        }
        f.types.clone_from(&function.locals);
        let Locals {
            quoted,
            counters,
            atomics,
        } = local_kinds(body, &function.locals, function.params, self.program);
        f.atomics = atomics;
        f.owned = (0..function.locals.len())
            .map(|local| function.drops_last(local) && !quoted[local] && f.atomics[local].is_none())
            .collect();
        f.lent = (0..function.locals.len())
            .map(|local| function.lent.contains(&local))
            .collect();
        f.views = (0..function.locals.len())
            .map(|local| quoted[local] || self.is_view(at, local))
            .collect();
        f.quoted.clone_from(&quoted);
        f.result = function.result;
        f.pure = Rc::clone(&self.pure);
        for (local, ty) in function.locals.iter().enumerate() {
            let base = function
                .names
                .get(local)
                .map_or_else(|| format!("local{local}"), Clone::clone);
            let name = if local == 0 && hook {
                "self".to_string()
            } else if *ty == Type::Unit {
                String::new()
            } else {
                f.names.local(&base)
            };
            f.locals.push(name);
        }
        let mut params = Vec::new();
        for local in self.first_param(at)..function.params {
            if function.locals[local] == Type::Unit {
                continue;
            }
            params.push(declare(&self.param_type(at, local), &f.locals[local]));
        }
        if (function.struct_method || function.changing) && !f.locals[0].is_empty() {
            f.locals[0] = format!("(*{})", f.locals[0]);
        }
        let locals: Vec<(usize, Type)> = function.locals.iter().copied().enumerate().collect();
        for (local, ty) in locals.into_iter().skip(function.params) {
            if counters.contains(&local) {
                continue;
            }
            // A value the checker knows while it builds has no C.
            if let Some(inner) = f.atomics[local] {
                if matches!(inner, Type::Struct(_) | Type::Handle(_)) {
                    f.line(format!(
                        "_Atomic({}) {} = ({}){{}};",
                        self.c_type(inner),
                        f.locals[local],
                        self.c_type(inner)
                    ));
                    continue;
                }
                let native = format!("_Atomic {}", self.c_type(inner));
                f.line(format!("{native} {} = 0;", f.locals[local]));
                f.declared.push((f.locals[local].clone(), native));
                continue;
            }
            let c_type = if quoted[local] {
                VIEW.to_string()
            } else {
                self.c_type(ty)
            };
            if ty == Type::Unit || c_type == "void" {
                continue;
            }
            let zero = self.zero_init(ty);
            f.line(format!("{} = {zero};", declare(&c_type, &f.locals[local])));
            f.declared.push((f.locals[local].clone(), c_type));
        }
        for local in 0..function.params {
            // A changed parameter the function does not take is a copy of
            // its own.
            if function.changed_params.contains(&local) && !function.taking.contains(&local) {
                let ty = function.locals[local];
                let read = CExpr {
                    text: f.locals[local].clone(),
                    reads: vec![local],
                    memory: false,
                };
                let copy = self.cloned(ty, read, &mut f);
                if copy.text != f.locals[local] {
                    f.assign(local, format!("{} = {};", f.locals[local], copy.text));
                }
            }
        }
        self.take_copies(at, &mut f);
        let tail = self.block(body, &mut f)?;
        // With no value at its end the body ends at its `}`, where its
        // locals are dropped.
        if body.tail.is_none()
            && let Some(end) = body.lines.as_ref().and_then(|lines| lines.end)
        {
            f.mark = Some(end);
        }
        let tail = f.hold(tail, self.c_type(function.result));
        // A parameter the body never changes belongs to the caller. Every
        // other local is dropped, the ones of the blocks at their ends.
        for (local, ty) in function.locals.iter().enumerate() {
            if f.owned[local] && self.counted(*ty) {
                let name = f.locals[local].clone();
                self.release(*ty, &name, &mut f);
            }
        }
        let tail = f.settle_one(tail);
        let leaves = body.tail.is_none() && function.result != Type::Unit;
        if !leaves {
            self.give_back(at, &tail, &mut f);
        }
        if f.drop_exit == Some(true) {
            f.line("drop_fields: ;");
        }
        Ok((params, f.done()))
    }

    /// The `return` of the function at `at` with the value `value`.
    fn give_back(&self, at: usize, value: &str, f: &mut Frame) {
        let function = self.function_at(at);
        if function.result != Type::Unit && !value.is_empty() {
            f.line(format!("return {value};"));
        }
    }

    /// The head of the function at `at` with the types of its parameters,
    /// for a declaration in front of the code.
    pub(super) fn prototype(&self, at: usize) -> String {
        let function = self.function_at(at);
        let params: Vec<String> = (self.first_param(at)..function.params)
            .filter(|local| function.locals[*local] != Type::Unit)
            .map(|local| self.param_type(at, local))
            .collect();
        let params = params.join(", ");
        let linkage = if self.linked(at) { "" } else { "static " };
        format!(
            "{linkage}{}",
            declare(
                &self.gives_type(at),
                &format!("{}({params})", self.functions[at])
            )
        )
    }

    pub(super) fn param_type(&self, at: usize, local: usize) -> String {
        let function = self.function_at(at);
        if local == 0 && function.captures.is_some() {
            return "hilen_closure *".to_string();
        }
        if local == 0 && (function.struct_method || function.changing) {
            let address = pointer(&self.c_type(function.locals[0]));
            return if function.changing || function.taking.contains(&0) {
                address
            } else {
                format!("const {address}")
            };
        }
        if self.is_view(at, local) {
            return VIEW.to_string();
        }
        self.c_type(function.locals[local])
    }

    /// The C type the function at `at` gives back.
    pub(super) fn gives_type(&self, at: usize) -> String {
        self.c_type(self.function_at(at).result)
    }

    /// The statements of a block, and the C of the value it ends with.
    pub(super) fn block(&mut self, block: &Block, f: &mut Frame) -> Result<CExpr, Error> {
        let lines = block.lines.as_deref();
        for (at, step) in block.steps.iter().enumerate() {
            if let Some(line) = lines.and_then(|lines| lines.steps.get(at)) {
                f.mark = Some(*line);
            }
            self.statement(step, f)?;
        }
        let value = match &block.tail {
            Some(tail) => {
                if let Some(line) = lines.and_then(|lines| lines.tail) {
                    f.mark = Some(line);
                }
                self.value(tail, f)?
            }
            None => CExpr::none(),
        };
        if block.drops.is_empty() {
            return Ok(value);
        }
        let ty = block.tail.as_ref().map_or(Type::Unit, |tail| tail.ty);
        let held = f.hold(value, self.c_type(ty));
        let tail = f.mark;
        if let Some(line) = lines.and_then(|lines| lines.end) {
            f.mark = Some(line);
        }
        self.drop_locals(&block.drops, f);
        // The code that takes the value, like a `return`, stands for the
        // line of the value.
        if block.tail.is_some() {
            f.mark = tail;
        }
        Ok(CExpr::fixed(f.settle_one(held)))
    }

    fn statement(&mut self, statement: &Statement, f: &mut Frame) -> Result<(), Error> {
        match statement {
            // A local that reads a value where it stays gets it with no
            // copy.
            Statement::Set { place, value, .. } if f.atomics[place.local].is_some() => {
                let ExprKind::Call { args, .. } = &value.kind else {
                    return Err(refused());
                };
                let input = self.value(&args[0], f)?;
                let name = &f.locals[place.local];
                let line = if matches!(args[0].ty, Type::Struct(_) | Type::Handle(_)) {
                    format!("atomic_store(&{name}, ({}));", input.text)
                } else {
                    format!("{name} = {};", input.text)
                };
                f.assign(place.local, line);
            }
            Statement::Set { place, value, .. } if quoted_set(place, f) => {
                let letters = letters_of(value).ok_or_else(refused)?;
                let name = f.locals[place.local].clone();
                f.assign(place.local, format!("{name} = {};", literal_view(letters)));
            }
            Statement::Set { place, value, .. } if lent_local(place, f) => {
                let (read, _) = self.operand(value, f)?;
                self.set(place, read, f)?;
            }
            Statement::Set {
                place,
                value,
                first,
            } => {
                let computed = self.value(value, f)?;
                self.set_step(place, computed, *first, f)?;
            }
            Statement::Run(Expr {
                kind:
                    ExprKind::Call {
                        function,
                        args,
                        changed,
                    },
                ty,
            }) if !self.counted(*ty) => {
                self.invoke(*function, args, changed.as_ref(), Use::Discard, f)?;
            }
            Statement::Run(expr) => {
                let computed = self.value(expr, f)?;
                if self.counted(expr.ty) {
                    self.release(expr.ty, &computed.text, f);
                }
            }
            Statement::Each {
                element,
                list,
                body,
            } => self.each(*element, list, body, f)?,
            Statement::While { condition, body } => self.repeat(condition, body, f)?,
            Statement::Unrolled(bodies) => self.unrolled(bodies, f)?,
            Statement::For {
                counter,
                from,
                to,
                inclusive,
                body,
            } => self.count(*counter, (from, to), *inclusive, body, f)?,
            Statement::Break(drops) => {
                self.drop_locals(drops, f);
                Self::leave(true, f)?;
            }
            Statement::Continue(drops) => {
                self.drop_locals(drops, f);
                Self::leave(false, f)?;
            }
            Statement::Return(value, drops) => {
                let given = match value {
                    Some(value) => {
                        let computed = self.value(value, f)?;
                        Some(f.hold(computed, self.c_type(value.ty)))
                    }
                    None => None,
                };
                self.drop_locals(drops, f);
                self.leave_function(given, f);
            }
            Statement::Bail {
                held,
                option,
                stops,
                drops,
            } => self.bail(*held, (*option, *stops), drops, f),
        }
        Ok(())
    }

    /// Drops the locals `drops` the code leaves, in their order. Each one
    /// holds nothing after it, so nothing drops it again.
    pub(super) fn drop_locals(&mut self, drops: &[usize], f: &mut Frame) {
        for &local in drops {
            let ty = f.types[local];
            if !self.counted(ty) || f.views[local] || f.atomics[local].is_some() {
                continue;
            }
            let name = f.locals[local].clone();
            self.release(ty, &name, f);
            let zero = format!("{name} = {};", self.zero(ty));
            f.zeros.push(zero.clone());
            f.assign(local, zero);
        }
    }

    pub(super) fn cancel_point(&mut self, ty: Type, value: &CExpr, f: &mut Frame) {
        f.open();
        if self.counted(ty) && !value.text.is_empty() {
            self.release(ty, &value.text, f);
        }
        let function = self.function_at(f.function);
        let drops: Vec<_> = function
            .dropped
            .iter()
            .copied()
            .filter(|&local| function.owns(local))
            .collect();
        self.drop_locals(&drops, f);
        let zero = (f.result != Type::Unit)
            .then(|| f.hold(CExpr::fixed(self.zero(f.result)), self.c_type(f.result)));
        self.leave_function(zero, f);
        let cleanup = f.close();
        f.nest(vec![("if (hilen_task_cancelled())".to_string(), cleanup)]);
    }

    /// Leaves the function with `given`, what it gives. The values that
    /// wait and every local the function owns are dropped first, as at
    /// the end of the body.
    fn leave_function(&mut self, given: Option<Held>, f: &mut Frame) {
        for (ty, waiting) in f.waiting.clone() {
            self.release(ty, &waiting, f);
        }
        for block in f.holds.clone() {
            f.call(format!("{block}->busy -= 1;"));
        }
        for local in 0..f.types.len() {
            let ty = f.types[local];
            if f.owned[local] && self.counted(ty) {
                let name = f.locals[local].clone();
                self.release(ty, &name, f);
            }
        }
        let value = given.map(|held| f.settle_one(held)).unwrap_or_default();
        if let Some(used) = &mut f.drop_exit {
            *used = true;
            f.line("goto drop_fields;");
        } else if value.is_empty() {
            f.line("return;");
        } else {
            f.line(format!("return {value};"));
        }
    }

    /// The `?` behind a value that the local `held` keeps. A value that is
    /// not the first case of its enum leaves the function: with the `Err`
    /// of a `Result` and its reason, or with `None`, and drops the locals
    /// `drops` first. In `main`, which `stops` says, the program tells the
    /// reason and ends.
    fn bail(&mut self, held: usize, (option, stops): (bool, bool), drops: &[usize], f: &mut Frame) {
        let held_type = f.types[held];
        let name = f.locals[held].clone();
        let failed = self.is_case(held_type, &name, 1);
        let reason = match held_type {
            Type::Struct(index) if !option => {
                let ty = self.program.structs[index].cases[1].data[0];
                Some((ty, format!("{name}{}", self.case_value(held_type, 1, 0))))
            }
            _ => None,
        };
        f.open();
        if stops {
            if let Some((ty, value)) = &reason {
                if *ty == Type::Text {
                    f.call(format!("hilen_fail_text({});", view_of(value, f)));
                } else {
                    f.call("hilen_print_error_begin();");
                    let mut line = Line::default();
                    line.letters("error: ");
                    self.write_inside(*ty, value, &mut line, f);
                    line.letters("\n");
                    line.flush(f);
                    f.call("hilen_expect_failed();");
                }
            }
        } else {
            // `Err` and `None` are the second case of their enums. The
            // reason moves out of the local, which holds zeros then.
            let data = match &reason {
                Some((error, reason)) => {
                    let ty = self.c_type(*error);
                    vec![f.temp(&ty, "reason", reason, false).text]
                }
                None => Vec::new(),
            };
            f.assign(held, format!("{name} = {};", self.zero(held_type)));
            let given = self.variant(f.result, 1, &data);
            let given = f.hold(CExpr::fixed(given), self.c_type(f.result));
            self.drop_locals(drops, f);
            self.leave_function(Some(given), f);
        }
        let out = f.close();
        f.nest(vec![(format!("if ({failed})"), out)]);
    }

    /// An `if`, which gives a value of the type `ty`.
    pub(super) fn branch(
        &mut self,
        condition: &Expr,
        then: &Block,
        otherwise: &Block,
        ty: Type,
        f: &mut Frame,
    ) -> Result<CExpr, Error> {
        // The slot stands above the condition, so a call of the condition
        // is the line right above the `if`.
        let result = if ty == Type::Unit {
            None
        } else {
            let c_type = self.c_type(ty);
            Some(f.slot(&c_type, "chosen", &self.zero_init(ty)))
        };
        let holds = self.truth(condition, f)?;
        let mut arms = Vec::new();
        for (head, block) in [
            (format!("if {}", wrapped(&holds.text)), then),
            ("else".to_string(), otherwise),
        ] {
            f.open();
            let value = self.block(block, f)?;
            // A block that leaves its function or its loop gives no value.
            if let Some(result) = &result
                && block.tail.is_some()
                && !value.text.is_empty()
            {
                f.line(format!("{result} = {};", value.text));
            }
            let lines = f.close();
            if head == "else" && lines.is_empty() {
                continue;
            }
            arms.push((head, lines));
        }
        f.nest(arms);
        Ok(result.map_or_else(CExpr::none, CExpr::fixed))
    }

    /// A `while`. The test runs in front of each step.
    fn repeat(&mut self, condition: &Expr, body: &Block, f: &mut Frame) -> Result<(), Error> {
        f.open();
        let holds = self.truth(condition, f)?;
        let test = f.close();
        f.loops.push(Loop::Plain { exit: None });
        f.open();
        let head = if test.is_empty() {
            format!("while {}", wrapped(&holds.text))
        } else {
            f.extend(test);
            f.line(format!("if (!{}) break;", wrapped(&holds.text)));
            "while (1)".to_string()
        };
        self.block(body, f)?;
        let inside = f.close();
        let Some(Loop::Plain { exit }) = f.loops.pop() else {
            return Err(refused());
        };
        f.nest(vec![(head, inside)]);
        f.exit_label(exit);
        Ok(())
    }

    /// A loop the checker wrote out, 1 block for each element. `continue`
    /// goes to the next block and `break` behind the last one.
    fn unrolled(&mut self, bodies: &[Block], f: &mut Frame) -> Result<(), Error> {
        let done = f.label("done");
        let mut left = false;
        for body in bodies {
            let next = f.label("next");
            f.loops.push(Loop::Unrolled {
                next: next.clone(),
                next_used: false,
                done: done.clone(),
                done_used: false,
            });
            f.open();
            self.block(body, f)?;
            let inside = f.close();
            let Some(Loop::Unrolled {
                next_used,
                done_used,
                ..
            }) = f.loops.pop()
            else {
                return Err(refused());
            };
            f.nest(vec![(String::new(), inside)]);
            if next_used {
                f.line(format!("{next}: ;"));
            }
            left |= done_used;
        }
        if left {
            f.line(format!("{done}: ;"));
        }
        Ok(())
    }

    /// A `for` over numbers. The counter is the local `counter`, and `to`
    /// is computed once, in front of the first step.
    fn count(
        &mut self,
        counter: usize,
        (from, to): (&Expr, &Expr),
        inclusive: bool,
        body: &Block,
        f: &mut Frame,
    ) -> Result<(), Error> {
        // Both ends are of the type of the counter.
        let ty = from.ty;
        let c_type = self.c_type(ty);
        let first = self.value(from, f)?;
        let first = f.hold(first, c_type.clone());
        let last = self.value(to, f)?;
        let last = if matches!(to.kind, ExprKind::Number(_) | ExprKind::Whole(_)) {
            last
        } else {
            self.fixed(last, ty, "last", f)
        };
        let first = f.settle_one(first);
        let name = f.locals[counter].clone();
        let comparison = if inclusive { "<=" } else { "<" };
        let head = format!(
            "for ({c_type} {name} = {first}; {name} {comparison} {}; {name}++)",
            last.text
        );
        let safe_step = matches!(
            (ty, &to.kind),
            (Type::Whole(whole), ExprKind::Whole(bits)) if *bits < whole.most()
        );
        let counting = if inclusive && !safe_step {
            Loop::Count {
                next: f.label("next"),
                used: false,
                exit: None,
            }
        } else {
            Loop::Plain { exit: None }
        };
        f.loops.push(counting);
        f.open();
        self.block(body, f)?;
        let exit = match f.loops.pop() {
            Some(Loop::Plain { exit }) => exit,
            Some(Loop::Count { next, used, exit }) => {
                if let Some(end) = body.lines.as_ref().and_then(|lines| lines.end) {
                    f.mark = Some(end);
                }
                if used {
                    f.line(format!("{next}: ;"));
                }
                // The inclusive end can be the largest value of the counter type.
                f.line(format!("if ({name} == {}) break;", last.text));
                exit
            }
            _ => return Err(refused()),
        };
        let inside = f.close();
        f.nest(vec![(head, inside)]);
        f.exit_label(exit);
        Ok(())
    }

    /// A `for .. in`. The array is computed once, and the local `element`
    /// gets each of its elements in turn.
    fn each(
        &mut self,
        element: usize,
        list: &Expr,
        body: &Block,
        f: &mut Frame,
    ) -> Result<(), Error> {
        let Type::Array(at) = list.ty else {
            return Err(refused());
        };
        let element_type = self.program.arrays[at];
        let (read, owned) = if self.viewable(list, [], &[body], f) {
            self.operand_read(list, f)?
        } else {
            self.operand(list, f)?
        };
        let read = if owned || !read.reads.is_empty() || read.memory {
            self.fixed(read, list.ty, "list", f)
        } else {
            read
        };
        // An array in a heap keeps the heap from a change while the loop
        // walks it.
        let holding = if Self::through_heap(list) {
            self.held_block(list, f)?
        } else {
            None
        };
        if let Some(block) = &holding {
            f.call(format!("{block}->busy += 1;"));
            f.holds.push(block.clone());
        }
        let count = f.temp("int64_t", "count", &member(&read.text, ".count"), false);
        let index = f.names.local("at");
        let c_type = self.c_type(element_type);
        // A heap stays in its array, and the element is a `Weak` to it.
        let held = match element_type {
            Type::Heap(at) => Type::Weak(at),
            other => other,
        };
        let place = Place {
            local: element,
            reals: 0..self.parts(held),
            hops: Vec::new(),
            ty: held,
        };
        f.loops.push(Loop::Plain { exit: None });
        f.open();
        let item = CExpr::fixed(format!(
            "(({}){}.data)[{index}]",
            pointer(&c_type),
            read.text
        ));
        self.set(&place, item, f)?;
        // An array of its own waits while the body runs, which can leave
        // the function.
        let waiting = f.waiting.len();
        if owned {
            f.waiting.push((list.ty, read.text.clone()));
        }
        self.block(body, f)?;
        f.waiting.truncate(waiting);
        let inside = f.close();
        let Some(Loop::Plain { exit }) = f.loops.pop() else {
            return Err(refused());
        };
        f.nest(vec![(
            format!(
                "for (int64_t {index} = 0; {index} < {}; {index}++)",
                count.text
            ),
            inside,
        )]);
        f.exit_label(exit);
        if let Some(block) = holding {
            f.holds.pop();
            f.call(format!("{block}->busy -= 1;"));
        }
        self.done_with(list.ty, &read.text, owned, f);
        Ok(())
    }

    /// `break`, which jumps behind the innermost loop, or with `exit`
    /// false `continue`, which goes on with its next step.
    fn leave(exit: bool, f: &mut Frame) -> Result<(), Error> {
        let switched = f.switches.last() == Some(&f.loops.len());
        let line = match f.loops.last_mut() {
            Some(Loop::Plain { exit: label } | Loop::Count { exit: label, .. })
                if exit && switched =>
            {
                let label = label.get_or_insert_with(|| f.names.fresh("done"));
                format!("goto {label};")
            }
            Some(Loop::Plain { .. }) => if exit { "break;" } else { "continue;" }.to_string(),
            Some(Loop::Count { next, used, .. }) => {
                if exit {
                    "break;".to_string()
                } else {
                    *used = true;
                    format!("goto {next};")
                }
            }
            Some(Loop::Unrolled {
                next,
                next_used,
                done,
                done_used,
            }) => {
                if exit {
                    *done_used = true;
                    format!("goto {done};")
                } else {
                    *next_used = true;
                    format!("goto {next};")
                }
            }
            None => return Err(refused()),
        };
        f.line(line);
        Ok(())
    }
}

/// The place is a local that reads a value where it stays.
pub(super) fn lent_local(place: &Place, f: &Frame) -> bool {
    place.hops.is_empty() && f.lent.get(place.local).copied().unwrap_or(false)
}

/// The `Set` gives a local that holds a text in quotes its whole life the
/// only value it ever has. A text has no part that is a text.
fn quoted_set(place: &Place, f: &Frame) -> bool {
    place.hops.is_empty()
        && place.ty == Type::Text
        && f.quoted.get(place.local).copied().unwrap_or(false)
}

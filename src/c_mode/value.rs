//! The C of a value, which follows `Generator::value` of the code
//! generator step by step. A value that holds a list, a text, a function
//! value or a heap is a copy of its own, which the code that gets it drops
//! or gives to a place. A value read where it stays is borrowed, with no
//! copy.

use super::{
    Writer,
    calls::Use,
    emit::{CExpr, Frame, address_of},
    texts::{is_literal_text, is_view_local, literal_text, view_of},
    types::list_class,
};
use crate::{
    error::Error,
    library::element_lookup,
    meta::Known,
    typed::{Expr, ExprKind, Statement, Type, heap::HeapOp},
};

impl Writer<'_> {
    /// The C of a value of its own.
    pub(super) fn value(&mut self, expr: &Expr, f: &mut Frame) -> Result<CExpr, Error> {
        Ok(match &expr.kind {
            ExprKind::Number(number) => CExpr::fixed(self.number(*number, expr.ty)),
            ExprKind::Whole(bits) => CExpr::fixed(self.whole(*bits, expr.ty)),
            ExprKind::Closure {
                symbol,
                captures,
                lent,
            } => self.function_value(symbol, captures, lent, f)?,
            ExprKind::CallValue { function, args } => self.call_value(function, args, f)?,
            ExprKind::Convert(inner) => {
                let value = self.value(inner, f)?;
                self.convert(inner.ty, expr.ty, value, f)
            }
            ExprKind::Borrowed(inner, _) => {
                let (read, _) = self.operand(inner, f)?;
                if inner.ty == Type::Text && is_view_local(&read.text, f) {
                    CExpr::fixed(format!("(Text){{{}, 0}}", read.text))
                } else {
                    read
                }
            }
            ExprKind::Cloned(inner) if inner.borrowed_branch() => {
                let read = self.value(inner, f)?;
                self.cloned(inner.ty, read, f)
            }
            ExprKind::Cloned(inner) => self.value(inner, f)?,
            ExprKind::MovedOut { local, part, place } => {
                // The part leaves zeros where it stood, so the drop of the
                // rest does not reach it.
                let value = match place {
                    Some(place) => {
                        let spot = self.reach(place, false, f)?;
                        let c_type = self.c_type(part.ty);
                        let moved = f.temp(&c_type, "moved", spot.text(), spot.memory());
                        self.write_spot(&spot, &self.zero(part.ty), f);
                        moved
                    }
                    None => {
                        let value = self.value(part, f)?;
                        self.fixed(value, part.ty, "moved", f)
                    }
                };
                let local_type = f.types[*local];
                let name = f.locals[*local].clone();
                self.release(local_type, &name, f);
                f.assign(*local, format!("{name} = {};", self.zero(local_type)));
                value
            }
            ExprKind::Bits { op, left, right } => {
                let first = self.value(left, f)?;
                let first = f.hold(first, self.c_type(left.ty));
                let second = self.value(right, f)?;
                let second = f.hold(second, self.c_type(right.ty));
                let both = f.settle(vec![first, second]);
                self.bits(*op, expr.ty, &both[0], (&both[1], right.ty), f)
            }
            ExprKind::Flip(inner) => {
                let value = self.value(inner, f)?;
                value.with(format!("({})~{}", self.c_type(expr.ty), value.text))
            }
            ExprKind::Mutable(_) => return Err(refused()),
            ExprKind::Local(_) => {
                let read = self.borrowed(expr, f)?.ok_or_else(refused)?;
                self.cloned(expr.ty, read, f)
            }
            ExprKind::Heap(op) => self.heap_op(op, expr, f)?,
            ExprKind::Constant { index, value } => self.constant_use(*index, value, f)?,
            ExprKind::Part { base, reals } => match self.borrowed(expr, f)? {
                Some(read) => self.cloned(expr.ty, read, f),
                None => {
                    let whole = self.value(base, f)?;
                    let whole = self.fixed(whole, base.ty, "whole", f);
                    let part =
                        whole.with(self.part_text(base.ty, &whole.text, reals.clone(), expr.ty));
                    if self.counted(base.ty) {
                        let part = self.cloned(expr.ty, part, f);
                        let part = self.fixed(part, expr.ty, "part", f);
                        self.release(base.ty, &whole.text, f);
                        part
                    } else {
                        part
                    }
                }
            },
            ExprKind::Negate(inner) => {
                let value = self.value(inner, f)?;
                self.negated(expr.ty, value, f)
            }
            ExprKind::Binary { op, left, right } => {
                let first = self.value(left, f)?;
                let first = f.hold(first, self.c_type(left.ty));
                let second = self.value(right, f)?;
                let second = f.hold(second, self.c_type(right.ty));
                let both = f.settle(vec![first, second]);
                self.arithmetic(*op, expr.ty, &both[0], &both[1], f)
            }
            ExprKind::Literal(fields) => {
                let mut held = Vec::with_capacity(fields.len());
                let waiting = f.waiting.len();
                for (_, field) in fields {
                    let value = self.value(field, f)?;
                    self.wait(field.ty, &value, f);
                    held.push(f.hold(value, self.c_type(field.ty)));
                }
                f.waiting.truncate(waiting);
                let (whole, texts) = f.settle_parts(held);
                // A field of no parts has the place of the next one, and
                // nothing to set.
                let placed: Vec<(usize, String)> = fields
                    .iter()
                    .zip(texts)
                    .filter(|((_, field), _)| self.parts(field.ty) > 0)
                    .map(|((start, _), text)| (*start, text))
                    .collect();
                whole.with(self.literal(expr.ty, &placed))
            }
            ExprKind::Variant { case, values } => {
                let mut held = Vec::with_capacity(values.len());
                let waiting = f.waiting.len();
                for value in values {
                    let computed = self.value(value, f)?;
                    self.wait(value.ty, &computed, f);
                    held.push(f.hold(computed, self.c_type(value.ty)));
                }
                f.waiting.truncate(waiting);
                let (whole, data) = f.settle_parts(held);
                whole.with(self.variant(expr.ty, *case, &data))
            }
            ExprKind::CaseOf(value) => {
                let (read, owned) = self.operand(value, f)?;
                let read = if owned {
                    self.fixed(read, value.ty, "value", f)
                } else {
                    read
                };
                let case = f.temp(
                    "uint32_t",
                    "case",
                    &self.case_of(value.ty, &read.text),
                    false,
                );
                self.done_with(value.ty, &read.text, owned, f);
                case
            }
            ExprKind::Call {
                function,
                args,
                changed,
            } => self.invoke(*function, args, changed.as_ref(), Use::Own, f)?,
            ExprKind::Foreign {
                function,
                args,
                outs,
            } => self.foreign_call(*function, args, outs, f)?,
            ExprKind::Print(inner, out) => {
                if let ExprKind::Format(pieces) = &inner.kind
                    && self.writes_straight(pieces)
                {
                    self.print_format(pieces, *out, f)?;
                    return Ok(CExpr::none());
                }
                let (read, owned) = self.operand_read(inner, f)?;
                let read = if owned && self.counted(inner.ty) {
                    self.fixed(read, inner.ty, "printed", f)
                } else {
                    read
                };
                self.begin_out(*out, f);
                self.print(inner.ty, &read.text, f);
                self.end_out(*out, f);
                self.done_with(inner.ty, &read.text, owned, f);
                CExpr::none()
            }
            ExprKind::PrintText(text, out) => {
                self.begin_out(*out, f);
                self.write_text(&format!("{text}\n"), f);
                self.end_out(*out, f);
                CExpr::none()
            }
            ExprKind::Expect { condition, message } => {
                self.expect(condition, message, f)?;
                CExpr::none()
            }
            ExprKind::Unwrap {
                value,
                option,
                message,
            } => self.unwrap(value, *option, message, expr.ty, f)?,
            ExprKind::Text(text) => CExpr::fixed(literal_text(text)),
            ExprKind::Format(pieces) => self.format(pieces, f)?,
            ExprKind::Block(block) => self.block(block, f)?,
            ExprKind::If {
                condition,
                then,
                otherwise,
            } => self.branch(condition, then, otherwise, expr.ty, f)?,
            ExprKind::Match { value, arms } => self.switch(value, arms, expr.ty, f)?,
            ExprKind::Compare { .. } | ExprKind::Not(_) | ExprKind::Logic { .. } => {
                let holds = self.truth(expr, f)?;
                if holds.is_place() {
                    holds
                } else {
                    holds.with(wrapped(&holds.text))
                }
            }
            ExprKind::Array(elements) => self.array(elements, expr.ty, f)?,
            ExprKind::Dict(entries) => self.dict(entries, expr.ty, f)?,
            ExprKind::Element { base, index } => self.item(base, index, expr.ty, f)?,
            ExprKind::Value { base, key } => self.item(base, key, expr.ty, f)?,
            ExprKind::Known(known) => {
                let constant = self.constant(known, expr.ty)?;
                self.value(&constant, f)?
            }
        })
    }

    /// The value in a C local of its own when a later line could change
    /// what it reads, or when it is more than a name.
    pub(super) fn fixed(&mut self, value: CExpr, ty: Type, base: &str, f: &mut Frame) -> CExpr {
        if ty == Type::Unit
            || is_literal_text(&value.text)
            || (value.reads.is_empty() && !value.memory && value.is_place())
        {
            return value;
        }
        let c_type = self.c_type(ty);
        f.temp(&c_type, base, &value.text, false)
    }

    /// The address of a value for a call of C that only reads it: the
    /// address of the value itself when it is a place, else of a C local it
    /// is copied into.
    pub(super) fn address(&mut self, ty: Type, value: &CExpr, f: &mut Frame) -> String {
        if value.is_place() {
            return format!("&{}", value.text);
        }
        let c_type = self.c_type(ty);
        format!("&{}", f.temp(&c_type, "read", &value.text, false).text)
    }

    /// A value the code reads more than once, right after this: kept as it
    /// is when it is a name, else put in a C local of its own.
    pub(super) fn named(&mut self, value: CExpr, ty: Type, base: &str, f: &mut Frame) -> CExpr {
        if value.is_place() && !value.memory {
            return value;
        }
        self.fixed(value, ty, base, f)
    }

    /// The C of a local, of a field of it, or of the value of a heap it
    /// holds, read as it is, with no copy. None for any other value. A
    /// value with no name that waits in a local for the end of its line is
    /// put there first and then read there.
    pub(super) fn borrowed(&mut self, expr: &Expr, f: &mut Frame) -> Result<Option<CExpr>, Error> {
        match &expr.kind {
            ExprKind::Borrowed(..) => self.value(expr, f).map(Some),
            ExprKind::Block(block)
                if block.drops.is_empty()
                    && block
                        .steps
                        .iter()
                        .all(|step| matches!(step, Statement::Set { .. }))
                    && matches!(
                        block.tail.as_deref(),
                        Some(Expr {
                            kind: ExprKind::Local(_),
                            ..
                        })
                    ) =>
            {
                for step in &block.steps {
                    self.statement(step, f)?;
                }
                match block.tail.as_deref() {
                    Some(tail) => self.borrowed(tail, f),
                    None => Err(refused()),
                }
            }
            // Bytes in quotes live as long as the program, so a text with
            // no block can hold them wherever a text goes.
            ExprKind::Local(local) if f.quoted.get(*local).copied().unwrap_or(false) => Ok(Some(
                CExpr::fixed(format!("(Text){{{}, 0}}", f.locals[*local])),
            )),
            ExprKind::Local(local) => Ok(Some(CExpr {
                text: f.locals[*local].clone(),
                reads: vec![*local],
                memory: false,
            })),
            ExprKind::Part { base, reals } => {
                let Some(whole) = self.borrowed(base, f)? else {
                    return Ok(None);
                };
                let part = self.part_text(base.ty, &whole.text, reals.clone(), expr.ty);
                Ok(Some(whole.with(part)))
            }
            ExprKind::Heap(HeapOp::Deref { base, weak }) => {
                let Some(held) = self.borrowed(base, f)? else {
                    return Ok(None);
                };
                let way = if *weak { Way::Weak } else { Way::Owner };
                let address = self.block_value(&held.text, way, false, expr.ty, f);
                let mut read = held.with(format!("(*{address})"));
                read.memory = true;
                Ok(Some(read))
            }
            ExprKind::Heap(HeapOp::Get(base)) => {
                let Some(held) = self.borrowed(base, f)? else {
                    return Ok(None);
                };
                let Type::Weak(at) = base.ty else {
                    return Err(refused());
                };
                let inner = self.program.heaps[at];
                Ok(Some(self.weak_get(&held.text, inner, expr.ty, f)))
            }
            ExprKind::Unwrap {
                value,
                option,
                message,
            } => {
                let Some(whole) = self.borrowed(value, f)? else {
                    return Ok(None);
                };
                Ok(Some(self.unwrapped_part(
                    value, &whole, *option, message, expr.ty, f,
                )))
            }
            ExprKind::Call {
                function,
                args,
                changed: None,
            } if self.function_at(*function).import_c.as_deref() == Some("Array_slice")
                && args.first().is_some_and(|base| self.stable_element(base)) =>
            {
                Ok(Some(self.invoke(*function, args, None, Use::Read, f)?))
            }
            ExprKind::Call { function, .. }
                if self.function_at(*function).import_c.as_deref() == Some("Text_part")
                    && self.view_roots(expr, f).is_some() =>
            {
                let (read, _) = self.operand_read(expr, f)?;
                Ok(Some(read))
            }
            ExprKind::Call {
                function,
                args,
                changed: None,
            } if self
                .function_at(*function)
                .import_c
                .as_deref()
                .is_some_and(element_lookup)
                && args.first().is_some_and(|base| self.stable_element(base)) =>
            {
                Ok(Some(self.invoke(*function, args, None, Use::Read, f)?))
            }
            ExprKind::Element { base, index } | ExprKind::Value { base, key: index } => {
                let Some(list) = self.borrowed(base, f)? else {
                    return Ok(None);
                };
                let address = self.in_list_at(base.ty, &list, index, expr.ty, f)?;
                let mut read = list.with(format!("(*{address})"));
                read.memory = true;
                Ok(Some(read))
            }
            _ => Ok(None),
        }
    }

    fn stable_element(&self, value: &Expr) -> bool {
        match &value.kind {
            ExprKind::Local(_) => true,
            ExprKind::Block(block) => {
                block.drops.is_empty()
                    && block
                        .steps
                        .iter()
                        .all(|step| matches!(step, Statement::Set { .. }))
                    && matches!(
                        block.tail.as_deref().map(|tail| &tail.kind),
                        Some(ExprKind::Local(_))
                    )
            }
            ExprKind::Part { base, .. }
            | ExprKind::Element { base, .. }
            | ExprKind::Value { base, .. }
            | ExprKind::Unwrap { value: base, .. } => self.stable_element(base),
            ExprKind::Call {
                function,
                args,
                changed: None,
            } if self
                .function_at(*function)
                .import_c
                .as_deref()
                .is_some_and(|name| name == "Array_slice" || element_lookup(name)) =>
            {
                args.first().is_some_and(|base| self.stable_element(base))
            }
            _ => false,
        }
    }

    /// The value reads the value of a heap on its way.
    pub(super) fn through_heap(expr: &Expr) -> bool {
        match &expr.kind {
            ExprKind::Heap(HeapOp::Deref { .. } | HeapOp::Get(_)) => true,
            ExprKind::Part { base, .. }
            | ExprKind::Element { base, .. }
            | ExprKind::Value { base, .. }
            | ExprKind::Unwrap { value: base, .. } => Self::through_heap(base),
            _ => false,
        }
    }

    /// The value of an expression and whether it is a copy of its own,
    /// which the code drops after use. A local and a field of it are read
    /// as they are. A value read in a heap is a copy, since the code that
    /// runs before its use can change the heap, but one that holds a heap
    /// cannot be copied and is read as it is.
    pub(super) fn operand(&mut self, expr: &Expr, f: &mut Frame) -> Result<(CExpr, bool), Error> {
        if (!Self::through_heap(expr) || self.holds_heap(expr.ty))
            && let Some(read) = self.borrowed(expr, f)?
        {
            return Ok((read, false));
        }
        let value = self.value(expr, f)?;
        let owned = !is_literal_text(&value.text);
        Ok((value, owned))
    }

    /// Drops an operand when it was a copy of its own.
    pub(super) fn done_with(&mut self, ty: Type, value: &str, owned: bool, f: &mut Frame) {
        if owned {
            self.release(ty, value, f);
        }
    }

    /// Notes a value that is computed and waits for the code that uses
    /// it, so a way out of the function in between drops it.
    pub(super) fn wait(&self, ty: Type, value: &CExpr, f: &mut Frame) {
        if self.counted(ty) && !is_literal_text(&value.text) {
            f.waiting.push((ty, value.text.clone()));
        }
    }

    /// A copy of a value that shares nothing with it: each list, text and
    /// function value in it is copied. A heap is never copied.
    pub(super) fn cloned(&mut self, ty: Type, value: CExpr, f: &mut Frame) -> CExpr {
        if !self.counted(ty) {
            return value;
        }
        let c_type = self.c_type(ty);
        match ty {
            Type::Text => {
                let read = view_of(&value.text, f);
                f.temp(&c_type, "copy", &format!("Text_clone({read})"), true)
            }
            Type::Function(_) => {
                let read = self.address(ty, &value, f);
                f.temp(
                    &c_type,
                    "copy",
                    &format!("hilen_closure_clone({read})"),
                    true,
                )
            }
            Type::Array(_) | Type::Dict(_) => {
                let table = self.table(ty);
                let read = self.address(ty, &value, f);
                f.temp(
                    &c_type,
                    "copy",
                    &format!("{}_clone({read}, &{table})", list_class(ty)),
                    true,
                )
            }
            Type::Weak(_) => {
                f.call(format!("Weak_copy({});", value.text));
                value
            }
            Type::Heap(_) => {
                f.call("Heap_clone();");
                value
            }
            Type::Struct(index) => {
                let item = &self.program.structs[index];
                if item.drop.is_some() && item.copy.is_none() {
                    f.call("Heap_clone();");
                    return value;
                }
                // The bits go into a local of their own, which is then
                // copied where it stands.
                let copy = f.temp(&c_type, "copy", &value.text, true);
                if let Some(line) = self.clone_line(ty, &copy.text) {
                    f.call(line);
                }
                copy
            }
            _ => value,
        }
    }

    /// Drops the lists, texts and heaps of a value of the type.
    pub(super) fn release(&mut self, ty: Type, value: &str, f: &mut Frame) {
        if !self.counted(ty) || is_literal_text(value) {
            return;
        }
        let line = self.release_line(ty, value);
        f.call(line);
    }

    /// The line of C that drops a value of the type.
    pub(super) fn release_line(&mut self, ty: Type, value: &str) -> String {
        match ty {
            Type::Text => format!("Text_drop({value});"),
            Type::Function(_) => format!("hilen_closure_drop({value});"),
            Type::Weak(_) => format!("Weak_drop({value});"),
            Type::Array(_) | Type::Dict(_) => {
                let table = self.table(ty);
                format!("{}_drop({value}, &{table});", list_class(ty))
            }
            Type::Heap(at) => {
                let inner = self.program.heaps[at];
                let table = self.table_of(None, inner);
                format!("Heap_drop({value}, &{table});")
            }
            _ => {
                let helper = self.drop_helper(ty);
                // A value with no place goes in an array of 1, which C
                // gives as its address and which takes a whole struct.
                let address = if CExpr::fixed(value).is_place() {
                    address_of(value)
                } else {
                    format!("({}[]){{{value}}}", self.c_type(ty))
                };
                format!("{helper}({address});")
            }
        }
    }

    /// The value of the type `ty` that `known` stands for.
    pub(super) fn constant(&self, known: &Known, ty: Type) -> Result<Expr, Error> {
        let kind = match (known, ty) {
            (Known::Text(text), Type::Text) => ExprKind::Text(text.clone()),
            (Known::Bool(value), Type::Bool) => ExprKind::Number(if *value { 1.0 } else { 0.0 }),
            (Known::Whole(value), Type::Whole(whole)) => {
                let bits = value.cast_unsigned();
                let mask = if whole.bits == 128 {
                    u128::MAX
                } else {
                    (1_u128 << whole.bits) - 1
                };
                ExprKind::Whole(bits & mask)
            }
            (Known::List(items), Type::Array(at)) => {
                let element = self.program.arrays[at];
                let mut values = Vec::with_capacity(items.len());
                for item in items {
                    values.push(self.constant(item, element)?);
                }
                ExprKind::Array(values)
            }
            (Known::Option(held), Type::Struct(owner)) => {
                let Some(inner) = self.program.structs[owner]
                    .cases
                    .first()
                    .and_then(|case| case.data.first().copied())
                else {
                    return Err(refused());
                };
                match held {
                    Some(value) => ExprKind::Variant {
                        case: 0,
                        values: vec![self.constant(value, inner)?],
                    },
                    None => ExprKind::Variant {
                        case: 1,
                        values: Vec::new(),
                    },
                }
            }
            _ => return Err(refused()),
        };
        Ok(Expr { kind, ty })
    }
}

/// How a use reaches the block of a heap, which says what it checks
/// first.
#[derive(Clone, Copy)]
pub(super) enum Way<'m> {
    /// Through the owner, which always has its block.
    Owner,
    /// Through a `Weak`, which can be empty, and whose value can be gone.
    Weak,
    /// Through the `!` of an optional heap with this message, whose `None`
    /// has no block.
    Unwrapped(&'m str),
}

/// A C condition in `( )`, unless it has them already.
pub(super) fn wrapped(text: &str) -> String {
    if text.starts_with('(') && text.ends_with(')') && balanced(&text[1..text.len() - 1]) {
        text.to_string()
    } else {
        format!("({text})")
    }
}

/// Each `(` of the text has its `)` inside the text.
fn balanced(text: &str) -> bool {
    let mut depth = 0_i32;
    for letter in text.chars() {
        match letter {
            '(' => depth += 1,
            ')' => {
                depth -= 1;
                if depth < 0 {
                    return false;
                }
            }
            _ => {}
        }
    }
    depth == 0
}

pub(super) fn refused() -> Error {
    Error::new("C mode met code that the checker should have refused")
}

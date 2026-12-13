//! Heaps and `Weak` values in the checker. A heap has 1 owner, so a value
//! that holds one is never copied: it moves, or it is read where it is. A
//! field, a method or an element of a heap or a `Weak` is the one of the
//! value inside it.

use std::{mem::take, ops::Range};

use super::{
    Tables,
    body::{Kind, Scope},
    call::wrong_count,
    expr::unknown,
};
use crate::{
    ast::{self, CLONE, DROP, HEAP, WEAK},
    error::{Error, Pos},
    typed::{self, Expr, ExprKind, Inside, Statement, Type, heap::HeapOp},
};

impl Tables<'_> {
    /// The type of a heap of `value`.
    pub(super) fn heap_of(&self, value: Type) -> Type {
        Type::Heap(self.heap_place(value))
    }

    /// The type of a `Weak` to a heap of `value`.
    pub(super) fn weak_of(&self, value: Type) -> Type {
        Type::Weak(self.heap_place(value))
    }

    fn heap_place(&self, value: Type) -> usize {
        let mut heaps = self.heaps.borrow_mut();
        match heaps.iter().position(|known| *known == value) {
            Some(at) => at,
            None => {
                heaps.push(value);
                heaps.len() - 1
            }
        }
    }

    /// The type of the value of the heap type at `at`.
    pub(super) fn heap_value(&self, at: usize) -> Type {
        self.heaps.borrow()[at]
    }

    /// A value of the type moves, and only `clone()` copies it: it owns
    /// memory, or it runs code of its own when it goes or is cloned.
    /// Numbers, `Bool` and the values made only of them copy.
    pub(super) fn moves(&self, ty: Type) -> bool {
        self.moves_in(ty, &mut Vec::new())
    }

    /// `moves` of a type inside the structs `seen`. A struct that holds an
    /// array of itself is read once.
    fn moves_in(&self, ty: Type, seen: &mut Vec<usize>) -> bool {
        match ty {
            Type::Text
            | Type::Array(_)
            | Type::Dict(_)
            | Type::Function(_)
            | Type::Heap(_)
            | Type::Weak(_) => true,
            Type::Struct(index) => {
                if seen.contains(&index) {
                    return false;
                }
                seen.push(index);
                let has = |name| self.method(index, name).is_some();
                if has(DROP) || has(CLONE) {
                    return true;
                }
                let item = &self.structs[index];
                let fields = item.fields.iter().map(|field| field.ty);
                let cases = item.cases.iter().flat_map(|case| case.data.iter().copied());
                fields.chain(cases).any(|inner| self.moves_in(inner, seen))
            }
            Type::Args(at) => self
                .args_at(at)
                .into_iter()
                .any(|ty| self.moves_in(ty, seen)),
            Type::Real
            | Type::Float32
            | Type::Whole(_)
            | Type::Bool
            | Type::Handle(_)
            | Type::Unit
            | Type::Unknown
            | Type::Open(_)
            | Type::Meta(_) => false,
        }
    }

    /// A value of the type holds a heap somewhere.
    pub(super) fn holds_heap(&self, ty: Type) -> bool {
        self.holds_heap_in(ty, &mut Vec::new())
    }

    fn holds_heap_in(&self, ty: Type, seen: &mut Vec<usize>) -> bool {
        match ty {
            Type::Heap(_) => true,
            Type::Struct(index) => {
                if seen.contains(&index) {
                    return false;
                }
                seen.push(index);
                let item = &self.structs[index];
                let fields = item.fields.iter().map(|field| field.ty);
                let cases = item.cases.iter().flat_map(|case| case.data.iter().copied());
                fields
                    .chain(cases)
                    .any(|inner| self.holds_heap_in(inner, seen))
            }
            Type::Array(at) => self.holds_heap_in(self.element(at), seen),
            Type::Dict(at) => {
                let (key, value) = self.entry(at);
                self.holds_heap_in(key, seen) || self.holds_heap_in(value, seen)
            }
            Type::Args(at) => self
                .args_at(at)
                .into_iter()
                .any(|ty| self.holds_heap_in(ty, seen)),
            _ => false,
        }
    }

    /// What keeps a value of the type from a `clone()`: a heap inside it,
    /// which has 1 owner, or a struct with `drop` code and no `clone` code.
    /// None for a value `clone()` copies.
    pub(super) fn not_cloned(&self, ty: Type) -> Option<String> {
        self.not_cloned_in(ty, &mut Vec::new())
    }

    fn not_cloned_in(&self, ty: Type, seen: &mut Vec<usize>) -> Option<String> {
        match ty {
            Type::Heap(_) => Some("a heap has 1 owner and is never copied".to_string()),
            Type::Struct(index) => {
                if seen.contains(&index) {
                    return None;
                }
                seen.push(index);
                let has = |name| self.method(index, name).is_some();
                if has(DROP) && !has(CLONE) {
                    let name = &self.structs[index].name;
                    return Some(format!(
                        "`{name}` has `drop` code and no `clone` code, so it is never copied"
                    ));
                }
                let item = &self.structs[index];
                let fields = item.fields.iter().map(|field| field.ty);
                let cases = item.cases.iter().flat_map(|case| case.data.iter().copied());
                let parts: Vec<Type> = fields.chain(cases).collect();
                parts
                    .into_iter()
                    .find_map(|inner| self.not_cloned_in(inner, seen))
            }
            Type::Array(at) => self.not_cloned_in(self.element(at), seen),
            Type::Dict(at) => {
                let (key, value) = self.entry(at);
                self.not_cloned_in(key, seen)
                    .or_else(|| self.not_cloned_in(value, seen))
            }
            Type::Args(at) => self
                .args_at(at)
                .into_iter()
                .find_map(|ty| self.not_cloned_in(ty, seen)),
            _ => None,
        }
    }

    /// A `drop` runs when a value of the type goes: its own, the one of a
    /// value inside it, or the one of a heap or a `Weak` in `std/heap.math`.
    pub(super) fn holds_drop(&self, ty: Type) -> bool {
        self.holds_drop_in(ty, &mut Vec::new())
    }

    fn holds_drop_in(&self, ty: Type, seen: &mut Vec<usize>) -> bool {
        match ty {
            Type::Heap(_) | Type::Weak(_) => true,
            Type::Struct(index) => {
                if seen.contains(&index) {
                    return false;
                }
                seen.push(index);
                if self.method(index, DROP).is_some() {
                    return true;
                }
                let item = &self.structs[index];
                let fields = item.fields.iter().map(|field| field.ty);
                let cases = item.cases.iter().flat_map(|case| case.data.iter().copied());
                fields
                    .chain(cases)
                    .any(|inner| self.holds_drop_in(inner, seen))
            }
            Type::Array(at) => self.holds_drop_in(self.element(at), seen),
            Type::Dict(at) => {
                let (key, value) = self.entry(at);
                self.holds_drop_in(key, seen) || self.holds_drop_in(value, seen)
            }
            _ => false,
        }
    }
}

impl Scope<'_> {
    /// The value inside a heap or the one a `Weak` points to, read where it
    /// is, as often as the value is a heap or a `Weak` again. Any other
    /// value comes back as it is.
    pub(super) fn through(&self, mut value: Expr) -> Expr {
        loop {
            let (at, weak) = match value.ty {
                Type::Heap(at) => (at, false),
                Type::Weak(at) => (at, true),
                _ => return value,
            };
            value = Expr {
                ty: self.tables.heap_value(at),
                kind: ExprKind::Heap(HeapOp::Deref {
                    base: Box::new(value),
                    weak,
                }),
            };
        }
    }
}

impl<'a> Scope<'a> {
    /// `Heap(x)`: a new heap that the value moves into. `hint` is the type
    /// the place of the heap has, when it is known.
    pub(super) fn heap_new(
        &mut self,
        args: &'a [ast::Expr],
        hint: Option<Type>,
        pos: Pos,
    ) -> Result<Expr, Error> {
        let [arg] = args else {
            return Err(wrong_count(HEAP, 1, args.len(), pos));
        };
        let value = match hint.map(|ty| self.now(ty)) {
            Some(Type::Heap(at)) => self.typed(arg, self.tables.heap_value(at))?,
            _ => {
                let mut found = self.value(arg)?;
                found.ty = self.pin(found.ty);
                self.taken(found, arg.pos)?
            }
        };
        if !self.tables.settled(value.ty) {
            return Ok(unknown());
        }
        Ok(Expr {
            ty: self.tables.heap_of(value.ty),
            kind: ExprKind::Heap(HeapOp::New(Box::new(value))),
        })
    }

    /// `x.clone()` and `x.drop()`. `x.clone()` is a copy of a value that
    /// moves, and the `clone` code of a struct runs on it. `x.drop()`
    /// drops the value of a local at once, so nothing drops it again. None
    /// for a method with another name.
    pub(super) fn clone_or_drop(
        &mut self,
        base: &'a ast::Expr,
        name: &str,
        pos: Pos,
    ) -> Result<Option<Expr>, Error> {
        let tables = self.tables;
        match name {
            CLONE => {
                let expected = self.expected.take();
                let value = self.expr(base)?;
                self.expected = expected;
                let ty = self.now(value.ty);
                if ty == Type::Unknown {
                    return Ok(Some(unknown()));
                }
                // A value that copies on its own is its own clone, so code
                // of a template can clone a value of any type.
                if !tables.moves(ty) {
                    return Ok(Some(value));
                }
                if let Some(why) = tables.not_cloned(ty) {
                    return Err(Error::at(
                        pos,
                        format!("{} cannot be cloned, {why}", self.a(ty)),
                    ));
                }
                Ok(Some(Expr {
                    kind: ExprKind::Cloned(Box::new(value)),
                    ty,
                }))
            }
            DROP => {
                let ast::ExprKind::Variable(local_name) = &base.kind else {
                    return self.drop_value(base, pos).map(Some);
                };
                let Some(local) = self.find(local_name) else {
                    return Err(Error::at(base.pos, format!("unknown name `{local_name}`")));
                };
                if let Some(moved) = self.moved_away(local, base.pos) {
                    return Err(moved);
                }
                let ty = self.now(self.locals[local].ty);
                if !tables.holds_drop(ty) {
                    return Err(no_drop(self.a(ty), pos));
                }
                // A parameter the function changes is a copy it owns.
                let owned = match self.locals[local].kind {
                    Kind::Variable | Kind::Taken => true,
                    Kind::Parameter => self.changed_params.contains(&local),
                    _ => false,
                };
                if !owned {
                    return Err(Error::at(
                        base.pos,
                        format!(
                            "`{local_name}` is lent to this code, so it cannot be dropped here"
                        ),
                    ));
                }
                self.moved.push((local, pos));
                let moved = Expr {
                    kind: ExprKind::Heap(HeapOp::Move {
                        local,
                        reals: 0..self.size(ty),
                    }),
                    ty,
                };
                Ok(Some(Expr {
                    kind: ExprKind::Block(typed::Block {
                        drops: Vec::new(),
                        lines: None,
                        steps: vec![Statement::Run(moved)],
                        tail: None,
                    }),
                    ty: Type::Unit,
                }))
            }
            _ => Ok(None),
        }
    }

    /// `x.drop()` behind a value with no name, like `make("a").drop()`:
    /// the value drops at once. A part of a place is refused, the place
    /// would keep a value that dropped.
    fn drop_value(&mut self, base: &'a ast::Expr, pos: Pos) -> Result<Expr, Error> {
        let expected = self.expected.take();
        let value = self.expr(base)?;
        self.expected = expected;
        if is_place(&value) {
            return Err(Error::at(
                pos,
                "`drop()` stands behind the name of a value of this function, like `file.drop()`, or behind a value with no name",
            ));
        }
        let ty = self.now(value.ty);
        if !self.tables.holds_drop(ty) {
            return Err(no_drop(self.a(ty), pos));
        }
        Ok(Expr {
            kind: ExprKind::Block(typed::Block {
                drops: Vec::new(),
                lines: None,
                steps: vec![Statement::Run(value)],
                tail: None,
            }),
            ty: Type::Unit,
        })
    }

    /// `Weak.new(h)`: a `Weak` that points to the heap `h`, which stays
    /// where it is. `told` is the type of the `Weak` that its `< >` writes.
    pub(super) fn weak_new(
        &mut self,
        args: &'a [ast::Expr],
        told: Option<Type>,
        pos: Pos,
    ) -> Result<Expr, Error> {
        let [arg] = args else {
            return Err(wrong_count(WEAK, 1, args.len(), pos));
        };
        let value = self.value(arg)?;
        let ty = self.now(value.ty);
        let made = match ty {
            Type::Heap(at) => Expr {
                kind: ExprKind::Heap(HeapOp::Weak(Box::new(value))),
                ty: Type::Weak(at),
            },
            // A heap read from a field or an element is a `Weak` already.
            Type::Weak(_) => value,
            Type::Unknown => return Ok(unknown()),
            _ => {
                return Err(Error::at(
                    arg.pos,
                    format!("`{WEAK}.new` takes a heap, but this is {}", self.a(ty)),
                ));
            }
        };
        if let Some(wanted) = told
            && self.tables.settled(wanted)
            && !self.meet(made.ty, wanted)
        {
            return Err(Error::at(
                pos,
                format!(
                    "{} is needed here, but this is {}",
                    self.a(wanted),
                    self.a(made.ty)
                ),
            ));
        }
        Ok(made)
    }

    /// `Weak.empty`: a `Weak` that points to no heap, of the type its place
    /// has.
    pub(super) fn empty_weak(&self, hint: Option<Type>, pos: Pos) -> Result<Expr, Error> {
        let wanted = hint.map(|ty| self.now(ty));
        let wanted = match wanted.and_then(|ty| self.some_of(ty)) {
            Some((_, held)) => Some(held),
            None => wanted,
        };
        match wanted {
            Some(ty @ Type::Weak(_)) => Ok(Expr {
                kind: ExprKind::Number(0.0),
                ty,
            }),
            Some(ty) if !self.tables.settled(ty) => Ok(unknown()),
            _ if self.trying() => Ok(unknown()),
            _ => Err(Error::at(
                pos,
                format!(
                    "`{WEAK}.empty` takes its type from its place, like a field of the type `{WEAK}<Node>`"
                ),
            )),
        }
    }

    /// A value that goes to a place of its own, like a new name, a field or
    /// a parameter that takes it. A local whose value moves moves out, and
    /// so does a part of a local, like an element: the rest of the local
    /// drops. A heap that is read where it is gives a `Weak` to it.
    pub(super) fn taken(&mut self, found: Expr, pos: Pos) -> Result<Expr, Error> {
        let ty = self.now(found.ty);
        if !self.tables.moves(ty) {
            return Ok(found);
        }
        match found.kind {
            ExprKind::Local(local) => {
                self.movable(local, ty, pos)?;
                self.moved.push((local, pos));
                Ok(Expr {
                    kind: ExprKind::Heap(HeapOp::Move {
                        local,
                        reals: 0..self.size(ty),
                    }),
                    ty,
                })
            }
            // The `!` of a local takes what the local holds.
            ExprKind::Unwrap {
                value,
                option,
                message,
            } if matches!(value.kind, ExprKind::Local(_)) => {
                let value = Box::new(self.taken(*value, pos)?);
                Ok(Expr {
                    kind: ExprKind::Unwrap {
                        value,
                        option,
                        message,
                    },
                    ty,
                })
            }
            // A value made in place, like the `Some` a value is wrapped
            // in, takes what each of its parts holds.
            ExprKind::Literal(parts) => {
                let mut taken = Vec::with_capacity(parts.len());
                for (at, part) in parts {
                    taken.push((at, self.taken(part, pos)?));
                }
                Ok(Expr {
                    kind: ExprKind::Literal(taken),
                    ty,
                })
            }
            ExprKind::Variant { case, values } => {
                let mut taken = Vec::with_capacity(values.len());
                for value in values {
                    taken.push(self.taken(value, pos)?);
                }
                Ok(Expr {
                    kind: ExprKind::Variant {
                        case,
                        values: taken,
                    },
                    ty,
                })
            }
            // The `!` of a value of its own, like what a call gives, takes it.
            ExprKind::Unwrap { ref value, .. } if !is_place(value) => Ok(found),
            ExprKind::Part { .. }
            | ExprKind::Element { .. }
            | ExprKind::Value { .. }
            | ExprKind::Unwrap { .. }
            | ExprKind::Heap(HeapOp::Deref { .. } | HeapOp::Get(_)) => match ty {
                Type::Heap(at) => {
                    let weak = Expr {
                        kind: ExprKind::Heap(HeapOp::Weak(Box::new(found))),
                        ty: Type::Weak(at),
                    };
                    self.note_wrap(pos, ty, &weak);
                    Ok(weak)
                }
                _ => self.moved_out(found, ty, pos),
            },
            _ => Ok(found),
        }
    }

    /// A part of a local that moves out of it, like `xs[0]`. The local has
    /// no value after it, and the rest of its value drops at once. A part of
    /// a value of its own, like what a call gives, moves out the same way.
    fn moved_out(&mut self, part: Expr, ty: Type, pos: Pos) -> Result<Expr, Error> {
        let mut base = &part;
        let local = loop {
            // The `drop` code of a struct reads all of its value.
            if !std::ptr::eq(base, &part)
                && let Type::Struct(owner) = self.now(base.ty)
                && self.tables.method(owner, DROP).is_some()
            {
                return Err(Error::at(
                    pos,
                    format!(
                        "{} cannot move out of {}, whose `drop` code reads all of it{}",
                        self.a(ty),
                        self.a(base.ty),
                        self.clone_hint(ty)
                    ),
                ));
            }
            match &base.kind {
                ExprKind::Local(local) => break *local,
                ExprKind::Part { base: inner, .. }
                | ExprKind::Element { base: inner, .. }
                | ExprKind::Value { base: inner, .. }
                | ExprKind::Unwrap { value: inner, .. } => base = inner,
                ExprKind::Heap(HeapOp::Deref { .. } | HeapOp::Get(_)) => {
                    return Err(Error::at(
                        pos,
                        format!(
                            "{} cannot move out of a heap, which keeps its value{}",
                            self.a(ty),
                            self.clone_hint(ty)
                        ),
                    ));
                }
                _ => return Ok(part),
            }
        };
        self.movable(local, ty, pos)?;
        // A field moves out alone, the rest of the local stays.
        if let Some(place) = self.place(&part)
            && place.hops.is_empty()
            && place.local == local
            && matches!(part.kind, ExprKind::Part { .. })
        {
            self.parted.push((local, place.reals.clone(), pos));
            return Ok(Expr {
                kind: ExprKind::Heap(HeapOp::Move {
                    local,
                    reals: place.reals,
                }),
                ty,
            });
        }
        self.moved.push((local, pos));
        let place = self.place(&part);
        Ok(Expr {
            kind: ExprKind::MovedOut {
                local,
                part: Box::new(part),
                place,
            },
            ty,
        })
    }

    /// Why a value of the type `ty`, which `clone()` refuses, is never
    /// copied.
    fn never_copied(&self, ty: Type) -> &'static str {
        if self.tables.holds_heap(ty) {
            "holds a heap, which is never copied"
        } else {
            "has `drop` code and no `clone` code, so it is never copied"
        }
    }

    /// The end of a message about a value of the type `ty` that cannot
    /// move: how to get a copy of it, when `clone()` makes one.
    fn clone_hint(&self, ty: Type) -> &'static str {
        if self.tables.not_cloned(ty).is_some() {
            ""
        } else {
            ". A `.clone()` behind it gives a copy"
        }
    }

    /// Notes that the function takes the parameter whose local is `local`.
    pub(super) fn took_param(&mut self, local: usize) {
        if let Some(&(_, at)) = self.param_locals.iter().find(|(known, _)| *known == local)
            && !self.took.contains(&at)
        {
            self.took.push(at);
        }
    }

    /// Refuses a move of what the local `local` holds, a value of the type
    /// `ty`, when the local is lent to this code. A parameter the function
    /// moves is one it takes.
    pub(super) fn movable(&mut self, local: usize, ty: Type, pos: Pos) -> Result<(), Error> {
        let local_of = &self.locals[local];
        let name = local_of.name;
        // A part of a parameter that moves makes the function take it.
        if let Kind::Lent(Some(base)) = local_of.kind
            && matches!(self.locals[base].kind, Kind::Parameter | Kind::SelfValue)
            && self.floor.is_none()
            && !self.tables.holds_heap(self.now(self.locals[base].ty))
        {
            if matches!(self.locals[base].kind, Kind::SelfValue) && self.changes.is_some() {
                return Err(Error::at(
                    pos,
                    format!(
                        "this method changes its struct, so `{name}` cannot move out of `self`. A `.clone()` behind it gives a copy"
                    ),
                ));
            }
            self.took_param(base);
            return Ok(());
        }
        if let Some(floor) = self.floor
            && local < floor
        {
            return Err(Error::at(
                pos,
                format!(
                    "`{name}` belongs to the code around this function, so {} it holds cannot move out of it{}",
                    self.a(ty),
                    self.clone_hint(ty)
                ),
            ));
        }
        match local_of.kind {
            Kind::Variable | Kind::Taken => Ok(()),
            Kind::SelfValue if self.changes.is_some() => Err(Error::at(
                pos,
                format!(
                    "this method changes its struct, so {} of `self` cannot move out of it{}",
                    self.a(ty),
                    self.clone_hint(ty)
                ),
            )),
            Kind::Parameter | Kind::SelfValue
                if self.floor.is_none() && !self.tables.holds_heap(ty) =>
            {
                self.took_param(local);
                Ok(())
            }
            _ => Err(Error::at(
                pos,
                format!(
                    "`{name}` is lent to this code, so {} it holds cannot move{}",
                    self.a(ty),
                    self.clone_hint(ty)
                ),
            )),
        }
    }

    /// The value `found` as one of the type `wanted` where a heap fits it:
    /// a heap as a `Weak` to it, and a heap or a `Weak` as its value. None
    /// when it does not fit so.
    pub(super) fn heap_fit(&self, found: &Expr, wanted: Type) -> Option<Expr> {
        let tables = self.tables;
        let (from, to) = (self.now(found.ty), self.now(wanted));
        match (from, to) {
            (Type::Heap(at), Type::Weak(other)) if at == other => Some(Expr {
                kind: ExprKind::Heap(HeapOp::Weak(Box::new(found.clone()))),
                ty: to,
            }),
            (Type::Heap(at) | Type::Weak(at), _)
                if tables.settled(to) && tables.heap_value(at) == to =>
            {
                Some(self.through(found.clone()))
            }
            _ => None,
        }
    }

    /// The error for a use of a local that moved, or None when it holds a
    /// value.
    pub(super) fn moved_away(&self, local: usize, pos: Pos) -> Option<Error> {
        let (_, at) = self.moved.iter().find(|(moved, _)| *moved == local)?;
        Some(Error::at(
            pos,
            format!(
                "`{}` moved away on line {}, so it has no value here",
                self.locals[local].name, at.line
            ),
        ))
    }

    /// A local gets a new value, so it holds one again after a move.
    pub(super) fn refilled(&mut self, target: &ast::Expr) {
        if let ast::ExprKind::Variable(name) = &target.kind
            && let Some(local) = self.find(name)
        {
            self.moved.retain(|(moved, _)| *moved != local);
            self.parted.retain(|(moved, _, _)| *moved != local);
        }
    }

    /// The error for a read of the part `reals` of the local `local`, or of
    /// the whole of it when `reals` is None, after a part of it moved out.
    pub(super) fn part_moved(
        &self,
        local: usize,
        reals: Option<&Range<usize>>,
        pos: Pos,
    ) -> Option<Error> {
        let (_, _, at) = self.parted.iter().find(|(moved, part, _)| {
            *moved == local
                && reals.is_none_or(|reals| part.start < reals.end && reals.start < part.end)
        })?;
        let name = self.locals[local].name;
        Some(Error::at(
            pos,
            format!(
                "a part of `{name}` moved away on line {}, so it has no value here",
                at.line
            ),
        ))
    }

    /// The moves after branches that each started with the moves `before`.
    /// `ends` are the moves at the end of each branch the code goes on
    /// after, so a local that moved in any of them has no value.
    pub(super) fn joined(&mut self, before: &[(usize, Pos)], ends: Vec<Vec<(usize, Pos)>>) {
        if ends.is_empty() {
            self.moved = before.to_vec();
            return;
        }
        let mut joined: Vec<(usize, Pos)> = Vec::new();
        for end in ends {
            for (local, pos) in end {
                if !joined.iter().any(|(known, _)| *known == local) {
                    joined.push((local, pos));
                }
            }
        }
        self.moved = joined;
    }

    /// The locals from before the branches, below `declared`, that moved
    /// in a branch of `ends` but not in the one whose moves are `end`.
    /// That branch drops them at its end, so they drop on each way.
    pub(super) fn moved_elsewhere(
        &self,
        before: &[(usize, Pos)],
        declared: usize,
        ends: &[Vec<(usize, Pos)>],
        end: &[(usize, Pos)],
    ) -> Vec<usize> {
        let has =
            |moves: &[(usize, Pos)], local: usize| moves.iter().any(|(moved, _)| *moved == local);
        let mut found = Vec::new();
        for (local, _) in ends.iter().flatten() {
            if *local < declared
                && !has(before, *local)
                && !has(end, *local)
                && !found.contains(local)
            {
                found.push(*local);
            }
        }
        found
    }

    /// The moves of a branch, which ends now, and the moves `before` it
    /// again for the next branch.
    pub(super) fn branch_ends(&mut self, before: &[(usize, Pos)]) -> Vec<(usize, Pos)> {
        let ended = take(&mut self.moved);
        self.moved = before.to_vec();
        ended
    }

    /// Refuses a move in the body of a loop of a local from before the
    /// loop, which the next round would find with no value. `outer` is the
    /// count of the locals before the loop and `before` its moves.
    pub(super) fn loop_moves(
        &mut self,
        outer: usize,
        before: Vec<(usize, Pos)>,
        leaves: bool,
    ) -> Result<(), Error> {
        let found = self
            .moved
            .iter()
            .find(|(local, _)| *local < outer && !before.iter().any(|(known, _)| known == local));
        if let (Some((local, pos)), false) = (found, leaves) {
            return Err(Error::at(
                *pos,
                format!(
                    "`{}` moves in a loop, so the next round has no value for it. Give it a new value in the loop after the move",
                    self.locals[*local].name
                ),
            ));
        }
        self.moved = before;
        Ok(())
    }

    /// The value for a parameter of the type `wanted`. A parameter of a
    /// heap takes the value, and so does one the function `takes`. Any
    /// other one is lent it.
    pub(super) fn lent(
        &mut self,
        arg: &'a ast::Expr,
        wanted: Type,
        takes: bool,
    ) -> Result<Expr, Error> {
        let lending = !takes && !matches!(self.now(wanted), Type::Heap(_));
        let outer = std::mem::replace(&mut self.lending, lending);
        let found = self.typed(arg, wanted);
        self.lending = outer;
        let found = found?;
        Ok(if lending {
            self.kept(found, arg.pos)
        } else {
            found
        })
    }

    /// A function written in place reads the local `at` of the code around
    /// it where it is: a value that moves, while the function goes to a
    /// lent parameter.
    pub(super) fn reads_in_place(&self, at: usize) -> bool {
        let ty = self.now(self.locals[at].ty);
        self.lending
            && self.tables.moves(ty)
            && !matches!(ty, Type::Heap(_))
            && self.tables.not_cloned(ty).is_none()
    }

    /// Runs `read` with each value it reads lent to it, so a value that
    /// moves stays where it is.
    pub(super) fn reading<T>(&mut self, read: impl FnOnce(&mut Self) -> T) -> T {
        let outer = std::mem::replace(&mut self.lending, true);
        let found = read(self);
        self.lending = outer;
        found
    }

    /// Inside a function written in place, each local of the code around it
    /// that holds a heap is a `Weak` to that heap. Gives the locals it
    /// changed, with the types they have outside.
    pub(super) fn weaken_around(&mut self, floor: usize) -> Vec<(usize, Type)> {
        let mut changed = Vec::new();
        for at in 0..floor {
            let ty = self.locals[at].ty;
            if let Type::Heap(heap) = self.now(ty) {
                changed.push((at, ty));
                self.locals[at].ty = Type::Weak(heap);
            }
        }
        changed
    }

    /// Gives the locals of `weaken_around` their types outside again.
    pub(super) fn unweaken(&mut self, changed: &[(usize, Type)]) {
        for (at, ty) in changed {
            self.locals[*at].ty = *ty;
        }
    }

    /// What a function written in place keeps of the local `at` of the code
    /// around it: a `Weak` to a heap, and a copy of a value that copies. A
    /// value that moves is read where it is when the function goes to a
    /// lent parameter, which cannot keep it, and moves into the function
    /// otherwise. A value that holds a heap and is no heap cannot move in.
    pub(super) fn captured(&mut self, at: usize, pos: Pos) -> Result<Expr, Error> {
        let value = self.local(at);
        match self.now(value.ty) {
            Type::Heap(heap) => Ok(Expr {
                kind: ExprKind::Heap(HeapOp::Weak(Box::new(value))),
                ty: Type::Weak(heap),
            }),
            ty if self.tables.holds_heap(ty) => Err(Error::at(
                pos,
                format!(
                    "a function written in place cannot keep `{}`, which holds a heap",
                    self.locals[at].name
                ),
            )),
            ty if self.tables.moves(ty) && !self.reads_in_place(at) => self.taken(value, pos),
            _ => Ok(value),
        }
    }

    /// A name an arm gives to a value of the type `ty` in a lent value the
    /// arm matches, which `part` reads where it is. A heap stays where it
    /// is and the name is a `Weak` to it. Another value that holds a heap
    /// cannot have a name there.
    pub(super) fn bound(&self, name: &str, part: Expr, pos: Pos) -> Result<Expr, Error> {
        match self.now(part.ty) {
            Type::Heap(at) => Ok(Expr {
                kind: ExprKind::Heap(HeapOp::Weak(Box::new(part))),
                ty: Type::Weak(at),
            }),
            ty if self.tables.not_cloned(ty).is_some() => Err(Error::at(
                pos,
                format!(
                    "`{name}` would get a copy, and {} {}. Write `_` for it",
                    self.a(ty),
                    self.never_copied(ty)
                ),
            )),
            _ => Ok(part),
        }
    }

    /// The locals among `range` that read a value that moves where it
    /// stays: the element of a loop and a part a match arm reads in place.
    pub(super) fn lent_locals(&self, range: std::ops::Range<usize>) -> Vec<usize> {
        range
            .filter(|at| {
                let local = &self.locals[*at];
                matches!(local.kind, Kind::Element | Kind::Lent(_))
                    && self.tables.moves(self.now(local.ty))
            })
            .collect()
    }

    /// The parameters among the first `params` locals that the function
    /// takes, with the `self` of a method when `receiver` says it takes it.
    pub(super) fn taking(&self, params: usize, receiver: bool) -> Vec<usize> {
        (0..params)
            .filter(|at| match self.locals[*at].kind {
                Kind::Taken => true,
                Kind::SelfValue => receiver,
                _ => false,
            })
            .collect()
    }

    /// `w.get` of the `Weak` `base` to a heap of the type at `at`.
    pub(super) fn weak_get(&mut self, base: Expr, at: usize, pos: Pos) -> Result<Expr, Error> {
        let value = self.tables.heap_value(at);
        let Some(ty) = self.option_of(value, pos)? else {
            return Ok(unknown());
        };
        Ok(Expr {
            kind: ExprKind::Heap(HeapOp::Get(Box::new(base))),
            ty,
        })
    }

    /// Notes the array a `for` loop walks, when a local holds it, so the
    /// loop cannot change it: the loop reads it where it is. An array in a
    /// heap is kept by the heap at run time instead.
    pub(super) fn walk(&mut self, list: &Expr, source: &ast::Expr) -> bool {
        let Type::Array(_) = self.now(list.ty) else {
            return false;
        };
        let Some(place) = self.place(list) else {
            return false;
        };
        if place
            .hops
            .iter()
            .any(|hop| matches!(hop.into, Inside::Heap { .. }))
        {
            return false;
        }
        let name = written(source).unwrap_or_else(|| self.locals[place.local].name.to_string());
        self.walked.push((place, name));
        true
    }

    /// The type of the name of a loop over an array of `element`, which
    /// reads each element where it is. A heap stays in the array, and the
    /// name is a `Weak` to it. Another value that holds a heap cannot have
    /// a name there.
    pub(super) fn loop_element(&self, element: Type, pos: Pos) -> Result<Type, Error> {
        match self.now(element) {
            Type::Heap(at) => Ok(Type::Weak(at)),
            ty if self.tables.not_cloned(ty).is_some() => Err(Error::at(
                pos,
                format!(
                    "`for .. in` gives a copy of each element, and {} {}",
                    self.a(ty),
                    self.never_copied(ty)
                ),
            )),
            ty => Ok(ty),
        }
    }
}

/// A local, a field or an element as the code writes it, like
/// `tree.kids[0]`. None for any other value.
fn written(expr: &ast::Expr) -> Option<String> {
    match &expr.kind {
        ast::ExprKind::Variable(name) => Some(name.clone()),
        ast::ExprKind::SelfValue => Some("self".to_string()),
        ast::ExprKind::Field { base, name } => Some(format!("{}.{name}", written(base)?)),
        ast::ExprKind::Index { base, index } => {
            let at = match &index.kind {
                ast::ExprKind::Whole(number) => number.to_string(),
                _ => written(index)?,
            };
            Some(format!("{}[{at}]", written(base)?))
        }
        _ => None,
    }
}

/// A parameter of the written type takes the heap it is given.
pub(super) fn takes_heap(ty: &ast::TypeName) -> bool {
    ty.library.is_none() && ty.list.is_none() && ty.name == HEAP
}

/// The value is read where it is, in a local or in a value it holds, and
/// is no value of its own.
pub(super) fn is_place(expr: &Expr) -> bool {
    match &expr.kind {
        ExprKind::Local(_) => true,
        ExprKind::Part { base, .. }
        | ExprKind::Element { base, .. }
        | ExprKind::Value { base, .. }
        | ExprKind::Unwrap { value: base, .. }
        | ExprKind::Heap(HeapOp::Deref { base, .. } | HeapOp::Get(base)) => is_place(base),
        _ => false,
    }
}

/// The error for `x.drop()` of a value that no `drop` runs on.
fn no_drop(what: String, pos: Pos) -> Error {
    Error::at(
        pos,
        format!("{what} has no `drop` of its own, so no code runs when it goes"),
    )
}

//! Heaps and `Weak` values in the checker. A heap has 1 owner, so a value
//! that holds one is never copied: it moves, or it is read where it is. A
//! field, a method or an element of a heap or a `Weak` is the one of the
//! value inside it.

mod moves;
mod weak;

use std::{mem::take, ops::Range};

use super::{
    Tables,
    body::{Kind, Scope},
    expr::unknown,
};
use crate::{
    ast::{self, CLONE, DROP, HEAP},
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
    /// value inside it, or the one of a heap or a `Weak` in `std/heap.hl`.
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
                self.read_branch(base);
                let value = self.expr(base)?;
                self.expected = expected;
                let ty = self.now(value.ty);
                if ty == Type::Unknown {
                    return Ok(Some(unknown()));
                }
                if self.scoped(ty) {
                    return Err(Error::at(pos, "a scoped task cannot be cloned"));
                }
                if tables.moves(ty)
                    && let Some(why) = tables.not_cloned(ty)
                {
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
                if let Kind::Element(origin) = self.locals[local].kind {
                    self.loans.retry = Some(origin);
                }
                self.loans.require_owner(local);
                if let Some(why) = self.borrow_conflict(local) {
                    return Err(Error::at(pos, why));
                }
                let owned = match self.locals[local].kind {
                    Kind::Variable | Kind::Taken => true,
                    Kind::Parameter if self.floor.is_none() => {
                        self.took_param(local);
                        true
                    }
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
        self.loans.require_owner(local);
        if let Some(why) = self.borrow_conflict(local) {
            return Err(Error::at(pos, why));
        }
        let local_of = &self.locals[local];
        let name = local_of.name;
        if let Kind::Element(origin) = local_of.kind {
            self.loans.retry = Some(origin);
        }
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
                if self.floor.is_none()
                    && (!self.tables.holds_heap(ty) || matches!(ty, Type::Array(_))) =>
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
        if lending {
            self.read_branch(arg);
        }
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

    /// The locals among `range` that read a value that moves where it
    /// stays: the element of a loop and a part a match arm reads in place.
    pub(super) fn lent_locals(&self, range: std::ops::Range<usize>) -> Vec<usize> {
        range
            .filter(|at| {
                let local = &self.locals[*at];
                matches!(local.kind, Kind::Element(_) | Kind::Lent(_))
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
                Kind::SelfValue | Kind::NumberSelf => receiver,
                _ => false,
            })
            .collect()
    }

    /// Notes the array a `for` loop walks, when a local holds it, so the
    /// loop cannot change it: the loop reads it where it is. An array in a
    /// heap is kept by the heap at run time instead.
    pub(super) fn walk(&mut self, list: &Expr, source: &ast::Expr) {
        if let ExprKind::Borrowed(_, origin) = list.kind {
            for &(branch, local) in &self.loans.branch_roots {
                if branch == origin
                    && let Some(place) = self.place(&self.local(local))
                {
                    self.walked
                        .push((place, self.locals[local].name.to_string()));
                }
            }
            return;
        }
        let Type::Array(_) = self.now(list.ty) else {
            return;
        };
        let Some(place) = self.slice_source(list).or_else(|| self.place(list)) else {
            return;
        };
        if place
            .hops
            .iter()
            .any(|hop| matches!(hop.into, Inside::Heap { .. }))
        {
            return;
        }
        let name = written(source).unwrap_or_else(|| self.locals[place.local].name.to_string());
        self.walked.push((place, name));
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

/// A local or a field of one, which C reads a second time with no code,
/// so the value needs no copy to be read twice.
pub(super) fn is_named(expr: &Expr) -> bool {
    match &expr.kind {
        ExprKind::Local(_) => true,
        ExprKind::Part { base, .. } => is_named(base),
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

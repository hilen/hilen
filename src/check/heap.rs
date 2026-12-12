//! Heaps and `Weak` values in the checker. A heap has 1 owner, so a value
//! that holds one is never copied: it moves, or it is read where it is. A
//! field, a method or an element of a heap or a `Weak` is the one of the
//! value inside it.

use std::mem::take;

use super::{
    Tables,
    body::{Kind, Scope},
    call::wrong_count,
    expr::unknown,
};
use crate::{
    ast::{self, COPY, DROP, HEAP, WEAK},
    error::{Error, Pos},
    typed::{Expr, ExprKind, Inside, Type, heap::HeapOp},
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

    /// A value of the type holds a heap somewhere, so it moves and is never
    /// copied.
    pub(super) fn owning(&self, ty: Type) -> bool {
        self.owning_in(ty, &mut Vec::new())
    }

    /// `owning` of a type inside the structs `seen`. A struct that holds an
    /// array of itself is read once.
    fn owning_in(&self, ty: Type, seen: &mut Vec<usize>) -> bool {
        match ty {
            Type::Heap(_) => true,
            Type::Struct(index) => {
                if seen.contains(&index) {
                    return false;
                }
                seen.push(index);
                // A struct with drop code and no copy code moves.
                let has = |name| self.method(index, name).is_some();
                if has(DROP) && !has(COPY) {
                    return true;
                }
                let item = &self.structs[index];
                let fields = item.fields.iter().map(|field| field.ty);
                let cases = item.cases.iter().flat_map(|case| case.data.iter().copied());
                fields.chain(cases).any(|inner| self.owning_in(inner, seen))
            }
            Type::Array(at) => self.owning_in(self.element(at), seen),
            Type::Dict(at) => {
                let (key, value) = self.entry(at);
                self.owning_in(key, seen) || self.owning_in(value, seen)
            }
            Type::Args(at) => self
                .args_at(at)
                .into_iter()
                .any(|ty| self.owning_in(ty, seen)),
            Type::Real
            | Type::Float32
            | Type::Whole(_)
            | Type::Bool
            | Type::Text
            | Type::Function(_)
            | Type::Weak(_)
            | Type::Handle(_)
            | Type::Unit
            | Type::Unknown
            | Type::Open(_)
            | Type::Meta(_) => false,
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
    /// a parameter that takes it. A local whose value holds a heap moves
    /// out, and a heap that is read where it is gives a `Weak` to it. Any
    /// other value that holds a heap cannot leave its place.
    pub(super) fn taken(&mut self, found: Expr, pos: Pos) -> Result<Expr, Error> {
        let ty = self.now(found.ty);
        if !self.tables.owning(ty) {
            return Ok(found);
        }
        match found.kind {
            ExprKind::Local(local) => {
                let local_of = &self.locals[local];
                let movable = matches!(local_of.kind, Kind::Variable | Kind::Taken);
                if !movable {
                    return Err(Error::at(
                        pos,
                        format!(
                            "`{}` is lent to this code, so {} it holds cannot move",
                            local_of.name,
                            self.a(ty)
                        ),
                    ));
                }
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
            // The `!` of a value of its own, like what a call gives, takes it.
            ExprKind::Unwrap { ref value, .. } if !is_place(value) => Ok(found),
            ExprKind::Part { .. }
            | ExprKind::Element { .. }
            | ExprKind::Value { .. }
            | ExprKind::Unwrap { .. }
            | ExprKind::Heap(HeapOp::Deref { .. } | HeapOp::Get(_)) => match ty {
                Type::Heap(at) => Ok(Expr {
                    kind: ExprKind::Heap(HeapOp::Weak(Box::new(found))),
                    ty: Type::Weak(at),
                }),
                _ => Err(Error::at(
                    pos,
                    format!(
                        "{} holds a heap, so it cannot move out of where it is",
                        self.a(ty)
                    ),
                )),
            },
            _ => Ok(found),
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
        }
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
    /// heap takes the value, any other one is lent it.
    pub(super) fn lent(&mut self, arg: &'a ast::Expr, wanted: Type) -> Result<Expr, Error> {
        let lending = !matches!(self.now(wanted), Type::Heap(_));
        let outer = std::mem::replace(&mut self.lending, lending);
        let found = self.typed(arg, wanted);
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
    /// around it: a `Weak` to a heap, and a copy of any other value. A value
    /// that holds a heap and is no heap cannot be copied.
    pub(super) fn captured(&self, at: usize, pos: Pos) -> Result<Expr, Error> {
        let value = self.local(at);
        match self.now(value.ty) {
            Type::Heap(heap) => Ok(Expr {
                kind: ExprKind::Heap(HeapOp::Weak(Box::new(value))),
                ty: Type::Weak(heap),
            }),
            ty if self.tables.owning(ty) => Err(Error::at(
                pos,
                format!(
                    "a function written in place keeps a copy of each name it uses, and `{}` holds a heap, which is never copied",
                    self.locals[at].name
                ),
            )),
            _ => Ok(value),
        }
    }

    /// A name an arm gives to a value of the type `ty` in the value the
    /// arm matches, which `part` reads. A heap stays where it is and the
    /// name is a `Weak` to it. Another value that holds a heap is never
    /// copied, so no name can have it.
    pub(super) fn bound(&self, name: &str, part: Expr, pos: Pos) -> Result<Expr, Error> {
        match self.now(part.ty) {
            Type::Heap(at) => Ok(Expr {
                kind: ExprKind::Heap(HeapOp::Weak(Box::new(part))),
                ty: Type::Weak(at),
            }),
            ty if self.tables.owning(ty) => Err(Error::at(
                pos,
                format!(
                    "`{name}` would get a copy, and {} holds a heap, which is never copied. Write `_` for it",
                    self.a(ty)
                ),
            )),
            _ => Ok(part),
        }
    }

    /// The parameters among the first `params` locals that take a heap.
    pub(super) fn taking(&self, params: usize) -> Vec<usize> {
        (0..params)
            .filter(|at| matches!(self.locals[*at].kind, Kind::Taken))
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

    /// Notes the array of heaps a `for` loop walks, when a local holds it,
    /// so the loop cannot change it: a change would copy the array. An
    /// array in a heap is kept by the heap at run time instead.
    pub(super) fn walk(&mut self, list: &Expr, source: &ast::Expr) -> bool {
        let Type::Array(at) = self.now(list.ty) else {
            return false;
        };
        if !matches!(self.now(self.tables.element(at)), Type::Heap(_)) {
            return false;
        }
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

    /// The type of the name of a loop over an array of `element`. A heap
    /// stays in the array, and the name is a `Weak` to it. Another value
    /// that holds a heap cannot be copied for a loop.
    pub(super) fn loop_element(&self, element: Type, pos: Pos) -> Result<Type, Error> {
        match self.now(element) {
            Type::Heap(at) => Ok(Type::Weak(at)),
            ty if self.tables.owning(ty) => Err(Error::at(
                pos,
                format!(
                    "`for .. in` gives a copy of each element, and {} holds a heap, which is never copied",
                    self.a(ty)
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

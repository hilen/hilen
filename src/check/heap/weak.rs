//! The `Weak` values of heaps. A heap read where it is gives a `Weak` to
//! it, a call of `Weak.new`, and `w.get` reads the value a `Weak` points to.

use super::super::{
    body::Scope,
    expr::unknown,
    template::{Callee, Owner},
};
use crate::{
    ast::{NEW, WEAK},
    error::{Error, Pos},
    typed::{Expr, ExprKind, Type, heap::HeapOp},
};

impl Scope<'_> {
    /// A `Weak` to the heap `heap`, which is read where it is: a call of
    /// `Weak.new` of `std/heap.math`.
    pub(in crate::check) fn weak_to(&mut self, heap: Expr, pos: Pos) -> Result<Expr, Error> {
        let Some(Callee::Template(template)) =
            self.tables.statics.get(&(Owner::Weak, NEW)).copied()
        else {
            return Err(Error::at(
                pos,
                format!("the standard library has no `{WEAK}.{NEW}`"),
            ));
        };
        let Type::Heap(at) = self.now(heap.ty) else {
            return Ok(unknown());
        };
        // The type is told, so the call notes none at the place of the
        // value, where a call inside the value can note its own.
        let told = Some(vec![Some(self.tables.heap_value(at))]);
        let values = vec![heap];
        match self.copy_of(template, None, &values, &[pos], (None, told), pos)? {
            Some(function) => self.invoke_values(function, None, values, &[pos], pos),
            None => Ok(unknown()),
        }
    }

    /// The value `found` as one of the type `wanted` where a heap fits it:
    /// a heap as a `Weak` to it, and a heap or a `Weak` as its value. None
    /// when it does not fit so.
    pub(in crate::check) fn heap_fit(
        &mut self,
        found: &Expr,
        wanted: Type,
        pos: Pos,
    ) -> Result<Option<Expr>, Error> {
        let tables = self.tables;
        let (from, to) = (self.now(found.ty), self.now(wanted));
        Ok(match (from, to) {
            (Type::Heap(at), Type::Weak(other)) if at == other => {
                Some(self.weak_to(found.clone(), pos)?)
            }
            (Type::Heap(at) | Type::Weak(at), _)
                if tables.settled(to) && tables.heap_value(at) == to =>
            {
                Some(self.through(found.clone()))
            }
            _ => None,
        })
    }

    /// Inside a function written in place, each local of the code around it
    /// that holds a heap is a `Weak` to that heap. Gives the locals it
    /// changed, with the types they have outside.
    pub(in crate::check) fn weaken_around(&mut self, floor: usize) -> Vec<(usize, Type)> {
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
    pub(in crate::check) fn unweaken(&mut self, changed: &[(usize, Type)]) {
        for (at, ty) in changed {
            self.locals[*at].ty = *ty;
        }
    }

    /// What a function written in place keeps of the local `at` of the code
    /// around it: a `Weak` to a heap, and a copy of a value that copies. A
    /// value that moves is read where it is when the function goes to a
    /// lent parameter, which cannot keep it, and moves into the function
    /// otherwise. A value that holds a heap and is no heap cannot move in.
    pub(in crate::check) fn captured(&mut self, at: usize, pos: Pos) -> Result<Expr, Error> {
        let value = self.local(at);
        match self.now(value.ty) {
            Type::Heap(_) => self.weak_to(value, pos),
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
    pub(in crate::check) fn bound(
        &mut self,
        name: &str,
        part: Expr,
        pos: Pos,
    ) -> Result<Expr, Error> {
        match self.now(part.ty) {
            Type::Heap(_) => self.weak_to(part, pos),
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

    /// `w.get` of the `Weak` `base` to a heap of the type at `at`.
    pub(in crate::check) fn weak_get(
        &mut self,
        base: Expr,
        at: usize,
        pos: Pos,
    ) -> Result<Expr, Error> {
        let value = self.tables.heap_value(at);
        let Some(ty) = self.option_of(value, pos)? else {
            return Ok(unknown());
        };
        Ok(Expr {
            kind: ExprKind::Heap(HeapOp::Get(Box::new(base))),
            ty,
        })
    }

    /// The type of the name of a loop over an array of `element`, which
    /// reads each element where it is. A heap stays in the array, and the
    /// name is a `Weak` to it. Another value that holds a heap cannot have
    /// a name there.
    pub(in crate::check) fn loop_element(&self, element: Type, pos: Pos) -> Result<Type, Error> {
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

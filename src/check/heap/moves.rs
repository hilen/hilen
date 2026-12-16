//! A value that goes to a place of its own: a local moves out of where it
//! was, and so does a part of one, while a heap read where it is gives a
//! `Weak` to it.

use std::mem::replace;

use super::{
    super::{body::Scope, slices::needs_copy},
    is_place,
};
use crate::{
    ast::DROP,
    error::{Error, Pos},
    typed::{Expr, ExprKind, Type, heap::HeapOp},
};

impl Scope<'_> {
    /// A value that goes to a place of its own, like a new name, a field or
    /// a parameter that takes it. A local whose value moves moves out, and
    /// so does a part of a local, like an element: the rest of the local
    /// drops. A heap that is read where it is gives a `Weak` to it.
    pub(in crate::check) fn taken(&mut self, found: Expr, pos: Pos) -> Result<Expr, Error> {
        let ty = self.now(found.ty);
        if self.scoped(ty) {
            return Err(Error::at(
                pos,
                "a scoped task stays in its block, use `detach` to let it leave",
            ));
        }
        if !self.tables.moves(ty) {
            return Ok(found);
        }
        if self.is_slice(&found) {
            return Err(needs_copy(pos));
        }
        match found.kind {
            ExprKind::Borrowed(_, origin) => {
                self.loans.retry = Some(origin);
                Ok(found)
            }
            ExprKind::Call {
                function,
                mut args,
                changed: None,
            } if self.lookup(function) => {
                let receiver = args.remove(0);
                let owned = self.taken(receiver, pos)?;
                args.insert(0, owned);
                Ok(Expr {
                    kind: ExprKind::Call {
                        function,
                        args,
                        changed: None,
                    },
                    ty,
                })
            }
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
            } if matches!(value.kind, ExprKind::Local(_))
                || matches!(value.kind, ExprKind::Call { function, .. } if self.lookup(function)) =>
            {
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
                Type::Heap(_) => {
                    let weak = self.weak_to(found, pos)?;
                    self.note_wrap(pos, ty, &weak);
                    Ok(weak)
                }
                _ => self.moved_out(found, ty, pos),
            },
            _ => Ok(found),
        }
    }

    pub(in crate::check) fn take_heap(&mut self, mut heap: Expr, pos: Pos) -> Result<Expr, Error> {
        if self.is_slice(&heap) {
            return Err(needs_copy(pos));
        }
        let ty = heap.ty;
        // Move the field out of the temporary before its line drops it.
        let mut base = &mut heap;
        loop {
            match &mut base.kind {
                ExprKind::Part { base: inner, .. }
                | ExprKind::Element { base: inner, .. }
                | ExprKind::Value { base: inner, .. }
                | ExprKind::Unwrap { value: inner, .. } => base = inner,
                kind @ ExprKind::Block(_) => {
                    let ExprKind::Block(block) = kind else {
                        unreachable!()
                    };
                    let Some(tail) = block.tail.as_deref() else {
                        break;
                    };
                    let ExprKind::Local(local) = tail.kind else {
                        break;
                    };
                    if !self.waits(local) {
                        break;
                    }
                    let ExprKind::Block(mut held) = replace(kind, ExprKind::Local(local)) else {
                        unreachable!()
                    };
                    held.tail = Some(Box::new(self.take_heap(heap, pos)?));
                    return Ok(Expr {
                        kind: ExprKind::Block(held),
                        ty,
                    });
                }
                _ => break,
            }
        }
        match heap.kind {
            ExprKind::Part { .. }
            | ExprKind::Element { .. }
            | ExprKind::Value { .. }
            | ExprKind::Heap(HeapOp::Deref { .. } | HeapOp::Get(_)) => {
                self.moved_out(heap, ty, pos)
            }
            _ => {
                let owner = self.taken(heap, pos)?;
                if matches!(owner.ty, Type::Weak(_)) {
                    return Err(Error::at(pos, "`take()` needs the owner of the heap"));
                }
                Ok(owner)
            }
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
                ExprKind::Borrowed(_, origin) => {
                    self.loans.retry = Some(*origin);
                    return Ok(part);
                }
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
}

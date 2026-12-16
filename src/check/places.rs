//! The places a statement gives a new value, and the locals that must stay
//! as they are.

use std::ops::Range;

use super::{
    body::{Kind, Scope},
    functions::free_name,
    names::Seen,
};
use crate::{
    ast,
    error::{Error, Pos},
    layout::case_parts,
    names::{is_small_case, small_case},
    typed::{Expr, ExprKind, Hop, Inside, Place, Type, heap::HeapOp},
};

impl<'a> Scope<'a> {
    /// Where a value lives, when it is a local, a field inside one, or an
    /// element or a value of a key of an array or a dictionary there.
    pub(super) fn place(&self, expr: &Expr) -> Option<Place> {
        let (base, into) = match &expr.kind {
            ExprKind::Local(local) => {
                return Some(Place {
                    local: *local,
                    reals: 0..self.size(expr.ty),
                    hops: Vec::new(),
                    ty: expr.ty,
                });
            }
            ExprKind::Part { base, reals } => {
                let mut outer = self.place(base)?;
                let span = match outer.hops.last_mut() {
                    Some(hop) => {
                        hop.whole = false;
                        &mut hop.reals
                    }
                    None => &mut outer.reals,
                };
                let start = span.start;
                *span = start + reals.start..start + reals.end;
                outer.ty = expr.ty;
                return Some(outer);
            }
            ExprKind::Element { base, index } => (base, Inside::Element((**index).clone())),
            ExprKind::Value { base, key } => (base, Inside::Value((**key).clone())),
            // The `!` of an optional heap goes into its value, whose `None`
            // has no block.
            ExprKind::Heap(HeapOp::Deref { base, weak }) => match &base.kind {
                ExprKind::Unwrap {
                    value,
                    option: true,
                    message,
                } if matches!(base.ty, Type::Heap(_)) => {
                    let Type::Struct(option) = value.ty else {
                        return None;
                    };
                    let mut outer = self.place(&Expr {
                        kind: ExprKind::Part {
                            base: value.clone(),
                            reals: case_parts(&self.tables.structs, option, 0),
                        },
                        ty: base.ty,
                    })?;
                    outer.hops.push(Hop {
                        into: Inside::Heap {
                            weak: false,
                            value: expr.ty,
                            unwrap: Some(message.clone()),
                        },
                        of: expr.ty,
                        reals: 0..self.size(expr.ty),
                        whole: true,
                    });
                    outer.ty = expr.ty;
                    return Some(outer);
                }
                _ => (
                    base,
                    Inside::Heap {
                        weak: *weak,
                        value: expr.ty,
                        unwrap: None,
                    },
                ),
            },
            _ => return None,
        };
        let mut outer = self.place(base)?;
        outer.hops.push(Hop {
            into,
            of: expr.ty,
            reals: 0..self.size(expr.ty),
            whole: true,
        });
        outer.ty = expr.ty;
        Some(outer)
    }

    /// What the local of a place is, like ``` `x` is the counter of its
    /// loop ```, when it must stay as it is. A change of `self` is allowed
    /// and noted: it makes the method a changing one. A change of a
    /// parameter is allowed and noted too: the function then owns a copy.
    pub(super) fn fixed(&mut self, place: &Place, pos: Pos) -> Option<String> {
        // A change in a heap leaves the local as it is.
        if place
            .hops
            .iter()
            .any(|hop| matches!(hop.into, Inside::Heap { .. }))
        {
            return None;
        }
        if let Some((_, name)) = self.walked.iter().find(|(walked, _)| meet(walked, place)) {
            return Some(format!("`{name}` is an array that a `for` loop walks"));
        }
        self.loans.require_owner(place.local);
        if let Some(why) = self.borrow_conflict(place.local) {
            return Some(why);
        }
        let local = &self.locals[place.local];
        if self.floor.is_some_and(|floor| place.local < floor) {
            return Some(format!(
                "`{}` is a name of the code around this function",
                local.name
            ));
        }
        match local.kind {
            Kind::Variable => None,
            Kind::SelfValue => {
                if self.changes.is_none() {
                    self.changes = Some(pos);
                }
                None
            }
            // A parameter written as a heap is the own value of the
            // function. Any other value that holds a heap is lent and is
            // never copied.
            Kind::Taken if self.tables.holds_heap(self.now(local.ty)) => None,
            Kind::Parameter if self.tables.holds_heap(self.now(local.ty)) => Some(format!(
                "`{}` is lent to this function and holds a heap",
                local.name
            )),
            // A function value reads its values where they are.
            Kind::Parameter
                if self.floor.is_some_and(|floor| place.local >= floor)
                    && self.tables.moves(self.now(local.ty)) =>
            {
                Some(format!("`{}` is lent to this function value", local.name))
            }
            Kind::Taken | Kind::Parameter => {
                if !self.changed_params.contains(&place.local) {
                    self.changed_params.push(place.local);
                }
                // The function takes a value that moves to change it.
                if matches!(local.kind, Kind::Parameter)
                    && self.floor.is_none()
                    && self.tables.moves(self.now(local.ty))
                {
                    self.took_param(place.local);
                }
                None
            }
            Kind::NumberSelf => Some("`self` is the number of its method".to_string()),
            Kind::Counter => Some(format!("`{}` is the counter of its loop", local.name)),
            Kind::Element => Some(format!("`{}` is the element of its loop", local.name)),
            Kind::Lent(_) => Some(format!(
                "`{}` is a part of a value that is lent to this code",
                local.name
            )),
            Kind::Known => Some(format!(
                "`{}` holds a value known while the program is built",
                local.name
            )),
        }
    }

    /// The place a statement gives a new value, with the type of the value
    /// it holds now. `pos` is the place of the operator of the statement.
    pub(super) fn target(
        &mut self,
        target: &'a ast::Expr,
        pos: Pos,
    ) -> Result<(Place, Type), Error> {
        let old = self.expr(target)?;
        let Some(place) = self.place(&old) else {
            return Err(Error::at(
                pos,
                "only a variable or a field of it can get a new value",
            ));
        };
        if let Some(what) = self.fixed(&place, target.pos) {
            return Err(Error::at(target.pos, format!("{what} and cannot change")));
        }
        Ok((place, old.ty))
    }

    /// The place a `=` gives a new value. A key of a dictionary that the
    /// `=` can add moves into the dictionary.
    pub(super) fn assigned(&mut self, mut place: Place, pos: Pos) -> Result<Place, Error> {
        if let Some(hop) = place.hops.last_mut()
            && hop.whole
            && let Inside::Value(key) = &mut hop.into
        {
            let read = std::mem::replace(
                key,
                Expr {
                    kind: ExprKind::Number(0.0),
                    ty: Type::Unit,
                },
            );
            *key = self.taken(read, pos)?;
        }
        Ok(place)
    }

    /// A bare name in front of a `=` is new by it: no local has the name,
    /// and in a method no field of its struct. A constant cannot get a
    /// new value.
    pub(super) fn is_new(&self, name: &str, pos: Pos) -> Result<bool, Error> {
        if self.find(name).is_some() {
            return Ok(false);
        }
        let tables = self.tables;
        if let Some(Type::Struct(owner)) = self.signature.owner
            && tables.structs[owner]
                .fields
                .iter()
                .any(|field| field.name == name)
        {
            return Ok(false);
        }
        if let Seen::One(index) = tables.constant_names.seen(tables.world, self.unit, name)
            && self.sees(index)
        {
            return Err(Error::at(
                pos,
                format!("`{name}` is a constant and cannot change"),
            ));
        }
        Ok(true)
    }

    /// Refuses a name that cannot be declared here.
    pub(super) fn can_declare(&self, name: &str, pos: Pos) -> Result<(), Error> {
        if self.valued.is_some() {
            return Err(Error::at(
                pos,
                "the value of a constant cannot declare a name",
            ));
        }
        if self.unnamed_values {
            free_name(name, pos)?;
        }
        if !is_small_case(name) {
            return Err(Error::at(
                pos,
                format!(
                    "`{name}` is declared in a function, so it is written in small letters, like `{}`",
                    small_case(name)
                ),
            ));
        }
        Ok(())
    }
}

/// The 2 places may share a part. An index or a key is known only when the
/// program runs, so 2 of them count as the same.
fn meet(a: &Place, b: &Place) -> bool {
    fn cross(a: &Range<usize>, b: &Range<usize>) -> bool {
        a.start < b.end && b.start < a.end
    }
    a.local == b.local
        && cross(&a.reals, &b.reals)
        && a.hops
            .iter()
            .zip(&b.hops)
            .all(|(x, y)| cross(&x.reals, &y.reals))
}

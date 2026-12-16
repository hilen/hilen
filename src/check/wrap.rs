//! A value where an `Option` of its type is wanted becomes the `Some` of
//! that `Option`, like the `5` of `x: F64? = 5`. A value that is an `Option`
//! itself is never wrapped again.

use super::{body::Scope, cases::variant, numbers::changed};
use crate::{
    number::fits,
    typed::{Expr, Type},
};

impl Scope<'_> {
    /// The place of the `Option` struct `ty` in the list of structs, and
    /// the type its `Some` holds. None for any other type.
    pub(super) fn some_of(&self, ty: Type) -> Option<(usize, Type)> {
        let Type::Struct(owner) = self.now(ty) else {
            return None;
        };
        let tables = self.tables;
        let (template, held) = tables.copied[owner]?;
        tables.is_option(template).then_some((owner, held))
    }

    /// `found` as the `Some` of `wanted`, when `wanted` is an `Option` of
    /// the type of `found`. The flag says it is the `Some` now, `found`
    /// comes back as it is when it does not fit so.
    pub(super) fn wrap_some(&mut self, found: Expr, wanted: Type) -> (Expr, bool) {
        let Some((owner, held)) = self.some_of(wanted) else {
            return (found, false);
        };
        let tables = self.tables;
        let (from, to) = (self.now(found.ty), self.now(held));
        if !tables.settled(to) || self.some_of(from).is_some() {
            return (found, false);
        }
        let value = match from {
            Type::Open(_) if to.is_number() => {
                self.meet(from, to);
                found
            }
            _ if !tables.settled(from) => return (found, false),
            _ if from == to => found,
            _ if from.is_number() && to.is_number() && fits(from, to) => changed(found, to),
            _ => return (found, false),
        };
        (variant(owner, 0, vec![value]), true)
    }
}

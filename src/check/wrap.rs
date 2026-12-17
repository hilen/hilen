//! A value where an `Option` of its type is wanted becomes the `Some` of
//! that `Option`, like the `5` of `x: F64? = 5`. A value that is an `Option`
//! itself is never wrapped again.

use super::{body::Scope, cases::variant, numbers::changed, typing::{ExpressionRule as Rule, Operation}};
use crate::{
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
        if self.some_of(from).is_some() {
            return (found, false);
        }
        let value = match tables.expression_rule(Operation::Optional, from, to) {
            Rule::Infer => {
                self.meet(from, to);
                found
            }
            Rule::Accept => found,
            Rule::Widen => changed(found, to),
            Rule::Reject => return (found, false),
            _ => unreachable!("invalid optional conversion"),
        };
        (variant(owner, 0, vec![value]), true)
    }
}

//! The values that are `true` or `false`: a comparison, `not`, `and` and
//! `or`.

use super::body::Scope;
use crate::{
    ast::{self, Comparison, Link, Logic},
    error::{Error, Pos},
    typed::{Expr, ExprKind, Type},
};

/// `true` or `false` as a value.
pub(super) fn truth(value: bool) -> Expr {
    Expr {
        kind: ExprKind::Number(if value { 1.0 } else { 0.0 }),
        ty: Type::Bool,
    }
}

impl<'a> Scope<'a> {
    /// A chain of comparisons, like `a < b` or `0 <= x < 1`.
    pub(super) fn compare(
        &mut self,
        first: &'a ast::Expr,
        links: &'a [Link],
    ) -> Result<Expr, Error> {
        let head = self.value(first)?;
        // The type and the place of the value left of the next sign.
        let mut left = (head.ty, first.pos);
        let mut typed = Vec::with_capacity(links.len());
        for link in links {
            let right = self.value(&link.right)?;
            let here = (right.ty, link.right.pos);
            self.comparable(link.op, left, here)?;
            left = here;
            typed.push((link.op, right));
        }
        Ok(Expr {
            kind: ExprKind::Compare {
                first: Box::new(head),
                links: typed,
            },
            ty: Type::Bool,
        })
    }

    /// Refuses 2 neighbors of a chain that the sign cannot compare. A sign
    /// like `<` compares 2 numbers, and `==` and `!=` also 2 `Bool`
    /// values or 2 texts. A value whose type is not known yet passes.
    fn comparable(
        &self,
        op: Comparison,
        (left, left_pos): (Type, Pos),
        (right, right_pos): (Type, Pos),
    ) -> Result<(), Error> {
        let tables = self.tables;
        let wrong = |ty: Type| tables.settled(ty) && ty != Type::Real;
        if !op.equality() {
            if wrong(left) {
                return Err(self.needs(Type::Real, left, left_pos));
            }
            if wrong(right) {
                return Err(self.needs(Type::Real, right, right_pos));
            }
            return Ok(());
        }
        let equal =
            |ty: Type| !tables.settled(ty) || matches!(ty, Type::Real | Type::Bool | Type::Text);
        if !equal(left) {
            return Err(Error::at(
                left_pos,
                format!(
                    "`{}` compares 2 numbers, 2 `Bool` values or 2 texts, but this is {}",
                    op.sign(),
                    self.a(left)
                ),
            ));
        }
        if tables.settled(left) && !tables.same(left, right) {
            return Err(self.needs(left, right, right_pos));
        }
        Ok(())
    }

    /// The error for a value of the type `found` where one of `wanted` is
    /// needed.
    fn needs(&self, wanted: Type, found: Type, pos: Pos) -> Error {
        Error::at(
            pos,
            format!(
                "{} is needed here, but this is {}",
                self.a(wanted),
                self.a(found)
            ),
        )
    }

    pub(super) fn not(&mut self, inner: &'a ast::Expr) -> Result<Expr, Error> {
        let inner = self.typed(inner, Type::Bool)?;
        Ok(Expr {
            kind: ExprKind::Not(Box::new(inner)),
            ty: Type::Bool,
        })
    }

    pub(super) fn logic(
        &mut self,
        op: Logic,
        left: &'a ast::Expr,
        right: &'a ast::Expr,
    ) -> Result<Expr, Error> {
        let left = self.typed(left, Type::Bool)?;
        let right = self.typed(right, Type::Bool)?;
        Ok(Expr {
            kind: ExprKind::Logic {
                op,
                left: Box::new(left),
                right: Box::new(right),
            },
            ty: Type::Bool,
        })
    }
}

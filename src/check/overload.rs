//! The operators a method gives its meaning to that are no arithmetic:
//! `==` and `<`, which the other comparisons are built from, `+=`, and the
//! read and the write of an element of a struct by `[ ]`.

use super::{Operator, body::Scope, expr::unknown};
use crate::{
    ast::{self, Overload},
    error::{Error, Pos},
    typed::{Expr, Type},
};

/// What a type gives an operator.
pub(super) enum Overloaded {
    /// The function of its method, or of the copy of its template.
    Function(usize),
    /// The copy of a template that is not made yet.
    Waits,
    /// The type has no method for the operator.
    Missing,
}

impl<'a> Scope<'a> {
    /// `target += value` by the `+=` of the type `ty` of the target, which
    /// changes it. None when the type has no `+=`, so `+` gives the new
    /// value.
    pub(super) fn add_assign(
        &mut self,
        target: &'a ast::Expr,
        value: &'a ast::Expr,
        ty: Type,
        pos: Pos,
    ) -> Result<Option<Expr>, Error> {
        let tables = self.tables;
        if !matches!(ty, Type::Text | Type::Struct(_))
            || !tables.has_overload(Overload::AddAssign, ty)
        {
            return Ok(None);
        }
        let receiver = self.expr(target)?;
        let receiver = self.kept(receiver, target.pos);
        let piece = self.operand_of(Overload::AddAssign, ty, value)?;
        // A value whose type is not known yet waits for a later read.
        if !tables.settled(self.now(piece.ty)) {
            return Ok(Some(unknown()));
        }
        match self.overload_of(Overload::AddAssign, &receiver, &piece, pos)? {
            Overloaded::Function(function) => self
                .invoke_values(function, Some(receiver), vec![piece], &[value.pos], pos)
                .map(Some),
            Overloaded::Waits => Ok(Some(unknown())),
            Overloaded::Missing => Err(Error::at(
                value.pos,
                format!(
                    "`+=` is not defined for {} and {}",
                    self.a(ty),
                    self.a(piece.ty)
                ),
            )),
        }
    }

    /// The value the 1 method of the operator `op` of the type `ty` takes
    /// behind it, lent and typed as that method takes it.
    fn operand_of(&mut self, op: Overload, ty: Type, value: &'a ast::Expr) -> Result<Expr, Error> {
        let mut takes =
            self.tables
                .operators
                .keys()
                .filter_map(|(owner, operator)| match operator {
                    Operator::Overload(known, right) if *known == op && *owner == ty => {
                        Some(*right)
                    }
                    _ => None,
                });
        match (takes.next(), takes.next()) {
            (Some(right), None) => self.lent(value, right, false),
            _ => self.value(value),
        }
    }

    /// `base[index]` of a struct with its own `[ ]`: a call of it.
    pub(super) fn struct_index(
        &mut self,
        base: Expr,
        index: &'a ast::Expr,
        pos: Pos,
    ) -> Result<Expr, Error> {
        let ty = self.now(base.ty);
        if !self.tables.has_overload(Overload::Index, ty) {
            return Err(Error::at(
                pos,
                format!(
                    "{} has no elements, only an array, a dictionary or a struct with its own `[ ]` has `[ ]`",
                    self.a(ty)
                ),
            ));
        }
        let at = self.operand_of(Overload::Index, ty, index)?;
        if !self.tables.settled(self.now(at.ty)) {
            return Ok(unknown());
        }
        match self.overload_of(Overload::Index, &base, &at, pos)? {
            Overloaded::Function(function) => {
                self.invoke_values(function, Some(base), vec![at], &[index.pos], pos)
            }
            Overloaded::Waits => Ok(unknown()),
            Overloaded::Missing => Err(Error::at(
                index.pos,
                format!(
                    "`[ ]` of {} takes no index of the type {}",
                    self.a(ty),
                    self.a(at.ty)
                ),
            )),
        }
    }

    /// `base[index] = value` of a struct with its own `[ ]=`, a call of it
    /// that changes the struct. None for any other target.
    pub(super) fn index_assign(
        &mut self,
        target: &'a ast::Expr,
        value: &'a ast::Expr,
        pos: Pos,
    ) -> Result<Option<Expr>, Error> {
        let ast::ExprKind::Index { base, index } = &target.kind else {
            return Ok(None);
        };
        let receiver = self.expr(base)?;
        let ty = self.now(receiver.ty);
        if !matches!(ty, Type::Struct(_)) {
            return Ok(None);
        }
        if !self.tables.has_overload(Overload::IndexMut, ty) {
            return Err(Error::at(
                pos,
                format!(
                    "{} has no `[ ]=` of its own, so an element of it cannot get a new value",
                    self.a(ty)
                ),
            ));
        }
        let receiver = self.kept(receiver, base.pos);
        let at = self.operand_of(Overload::IndexMut, ty, index)?;
        if !self.tables.settled(self.now(at.ty)) {
            return Ok(Some(unknown()));
        }
        match self.overload_of(Overload::IndexMut, &receiver, &at, pos)? {
            Overloaded::Function(function) => {
                let element = self.tables.signatures[function].params.get(1).copied();
                let element = self.typed(value, element.unwrap_or(Type::Unknown))?;
                let places = [index.pos, value.pos];
                self.invoke_values(function, Some(receiver), vec![at, element], &places, pos)
                    .map(Some)
            }
            Overloaded::Waits => Ok(Some(unknown())),
            Overloaded::Missing => Err(Error::at(
                index.pos,
                format!(
                    "`[ ]=` of {} takes no index of the type {}",
                    self.a(ty),
                    self.a(at.ty)
                ),
            )),
        }
    }

    /// The function of the operator `op` of the type of `left`, with
    /// `right` behind it, or with the index `right` for `[ ]` and `[ ]=`.
    pub(super) fn overload_of(
        &mut self,
        op: Overload,
        left: &Expr,
        right: &Expr,
        pos: Pos,
    ) -> Result<Overloaded, Error> {
        let tables = self.tables;
        let (left_type, right_type) = (self.now(left.ty), self.now(right.ty));
        let key = (left_type, Operator::Overload(op, right_type));
        if let Some(&function) = tables.operators.get(&key) {
            return Ok(Overloaded::Function(function));
        }
        let templates = tables.operators_for(op.written(), left_type, Some(right_type));
        let [template] = templates.as_slice() else {
            return Ok(Overloaded::Missing);
        };
        let values = [right.clone()];
        Ok(
            match self.copy_of(*template, Some(left), &values, &[pos], (None, None), pos)? {
                Some(function) => Overloaded::Function(function),
                None => Overloaded::Waits,
            },
        )
    }
}

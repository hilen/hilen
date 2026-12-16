//! The `!` behind a value, which gives what its `Some` or its `Ok` holds
//! and stops the program on a `None` or an `Err`.

use super::{
    body::Scope,
    expr::unknown,
    known::{constant, known},
};
use crate::{
    ast,
    error::{Error, Pos},
    meta::Known,
    typed::{Expr, ExprKind, Type},
};

impl<'a> Scope<'a> {
    /// A value with a `!` behind it, which stands at `pos`. `hint` is the
    /// type the place of the whole has, which the `Some` or the `Ok` of
    /// the value holds.
    pub(super) fn unwrapped(
        &mut self,
        inner: &'a ast::Expr,
        hint: Option<Type>,
        pos: Pos,
    ) -> Result<Expr, Error> {
        self.wrapped = hint;
        let value = self.value(inner)?;
        let tables = self.tables;
        let found = self.now(value.ty);
        let kind = match found {
            Type::Unknown => return Ok(unknown()),
            Type::Struct(owner) => tables.copied[owner].and_then(|(template, _)| {
                if tables.is_option(template) {
                    Some((owner, true))
                } else if tables.is_result(template) {
                    Some((owner, false))
                } else {
                    None
                }
            }),
            _ => None,
        };
        let Some((owner, option)) = kind else {
            return Err(Error::at(
                pos,
                format!(
                    "a `!` stands behind a `Result` or an optional value, but this is {}",
                    self.a(found)
                ),
            ));
        };
        self.unwrap_value(value, owner, option, pos, '!')
    }

    pub(super) fn unwrap_value(
        &self,
        value: Expr,
        owner: usize,
        option: bool,
        pos: Pos,
        operator: char,
    ) -> Result<Expr, Error> {
        let ty = self.tables.structs[owner]
            .cases
            .first()
            .and_then(|case| case.data.first())
            .copied()
            .unwrap_or(Type::Unit);
        // An option of reflection exists only in the checker, so its `!`
        // is decided here.
        if let Some(Known::Option(held)) = constant(&value) {
            return match held {
                Some(held) => Ok(known(*held, ty)),
                None => Err(Error::at(pos, format!("`{operator}` found `None`"))),
            };
        }
        let place = self.tables.world.place(pos);
        Ok(Expr {
            kind: ExprKind::Unwrap {
                value: Box::new(value),
                option,
                message: format!("{place}: `{operator}` found "),
            },
            ty,
        })
    }
}

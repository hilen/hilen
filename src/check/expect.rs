//! `expect`, which ends the program when its condition does not hold.

use super::body::Scope;
use crate::{
    ast,
    error::{Error, Pos},
    typed::{Expr, ExprKind, Type},
};

impl<'a> Scope<'a> {
    /// `expect(condition)`. The message names the place of the `expect`
    /// and the code of its condition.
    pub(super) fn expect(
        &mut self,
        condition: &'a ast::Expr,
        code: &str,
        pos: Pos,
    ) -> Result<Expr, Error> {
        let condition = self.typed(condition, Type::Bool)?;
        let place = self.tables.world.place(pos);
        Ok(Expr {
            kind: ExprKind::Expect {
                condition: Box::new(condition),
                message: format!("{place}: expect({code}) failed"),
            },
            ty: Type::Unit,
        })
    }
}

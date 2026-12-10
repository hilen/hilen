//! The built in functions of the system: `env`, `read_line`,
//! `read_input`, `args` and `exit`. And `expect`, which ends the program
//! when its condition does not hold.

use super::{body::Scope, call::wrong_count, expr::unknown};
use crate::{
    ast,
    builtins::{SystemGives, SystemOp},
    error::{Error, Pos},
    typed::{Builtin, Expr, ExprKind, Type},
};

impl<'a> Scope<'a> {
    /// A function of the system named with no `()`, like `read_line`.
    pub(super) fn system_value(&mut self, op: SystemOp, pos: Pos) -> Result<Expr, Error> {
        let needed = op.params().len();
        if needed > 0 {
            return Err(wrong_count(op.name(), needed, 0, pos));
        }
        self.system(op, Vec::new(), pos)
    }

    /// A call of a function of the system, like `env("HOME")`.
    pub(super) fn system_call(
        &mut self,
        op: SystemOp,
        args: &'a [ast::Expr],
        pos: Pos,
    ) -> Result<Expr, Error> {
        let needed = op.params().len();
        if needed == 0 {
            return Err(Error::at(
                pos,
                format!(
                    "`{}` gives a value, so it is called with no `()`",
                    op.name()
                ),
            ));
        }
        if args.len() != needed {
            return Err(wrong_count(op.name(), needed, args.len(), pos));
        }
        let mut typed = Vec::with_capacity(needed);
        for arg in args {
            typed.push(self.typed(arg, op.takes())?);
        }
        self.system(op, typed, pos)
    }

    fn system(&mut self, op: SystemOp, args: Vec<Expr>, pos: Pos) -> Result<Expr, Error> {
        let ty = match op.gives() {
            SystemGives::Nothing => Type::Unit,
            SystemGives::Text => Type::Text,
            SystemGives::Texts => self.tables.array_of(Type::Text),
            SystemGives::MaybeText => match self.option_of(Type::Text, pos)? {
                Some(ty) => ty,
                None => return Ok(unknown()),
            },
        };
        Ok(Expr {
            kind: ExprKind::Builtin {
                op: Builtin::System(op),
                args,
                changed: None,
            },
            ty,
        })
    }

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

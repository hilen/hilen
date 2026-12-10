//! The built in functions of time: `clock`, `sleep`, `now` and `time`.
//! `now` and `time` give the `Time` of the standard library.

use super::{body::Scope, call::wrong_count, template::Named};
use crate::{
    ast::{self, TIME},
    builtins::TimeOp,
    error::{Error, Pos, Unit},
    number::Whole,
    typed::{Builtin, Expr, ExprKind, Type},
};

/// The fields of `Time` in the order the runtime fills them: the
/// milliseconds since 1970 in UTC, then the seconds of the zone.
const FIELDS: [&str; 2] = ["stamp", "zone"];

fn built_in(op: TimeOp, args: Vec<Expr>, ty: Type) -> Expr {
    Expr {
        kind: ExprKind::Builtin {
            op: Builtin::Time(op),
            args,
            changed: None,
        },
        ty,
    }
}

impl<'a> Scope<'a> {
    /// A function of time named with no `()`, like `now`.
    pub(super) fn time_value(&self, op: TimeOp, pos: Pos) -> Result<Expr, Error> {
        let needed = op.params().len();
        if needed > 0 {
            return Err(wrong_count(op.name(), needed, 0, pos));
        }
        Ok(built_in(op, Vec::new(), self.time_gives(op, pos)?))
    }

    /// A call of a function of time, like `sleep(0.5)`.
    pub(super) fn time_call(
        &mut self,
        op: TimeOp,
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
        Ok(built_in(op, typed, self.time_gives(op, pos)?))
    }

    fn time_gives(&self, op: TimeOp, pos: Pos) -> Result<Type, Error> {
        match op {
            TimeOp::Clock => Ok(Type::Real),
            TimeOp::Sleep => Ok(Type::Unit),
            TimeOp::Now | TimeOp::Local => self.time_struct(pos).map(Type::Struct),
        }
    }

    /// The `Time` of the standard library, by its place in the list of
    /// structs.
    fn time_struct(&self, pos: Pos) -> Result<usize, Error> {
        let tables = self.tables;
        let found = match tables.struct_names.of(Unit::Std, TIME) {
            Some(Named::Struct(owner)) => Some(owner),
            Some(Named::Template(_) | Named::Handle(_)) | None => None,
        };
        let fits = |owner: &usize| {
            let fields = &tables.structs[*owner].fields;
            fields.len() == FIELDS.len()
                && fields
                    .iter()
                    .zip(FIELDS)
                    .all(|(field, name)| field.name == name && field.ty == Type::Whole(Whole::Z))
        };
        found.filter(fits).ok_or_else(|| {
            Error::at(
                pos,
                format!("the standard library has no `{TIME}` that holds a stamp and a zone"),
            )
        })
    }
}

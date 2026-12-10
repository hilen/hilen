//! `random` and `seed`, the 2 built in functions for numbers of chance.

use super::{body::Scope, call::wrong_count};
use crate::{
    ast,
    error::{Error, Pos},
    number::Whole,
    typed::{Builtin, Expr, ExprKind, Type},
};

/// The built in function that gives a real number from 0 up to 1.
pub const RANDOM: &str = "random";
/// The built in function that makes the numbers of `random` repeat.
pub const SEED: &str = "seed";

/// The name is `random` or `seed`.
pub(super) fn of_chance(name: &str) -> bool {
    name == RANDOM || name == SEED
}

/// `random` as a value. It takes no value, so it has no `()`.
pub(super) fn random() -> Expr {
    Expr {
        kind: ExprKind::Builtin {
            op: Builtin::Random,
            args: Vec::new(),
            changed: None,
        },
        ty: Type::Real,
    }
}

impl<'a> Scope<'a> {
    /// A call of `seed`, like `seed(7)`.
    pub(super) fn seed(&mut self, args: &'a [ast::Expr], pos: Pos) -> Result<Expr, Error> {
        let [start] = args else {
            return Err(wrong_count(SEED, 1, args.len(), pos));
        };
        let start = self.typed(start, Type::Whole(Whole::Z))?;
        Ok(Expr {
            kind: ExprKind::Builtin {
                op: Builtin::Seed,
                args: vec![start],
                changed: None,
            },
            ty: Type::Unit,
        })
    }
}

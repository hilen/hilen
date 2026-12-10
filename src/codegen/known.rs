//! A value the checker knows, as the constant the program holds for it.

use super::Generator;
use crate::{
    error::Error,
    meta::Known,
    typed::{Expr, ExprKind, Type, size},
};

fn real(number: f64) -> Expr {
    Expr {
        kind: ExprKind::Number(number),
        ty: Type::Real,
    }
}

impl Generator<'_> {
    /// The value of the type `ty` that `known` stands for.
    pub(super) fn constant(&self, known: &Known, ty: Type) -> Result<Expr, Error> {
        let kind = match (known, ty) {
            (Known::Text(text), Type::Text) => ExprKind::Text(text.clone()),
            (Known::Bool(value), Type::Bool) => ExprKind::Number(if *value { 1.0 } else { 0.0 }),
            (Known::Whole(value), Type::Whole(whole)) => {
                // The bits of a negative number in 2 complement, cut to
                // the bits of its type.
                let bits = value.cast_unsigned();
                let mask = if whole.bits == 128 {
                    u128::MAX
                } else {
                    (1_u128 << whole.bits) - 1
                };
                ExprKind::Whole(bits & mask)
            }
            (Known::List(items), Type::Array(at)) => {
                let element = self.program.arrays[at];
                let mut values = Vec::with_capacity(items.len());
                for item in items {
                    values.push(self.constant(item, element)?);
                }
                ExprKind::Array(values)
            }
            (Known::Option(held), Type::Struct(owner)) => {
                let program = self.program;
                let Some(inner) = program.structs[owner]
                    .cases
                    .first()
                    .and_then(|case| case.data.first().copied())
                else {
                    return Err(only_built());
                };
                let mut parts = Vec::new();
                let start = match held {
                    Some(value) => {
                        parts.push((0, real(0.0)));
                        parts.push((1, self.constant(value, inner)?));
                        1 + size(&program.structs, inner)
                    }
                    None => {
                        parts.push((0, real(1.0)));
                        1
                    }
                };
                for slot in start..size(&program.structs, ty) {
                    parts.push((slot, real(0.0)));
                }
                ExprKind::Literal(parts)
            }
            _ => return Err(only_built()),
        };
        Ok(Expr { kind, ty })
    }
}

/// The error for a value that exists only while the program is built,
/// which the checker lets through.
fn only_built() -> Error {
    Error::new(
        "the code generator met a value that exists only while the program is built, which the checker should have refused",
    )
}

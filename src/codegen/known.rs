//! A value the checker knows, as the constant the program holds for it.

use super::Generator;
use crate::{
    error::Error,
    meta::Known,
    typed::{Expr, ExprKind, Type},
};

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
                let Some(inner) = self.program.structs[owner]
                    .cases
                    .first()
                    .and_then(|case| case.data.first().copied())
                else {
                    return Err(only_built());
                };
                match held {
                    Some(value) => ExprKind::Variant {
                        case: 0,
                        values: vec![self.constant(value, inner)?],
                    },
                    None => ExprKind::Variant {
                        case: 1,
                        values: Vec::new(),
                    },
                }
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

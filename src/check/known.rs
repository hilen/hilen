//! The values the checker knows while it builds: what reflection gives,
//! and what code makes of such values with operators, comparisons and the
//! methods of a text. A value the checker knows becomes a constant of the
//! program, or, like a field, exists only in the checker.

#[cfg(not(bootstrap))]
mod native;
#[cfg(any(test, bootstrap))]
mod reference;

use super::{Tables, body::Scope};
use crate::{
    meta::Known,
    number::Whole,
    typed::{Block, Expr, ExprKind, Piece, Statement, Type},
};

/// A value the checker knows, of the type `ty`.
pub(super) fn known(value: Known, ty: Type) -> Expr {
    Expr {
        kind: ExprKind::Known(value),
        ty,
    }
}

/// A statement that does nothing, for code the checker ran itself.
pub(super) fn nothing() -> Statement {
    Statement::Run(Expr {
        kind: ExprKind::Block(Block::default()),
        ty: Type::Unit,
    })
}

/// The value of an expression when the checker knows it: a value of
/// reflection, or a text, a whole number or a `Bool` the code writes.
pub(super) fn constant(expr: &Expr) -> Option<Known> {
    match &expr.kind {
        ExprKind::Known(value) => Some(value.clone()),
        ExprKind::Text(text) => Some(Known::Text(text.clone())),
        ExprKind::Number(number) => match expr.ty {
            Type::Bool => Some(Known::Bool(*number != 0.0)),
            // A written number of the first read, which has no type yet.
            Type::Open(_) | Type::Whole(_) if number.fract() == 0.0 => {
                Some(Known::Whole(*number as i128))
            }
            _ => None,
        },
        ExprKind::Whole(bits) => match expr.ty {
            Type::Whole(whole) => Some(Known::Whole(signed(*bits, whole))),
            _ => None,
        },
        ExprKind::Negate(inner) => {
            let Known::Whole(value) = constant(inner)? else { return None };
            #[cfg(bootstrap)]
            return value.checked_neg().map(Known::Whole);
            #[cfg(not(bootstrap))]
            native::negated(value)
        }
        ExprKind::Constant { value, .. } => constant(value),
        _ => None,
    }
}

fn signed(bits: u128, whole: Whole) -> i128 {
    #[cfg(bootstrap)]
    return reference_signed(bits, whole);
    #[cfg(not(bootstrap))]
    {
        let value = native::integer(bits, whole);
        #[cfg(test)]
        assert_eq!(value, reference_signed(bits, whole));
        value
    }
}

#[cfg(any(test, bootstrap))]
fn reference_signed(bits: u128, whole: Whole) -> i128 {
    if !whole.signed || whole.bits == 128 {
        return bits.cast_signed();
    }
    let top = 1_u128 << (whole.bits - 1);
    if bits & top == 0 {
        bits.cast_signed()
    } else {
        bits.cast_signed() - (1_i128 << whole.bits)
    }
}

fn is_known(expr: &Expr) -> bool {
    matches!(expr.kind, ExprKind::Known(_))
}

/// A value right inside the expression is one the checker knows, so the
/// expression can be one too.
fn holds_known(expr: &Expr) -> bool {
    match &expr.kind {
        ExprKind::Compare { first, links, .. } => {
            is_known(first) || links.iter().any(|(_, right)| is_known(right))
        }
        ExprKind::Logic { left, right, .. } | ExprKind::Binary { left, right, .. } => {
            is_known(left) || is_known(right)
        }
        ExprKind::Not(inner) | ExprKind::Negate(inner) => is_known(inner),
        ExprKind::Format(pieces) => pieces
            .iter()
            .any(|piece| matches!(piece, Piece::Value(value) if is_known(value))),
        _ => false,
    }
}

pub(super) fn text_call<'e>(
    symbol: &str, values: impl Iterator<Item = &'e Expr> + Clone, result: Type,
) -> Option<Expr> {
    let reflected = values.clone().any(is_known);
    if !reflected && symbol != "Text_add" { return None; }
    #[cfg(any(test, bootstrap))]
    let expected = if reflected {
        reference::known_call(symbol, values.clone())
    } else {
        reference::joined_text(symbol, values.clone()).map(Known::Text)
    };
    #[cfg(bootstrap)]
    let value = expected?;
    #[cfg(not(bootstrap))]
    let value = {
        let found = native::call(symbol, values, reflected);
        #[cfg(test)]
        assert!(found == expected, "different constant call for {symbol}");
        found?
    };
    if reflected { return Some(known(value, result)); }
    let Known::Text(joined) = value else { unreachable!() };
    Some(Expr { kind: ExprKind::Text(joined), ty: Type::Text })
}

impl Scope<'_> {
    /// An expression of values the checker knows, as the value it gives.
    /// Any other expression stays as it is.
    pub(super) fn fold(&self, expr: Expr) -> Expr {
        if !holds_known(&expr) {
            return expr;
        }
        match self.evaluate(&expr) {
            Some(value) => known(value, expr.ty),
            None => expr,
        }
    }

    fn evaluate(&self, expr: &Expr) -> Option<Known> {
        #[cfg(bootstrap)]
        return self.reference_evaluate(expr);
        #[cfg(not(bootstrap))]
        {
            let found = native::expression(expr, |ty| self.type_name(ty));
            #[cfg(test)]
            assert!(found == self.reference_evaluate(expr), "constant evaluator differs");
            found
        }
    }
}

impl Tables<'_> {
    /// The place of a set of values of reflection in `known_sets`.
    pub(super) fn known_set(&self, values: Vec<Known>) -> usize {
        let mut sets = self.known_sets.borrow_mut();
        match sets.iter().position(|known| *known == values) {
            Some(at) => at,
            None => {
                sets.push(values);
                sets.len() - 1
            }
        }
    }

    /// The values of the set at `at` of `known_sets`.
    pub(super) fn known_values(&self, at: usize) -> Vec<Known> {
        self.known_sets.borrow()[at].clone()
    }
}

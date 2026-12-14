//! The values the checker knows while it builds: what reflection gives,
//! and what code makes of such values with operators, comparisons and the
//! methods of a text. A value the checker knows becomes a constant of the
//! program, or, like a field, exists only in the checker.

use std::cmp::Ordering;

use super::{Tables, body::Scope};
use crate::{
    ast::{BinaryOp, Comparison, Logic},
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
        ExprKind::Negate(inner) => match constant(inner)? {
            Known::Whole(value) => Some(Known::Whole(value.checked_neg()?)),
            _ => None,
        },
        ExprKind::Constant { value, .. } => constant(value),
        _ => None,
    }
}

/// The number the bits of a whole number of a type stand for.
fn signed(bits: u128, whole: Whole) -> i128 {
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

/// How 2 known values compare, None for an operator that does not order them.
fn compared(op: Comparison, left: &Known, right: &Known) -> Option<bool> {
    let order = match (left, right) {
        (Known::Text(one), Known::Text(other)) => one.as_bytes().cmp(other.as_bytes()),
        (Known::Whole(one), Known::Whole(other)) => one.cmp(other),
        _ => {
            return match op {
                Comparison::Equal => Some(left == right),
                Comparison::NotEqual => Some(left != right),
                Comparison::Less
                | Comparison::LessEqual
                | Comparison::Greater
                | Comparison::GreaterEqual => None,
            };
        }
    };
    Some(match op {
        Comparison::Equal => order == Ordering::Equal,
        Comparison::NotEqual => order != Ordering::Equal,
        Comparison::Less => order == Ordering::Less,
        Comparison::LessEqual => order != Ordering::Greater,
        Comparison::Greater => order == Ordering::Greater,
        Comparison::GreaterEqual => order != Ordering::Less,
    })
}

fn whole(value: &Known) -> Option<i128> {
    match value {
        Known::Whole(value) => Some(*value),
        _ => None,
    }
}

fn truth(value: &Known) -> Option<bool> {
    match value {
        Known::Bool(value) => Some(*value),
        _ => None,
    }
}

fn text(value: &Known) -> Option<&str> {
    match value {
        Known::Text(text) => Some(text),
        _ => None,
    }
}

/// The text `+` of 2 texts in quotes or text constants gives. With a
/// value of reflection on a side `known_call` joins them.
pub(super) fn joined_text<'e>(
    symbol: &str,
    values: impl Iterator<Item = &'e Expr> + Clone,
) -> Option<String> {
    if symbol != "Text_add" || values.clone().any(is_known) {
        return None;
    }
    let mut joined = String::new();
    for value in values {
        joined.push_str(text(&constant(value)?)?);
    }
    Some(joined)
}

/// What a call of the C function `symbol` of `std/text.math` gives, when
/// the checker knows each text it takes and 1 of them is a value of
/// reflection.
pub(super) fn known_call<'e>(
    symbol: &str,
    values: impl Iterator<Item = &'e Expr> + Clone,
) -> Option<Known> {
    if !values.clone().any(is_known) {
        return None;
    }
    let values: Vec<Known> = values.map(constant).collect::<Option<_>>()?;
    let texts: Vec<&str> = values.iter().map(text).collect::<Option<_>>()?;
    Some(match (symbol, texts.as_slice()) {
        ("Text_count", [one]) => Known::Whole(i128::try_from(one.chars().count()).ok()?),
        ("Text_size", [one]) => Known::Whole(i128::try_from(one.len()).ok()?),
        ("Text_is_empty", [one]) => Known::Bool(one.is_empty()),
        ("Text_trim", [one]) => Known::Text(one.trim().to_string()),
        ("Text_contains", [one, other]) => Known::Bool(one.contains(other)),
        ("Text_starts_with", [one, other]) => Known::Bool(one.starts_with(other)),
        ("Text_ends_with", [one, other]) => Known::Bool(one.ends_with(other)),
        ("Text_add", [one, other]) => Known::Text(format!("{one}{other}")),
        _ => return None,
    })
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
        match &expr.kind {
            ExprKind::Compare { first, links, .. } => {
                let mut left = constant(first)?;
                for (op, right) in links {
                    let right = constant(right)?;
                    if !compared(*op, &left, &right)? {
                        return Some(Known::Bool(false));
                    }
                    left = right;
                }
                Some(Known::Bool(true))
            }
            ExprKind::Logic { op, left, right } if expr.ty == Type::Bool => {
                // The right value is never read when the left one tells
                // the answer, so it does not have to be known.
                let first = constant(left).and_then(|value| truth(&value));
                match (op, first) {
                    (Logic::And, Some(false)) => return Some(Known::Bool(false)),
                    (Logic::Or, Some(true)) => return Some(Known::Bool(true)),
                    _ => {}
                }
                let (first, second) = (first?, truth(&constant(right)?)?);
                Some(Known::Bool(match op {
                    Logic::And => first && second,
                    Logic::Or => first || second,
                    Logic::Xor => first != second,
                }))
            }
            ExprKind::Not(inner) => Some(Known::Bool(!truth(&constant(inner)?)?)),
            ExprKind::Negate(inner) => Some(Known::Whole(whole(&constant(inner)?)?.checked_neg()?)),
            ExprKind::Binary { op, left, right } => {
                let (left, right) = (whole(&constant(left)?)?, whole(&constant(right)?)?);
                let value = match op {
                    BinaryOp::Add => left.checked_add(right),
                    BinaryOp::Subtract => left.checked_sub(right),
                    BinaryOp::Multiply => left.checked_mul(right),
                    _ => None,
                }?;
                Some(Known::Whole(value))
            }
            ExprKind::Format(pieces) => {
                let mut made = String::new();
                for piece in pieces {
                    match piece {
                        Piece::Letters(letters) => made.push_str(letters),
                        Piece::Value(value) => made.push_str(&self.written_known(value)?),
                    }
                }
                Some(Known::Text(made))
            }
            _ => None,
        }
    }

    /// A known value as a text in braces writes it.
    fn written_known(&self, value: &Expr) -> Option<String> {
        Some(match constant(value)? {
            Known::Text(text) => text,
            Known::Whole(number) => number.to_string(),
            Known::Bool(value) => value.to_string(),
            Known::Type(ty) => self.type_name(ty),
            _ => return None,
        })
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

use std::cmp::Ordering;

use super::{Expr, ExprKind, Known, Piece, Scope, Type, constant, is_known};
use crate::ast::{BinaryOp, Comparison, Logic};

pub(super) fn compared(op: Comparison, left: &Known, right: &Known) -> Option<bool> {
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
    pub(super) fn reference_evaluate(&self, expr: &Expr) -> Option<Known> {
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

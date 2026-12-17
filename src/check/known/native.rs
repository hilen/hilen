use std::mem::MaybeUninit;

use super::{Expr, ExprKind, Known, Piece, Type, constant};

include!(concat!(env!("OUT_DIR"), "/fold.rs"));

#[repr(C)]
struct Text {
    bytes: *const u8,
    length: i64,
    capacity: i64,
}

impl Text {
    fn borrow(text: &str) -> Self {
        Self { bytes: text.as_ptr(), length: text.len() as i64, capacity: 0 }
    }

    fn copy(&self) -> String {
        if self.length == 0 { return String::new(); }
        let bytes = unsafe { std::slice::from_raw_parts(self.bytes, self.length as usize) };
        std::str::from_utf8(bytes).expect("Hilen text").to_owned()
    }
}

#[repr(C)]
struct Value {
    number: i128,
    text: Text,
    kind: Kind,
}

#[repr(C)]
struct Term {
    value: Value,
    op: Text,
}

unsafe extern "C" {
    fn hl_evaluate(terms: *const Term, count: usize, output: *mut Value);
    fn hl_fold_drop(output: &mut Value);
    fn hl_constant_integer(high: u64, low: u64, width: i64, sign: bool, output: *mut i128);
}

pub(super) fn integer(bits: u128, whole: super::Whole) -> i128 {
    let mut result = 0;
    unsafe {
        hl_constant_integer((bits >> 64) as u64, bits as u64, i64::from(whole.bits), whole.signed, &mut result);
    }
    result
}

pub(super) fn negated(value: i128) -> Option<Known> {
    let result = evaluate("-", &[("", Some(Known::Whole(value)))]);
    #[cfg(test)]
    assert!(result == value.checked_neg().map(Known::Whole));
    result
}

fn evaluate(op: &str, values: &[(&str, Option<Known>)]) -> Option<Known> {
    let mut identities = Vec::new();
    let terms: Vec<_> = values.iter().enumerate().map(|(index, (link, item))| {
        let (kind, number, text) = match item {
            None => (Kind::Unknown, 0, ""),
            Some(Known::Bool(value)) => (Kind::Boolean, i128::from(*value), ""),
            Some(Known::Whole(value)) => (Kind::Whole, *value, ""),
            Some(Known::Text(value)) => (Kind::StringValue, 0, value.as_str()),
            Some(other) => {
                let id = identities.iter().position(|known| *known == other).unwrap_or_else(|| {
                    identities.push(other);
                    identities.len() - 1
                });
                (Kind::Identity, id as i128, "")
            }
        };
        Term {
            value: Value { number, text: Text::borrow(text), kind },
            op: Text::borrow(if index == 0 { op } else { link }),
        }
    }).collect();
    let mut output = MaybeUninit::uninit();
    let mut value = unsafe {
        hl_evaluate(terms.as_ptr(), terms.len(), output.as_mut_ptr());
        output.assume_init()
    };
    let known = match value.kind {
        Kind::Boolean => Some(Known::Bool(value.number != 0)),
        Kind::Whole => Some(Known::Whole(value.number)),
        Kind::StringValue => Some(Known::Text(value.text.copy())),
        Kind::Unknown => None,
        Kind::Identity => unreachable!("identity is only a comparison operand"),
    };
    unsafe { hl_fold_drop(&mut value) }
    known
}

pub(super) fn call<'e>(symbol: &str, values: impl Iterator<Item = &'e Expr>, reflected: bool) -> Option<Known> {
    if !symbol.starts_with("Text_") { return None; }
    let terms: Vec<_> = values.map(|expr| ("", constant(expr))).collect();
    if symbol == "Text_add" {
        if reflected && terms.len() != 2 { return None; }
        if terms.is_empty() { return Some(Known::Text(String::new())); }
    }
    evaluate(symbol, &terms)
}

pub(super) fn expression(expr: &Expr, type_name: impl Fn(Type) -> String) -> Option<Known> {
    let term = |value: &Expr| ("", constant(value));
    match &expr.kind {
        ExprKind::Compare { first, links, .. } => {
            let mut terms = Vec::with_capacity(links.len() + 1);
            terms.push(term(first));
            terms.extend(links.iter().map(|(op, value)| (op.written(), constant(value))));
            evaluate("compare", &terms)
        }
        ExprKind::Logic { op, left, right } if expr.ty == Type::Bool =>
            evaluate(op.word(), &[term(left), term(right)]),
        ExprKind::Not(inner) => evaluate("not", &[term(inner)]),
        ExprKind::Negate(inner) => evaluate("-", &[term(inner)]),
        ExprKind::Binary { op, left, right } => evaluate(op.written(), &[term(left), term(right)]),
        ExprKind::Format(pieces) => {
            let terms: Vec<_> = pieces.iter().map(|piece| {
                let value = match piece {
                    Piece::Letters(text) => Some(Known::Text(text.clone())),
                    Piece::Value(value) => match constant(value) {
                        Some(Known::Type(ty)) => Some(Known::Text(type_name(ty))),
                        other => other,
                    },
                };
                ("", value)
            }).collect();
            evaluate("format", &terms)
        }
        _ => None,
    }
}

#[cfg(test)]
mod tests {
    use super::{Known, Type, evaluate};
    use crate::check::known::{known, text_call};

    #[test]
    fn constant_bits_match_for_each_integer_width() {
        use crate::check::known::{Whole, signed};
        for bits in [8, 16, 32, 64, 128] {
            let top = 1_u128 << (bits - 1);
            for sign in [false, true] {
                for value in [0, 1, top - 1, top, top + 1, top | (top - 1)] {
                    signed(value, Whole { bits, signed: sign });
                }
            }
        }
    }

    #[test]
    fn folding_comparisons_matches_the_reference() {
        use crate::ast::Comparison::*;
        use crate::check::known::reference;
        let values = [
            Known::Bool(false), Known::Bool(true), Known::Whole(i128::MIN), Known::Whole(0),
            Known::Whole(i128::MAX), Known::Text("".into()), Known::Text("a\0b".into()),
            Known::Text("a".into()), Known::Text("ž".into()), Known::Type(Type::Text),
            Known::Type(Type::Bool), Known::List(vec![Known::Whole(0)]), Known::Option(None),
        ];
        for op in [Equal, NotEqual, Less, LessEqual, Greater, GreaterEqual] {
            for left in &values {
                for right in &values {
                    let terms = [("", Some(left.clone())), (op.written(), Some(right.clone()))];
                    let expected = reference::compared(op, left, right).map(Known::Bool);
                    assert!(evaluate("compare", &terms) == expected, "different result for {op:?}");
                }
            }
        }
    }

    fn integer(op: &str, values: &[i128]) -> Option<i128> {
        let terms: Vec<_> = values.iter().map(|&n| ("", Some(Known::Whole(n)))).collect();
        evaluate(op, &terms).map(|result| {
            let Known::Whole(n) = result else { panic!("expected an integer") };
            n
        })
    }

    #[test]
    fn folding_keeps_signed_boundaries_and_declines_overflow() {
        let numbers = [
            i128::MIN, i128::MIN + 1, i128::MIN / 2, -(1 << 64), -7, -3, -2, -1,
            0, 1, 2, 3, 7, 1 << 64, i128::MAX / 2, i128::MAX - 1, i128::MAX,
        ];
        for a in numbers {
            assert_eq!(integer("-", &[a]), a.checked_neg());
            for b in numbers {
                assert_eq!(integer("+", &[a, b]), a.checked_add(b), "{a} + {b}");
                assert_eq!(integer("-", &[a, b]), a.checked_sub(b), "{a} - {b}");
                assert_eq!(integer("*", &[a, b]), a.checked_mul(b), "{a} * {b}");
                assert_eq!(integer("/", &[a, b]), None);
            }
        }
    }

    #[test]
    fn folding_stops_at_a_decisive_operand() {
        for a in [None, Some(true), Some(false)] {
            for b in [None, Some(true), Some(false)] {
                let terms = [("", a.map(Known::Bool)), ("", b.map(Known::Bool))];
                for (op, expected) in [
                    ("and", a.and_then(|v| if v { b } else { Some(false) })),
                    ("or", a.and_then(|v| if v { Some(true) } else { b })),
                    ("xor", a.zip(b).map(|(x, y)| x != y)),
                ] {
                    assert!(evaluate(op, &terms) == expected.map(Known::Bool));
                }
            }
        }
        let one = Some(Known::Whole(1));
        let two = Some(Known::Whole(2));
        let chain = [("", one.clone()), (">", two.clone()), ("<", None)];
        assert!(evaluate("compare", &chain) == Some(Known::Bool(false)));
        assert!(evaluate("compare", &[("", one), ("<", two), ("<", None)]).is_none());
    }

    #[test]
    fn folding_text_matches_unicode_and_embedded_zeros() {
        for input in ["", "abc", "\0a\0", "é🦀ž", "\t\n \r", "\u{85}name\u{a0}", "\u{200b}x\u{feff}"] {
            let text = known(Known::Text(input.to_owned()), Type::Text);
            for symbol in ["Text_count", "Text_size", "Text_is_empty", "Text_trim"] {
                assert!(text_call(symbol, [&text].into_iter(), Type::Text).is_some());
            }
            for other in ["", "a", "\0", "é", "ž"] {
                let part = known(Known::Text(other.to_owned()), Type::Text);
                for symbol in ["Text_add", "Text_contains", "Text_starts_with", "Text_ends_with"] {
                    assert!(text_call(symbol, [&text, &part].into_iter(), Type::Text).is_some());
                }
            }
        }
        for space in (0..=0x3000).filter_map(char::from_u32).filter(|c| c.is_whitespace()) {
            let text = known(Known::Text(format!("{space}x{space}")), Type::Text);
            assert!(text_call("Text_trim", [&text].into_iter(), Type::Text).is_some());
        }
    }

    #[test]
    fn folding_formats_wide_integers_and_boolean_values() {
        for n in [i128::MIN, -1, 0, i128::MAX] {
            let terms = [
                ("", Some(Known::Text("x=".into()))),
                ("", Some(Known::Whole(n))),
                ("", Some(Known::Bool(true))),
            ];
            assert!(evaluate("format", &terms) == Some(Known::Text(format!("x={n}true"))));
        }
    }
}

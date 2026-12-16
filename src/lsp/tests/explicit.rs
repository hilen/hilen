//! Explicit code reads like the code it came from: each word gets the
//! color, the hover and the jump of its role.

use super::{index, marked};
use crate::lsp::index::Role;

const EXPLICIT: &str = r#"struct Point {
    x: F64
    y: F64
}

enum Ip {
    V4
    V6
}

impl Point {
    fn length(self: Point) -> F64 {
        return sqrt(self.x^2.0 + self.y^2.0)
    }

    fn shift(mut self: Point, a: F64) -> Void {
        self.x += a
    }
}

const TAU: F64 = 2.0 * PI

fn double(a: F64) -> F64 {
    return 2.0 * a
}

fn main() -> Void {
    let p: Point = Point { x: 3.0 y: 4.0 }
    let half: F64 -> F64 = fn(a: F64) -> F64 { return a / 2.0 }
    print(half(p.length()))
    for i: I64 = 1..2 {
        print(i)
    }
}

test fn adds() -> Void {
    expect(double(2.0) == 4.0)
}
"#;

#[test]
fn each_word_of_explicit_code_has_its_role() {
    let index = index(EXPLICIT);
    let all: Vec<(&str, Role)> = index
        .marks
        .iter()
        .map(|(range, role)| (&EXPLICIT[range.clone()], *role))
        .collect();
    assert_eq!(
        marked(&index, EXPLICIT, Role::Keyword),
        [
            "struct", "enum", "impl", "fn", "self", "self", "self", "fn", "mut", "self", "self",
            "const", "fn", "fn", "let", "let", "fn", "test", "fn"
        ],
        "{all:?}"
    );
    assert_eq!(
        marked(&index, EXPLICIT, Role::Variable),
        ["p", "half", "half", "p", "i", "i"],
        "{all:?}"
    );
    assert_eq!(
        marked(&index, EXPLICIT, Role::Field),
        ["x", "y", "x", "y", "x", "x", "y"],
        "{all:?}"
    );
    assert!(all.contains(&("I64", Role::Type)), "{all:?}");
}

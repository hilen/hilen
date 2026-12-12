//! Explicit code reads like the code it came from: each word gets the
//! color, the hover and the jump of its role.

use super::{index, marked};
use crate::lsp::index::Role;

const EXPLICIT: &str = r#"struct Point {
    x: R
    y: R
}

enum Ip {
    V4
    V6
}

impl Point {
    fn length(self: Point) -> R {
        return sqrt(self.x^2.0 + self.y^2.0)
    }

    fn shift(mut self: Point, a: R) -> Void {
        self.x += a
    }
}

const TAU: R = 2.0 * PI

fn double(a: R) -> R {
    return 2.0 * a
}

fn main() -> Void {
    let p: Point = Point { x: 3.0 y: 4.0 }
    let half: R -> R = fn(a: R) -> R { return a / 2.0 }
    print(half(p.length()))
    for i: Z = 1..2 {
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
    assert!(all.contains(&("Z", Role::Type)), "{all:?}");
}

//! `+=` and `++` in the index of a file.

use super::{Symbol, alone, index};

/// Both are statements like a `=`, so a body that ends with one gives
/// nothing.
#[test]
fn a_new_value_from_the_old_one_gives_nothing() {
    let source = "tick F64 {
    total = a
    total++
}
add F64 {
    total = a
    total += 2
}
next F64 {
    total = a
    total++
    total
}
";
    let index = index(source);
    let describe = |name: &str| {
        let symbol = Symbol::Function(name.to_string());
        alone(&index).describe(&symbol, source).unwrap()
    };
    assert_eq!(describe("tick"), "tick F64");
    assert_eq!(describe("add"), "add F64");
    assert_eq!(describe("next"), "next F64 -> F64");
}

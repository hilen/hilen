//! Arrays and dictionaries as the server reads them: their types, an
//! element by `[ ]`, their methods, and the name of `for .. in`.

use super::{alone, byte, full, index, known, labels, local, marked, symbol};
use crate::lsp::index::{Role, Symbol};

const LISTS: &str = "total [F64] {
    sum = 0
    for x in a {
        sum += x
    }
    sum
}

main {
    xs: [F64] = [3 1 4]
    first = xs[0]
    bits: [F64: Bool] = [1: true]
    found = bits.get(1)
    n = xs.count
    ys = [xs xs]
}
";

#[test]
fn a_list_has_its_type_and_its_elements_have_theirs() {
    let index = full(LISTS);
    let known = known(&index);
    let describe = |symbol: &Symbol| known.describe(symbol, LISTS).unwrap();
    assert_eq!(symbol(&index, LISTS, "x in", 0), local(0, "x"));
    assert_eq!(describe(&local(0, "x")), "x: F64");
    assert_eq!(describe(&local(1, "xs")), "xs: [F64]");
    assert_eq!(describe(&local(1, "first")), "first: F64");
    assert_eq!(describe(&local(1, "bits")), "bits: [F64: Bool]");
    assert_eq!(describe(&local(1, "found")), "found: Bool?");
    assert_eq!(describe(&local(1, "n")), "n: I64");
    assert_eq!(describe(&local(1, "ys")), "ys: [[F64]]");
    let total = Symbol::Function("total".to_string());
    assert_eq!(describe(&total), "total [F64] -> F64");
    assert_eq!(marked(&index, LISTS, Role::Control), ["for", "in"]);
}

#[test]
fn a_dot_behind_a_list_offers_its_methods() {
    let index = full(LISTS);
    let offers = known(&index).offers(byte(LISTS, "xs.count", 0) + 3, LISTS);
    assert_eq!(
        labels(&offers),
        [
            "set",
            "count",
            "is_empty",
            "append",
            "sorted",
            "reversed",
            "first",
            "last",
            "remove",
            "insert",
            "pop",
            "reserve",
            "shrink_to_fit",
            "contains",
            "index_of",
            "slice",
            "map",
            "filter",
            "sorted_by",
            "find",
            "any",
            "all",
            "fold",
            "join"
        ]
    );
    let offers = known(&index).offers(byte(LISTS, "bits.get", 0) + 5, LISTS);
    assert_eq!(
        labels(&offers),
        ["count", "is_empty", "keys", "contains", "get", "remove"]
    );
}

/// The long names of lists: a type like `Array<F64>` is `[F64]`, and a value
/// made by `Array.new` or `Dictionary.new` has the type of its first value,
/// or its first key and value.
const LONG: &str = "main {
    xs: Array<F64> = Array.empty()
    first = xs[0]
    ys = Array.new(1.5, 2.5)
    ages = Dictionary.new(\"ann\": 30.5)
    age = ages[\"ann\"]
}
";

#[test]
fn a_list_with_its_long_names_has_its_type() {
    let index = index(LONG);
    let known = alone(&index);
    let describe = |name: &str| known.describe(&local(0, name), LONG).unwrap();
    assert_eq!(describe("xs"), "xs: [F64]");
    assert_eq!(describe("first"), "first: F64");
    assert_eq!(describe("ys"), "ys: [F64]");
    assert_eq!(describe("ages"), "ages: [Text: F64]");
    assert_eq!(describe("age"), "age: F64");
    let types = marked(&index, LONG, Role::Type);
    assert_eq!(
        types
            .iter()
            .filter(|name| **name == "Array" || **name == "Dictionary")
            .count(),
        4
    );
    assert_eq!(
        marked(&index, LONG, Role::Function)
            .iter()
            .filter(|name| **name == "new" || **name == "empty")
            .count(),
        3
    );
}

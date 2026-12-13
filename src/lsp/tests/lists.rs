//! Arrays and dictionaries as the server reads them: their types, an
//! element by `[ ]`, the built in methods, and the name of `for .. in`.

use super::{alone, byte, index, labels, local, marked, symbol};
use crate::lsp::index::{Role, Symbol};

const LISTS: &str = "total [R] {
    sum = 0
    for x in a {
        sum += x
    }
    sum
}

main {
    xs: [R] = [3 1 4]
    first = xs[0]
    bits: [R: Bool] = [1: true]
    found = bits.get(1)
    n = xs.count
    ys = [xs xs]
}
";

#[test]
fn a_list_has_its_type_and_its_elements_have_theirs() {
    let index = index(LISTS);
    let known = alone(&index);
    let describe = |symbol: &Symbol| known.describe(symbol, LISTS).unwrap();
    assert_eq!(symbol(&index, LISTS, "x in", 0), local(0, "x"));
    assert_eq!(describe(&local(0, "x")), "x: R");
    assert_eq!(describe(&local(1, "xs")), "xs: [R]");
    assert_eq!(describe(&local(1, "first")), "first: R");
    assert_eq!(describe(&local(1, "bits")), "bits: [R: Bool]");
    assert_eq!(describe(&local(1, "found")), "found: Bool?");
    assert_eq!(describe(&local(1, "n")), "n: Z");
    assert_eq!(describe(&local(1, "ys")), "ys: [[R]]");
    let total = Symbol::Function("total".to_string());
    assert_eq!(describe(&total), "total [R] -> R");
    assert_eq!(marked(&index, LISTS, Role::Control), ["for", "in"]);
}

#[test]
fn a_dot_behind_a_list_offers_its_methods() {
    let index = index(LISTS);
    let offers = alone(&index).offers(byte(LISTS, "xs.count", 0) + 3, LISTS);
    assert_eq!(
        labels(&offers),
        [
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
    let offers = alone(&index).offers(byte(LISTS, "bits.get", 0) + 5, LISTS);
    assert_eq!(
        labels(&offers),
        ["count", "is_empty", "keys", "contains", "get", "remove"]
    );
}

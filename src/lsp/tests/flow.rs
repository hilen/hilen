//! The loops and the words of logic as the server reads them: their
//! colors, the counter of a `for`, and the `Bool` a comparison gives.

use super::{alone, index, local, marked, symbol};
use crate::lsp::index::{Role, Symbol};

const LOOPS: &str = "count(n: F64, stop: Bool) {
    total = 0
    for i = 1..n {
        if i > 3 and not stop or false {
            break
        }
        total += i
    }
    while total < 100 {
        total = total * 2
        continue
    }
    total
}

positive F64 = a > 0

spin F64 {
    x = 0
    while x < a {
        x += 1
        x
    }
}
";

#[test]
fn the_words_of_loops_and_logic_get_their_colors() {
    let index = index(LOOPS);
    assert_eq!(
        marked(&index, LOOPS, Role::Control),
        ["for", "if", "break", "while", "continue", "while"]
    );
    assert_eq!(
        marked(&index, LOOPS, Role::Keyword),
        ["and", "not", "or", "false"]
    );
    assert_eq!(
        marked(&index, LOOPS, Role::Type),
        ["F64", "Bool", "F64", "F64"]
    );
}

#[test]
fn the_counter_of_a_for_is_a_number_of_its_function() {
    let index = index(LOOPS);
    let counter = symbol(&index, LOOPS, "i = 1", 0);
    assert_eq!(counter, local(0, "i"));
    assert_eq!(symbol(&index, LOOPS, "i > 3", 0), counter);
    assert_eq!(alone(&index).describe(&counter, LOOPS).unwrap(), "i: I64");
    // The `n` in front of the `{` of the loop is a name, not the start of
    // a struct value.
    assert_eq!(symbol(&index, LOOPS, "n {", 0), local(0, "n"));
}

#[test]
fn a_comparison_gives_a_bool_and_a_loop_gives_nothing() {
    let index = index(LOOPS);
    let describe = |name: &str| {
        let function = Symbol::Function(name.to_string());
        alone(&index).describe(&function, LOOPS).unwrap()
    };
    assert_eq!(describe("count"), "count(n: F64, stop: Bool) -> I64");
    assert_eq!(describe("positive"), "positive F64 -> Bool");
    // The value the block of a loop ends with is no value of the function.
    assert_eq!(describe("spin"), "spin F64");
}

//! A guard, `name = value else { .. }`, unwraps an `Option` or a `Result`.
//! Its `else` block leaves, or gives the value itself.

use std::fs::read_to_string;

use super::{build, error, freed};

#[test]
fn a_guard_unwraps_or_runs_its_else() {
    let source = r#"half R -> Result<R> = if a >= 0 { Ok(a / 2) } else { Err("{a} is below 0") }

first_big(xs: [Z], limit: Z) -> Z {
    found = xs.find(a > limit) else { return -1 }
    found * 10
}

main {
    prices = ["apple": 3 "pear": 5]
    total = 0
    for name in ["apple" "plum" "pear"] {
        price = prices.get(name) else { continue }
        total += price
    }
    print(total)
    count: Z = prices.get("plum") else { 0 }
    print(count)
    known = prices.get("pear") else { 0 }
    print(known)
    print(first_big([3 8 15], 5))
    print(first_big([3], 5))
    best = 0
    best = prices.get("apple") else { 1 }
    print(best)
    halved = half(9) else { 0 }
    print(halved)
    failed = half(-1) else { -1 }
    print(failed)
    names = ["ann" "john"]
    while true {
        name = names.pop() else { break }
        print(name)
    }
    print("after")
}
"#;
    assert_eq!(
        freed(source),
        "8\n0\n5\n80\n-1\n3\n4.5\n-1\njohn\nann\nafter\n"
    );
}

#[test]
fn a_guard_needs_an_option_or_a_result_and_an_else_that_fits() {
    assert_eq!(
        error("main {\n    x = 5 else { 0 }\n}\n"),
        "main.math:2:9: an `else` behind a value unwraps an `Option` or a `Result`, but this is a `Z`"
    );
    assert_eq!(
        error("main {\n    x = [1: 2].get(1) else { print(1) }\n}\n"),
        "main.math:2:30: this `else` leaves with `return`, `break`, `continue` or `exit`, or it gives a `Z`"
    );
    assert_eq!(
        error("main {\n    x = [1: 2].get(1) else { \"no\" }\n}\n"),
        "main.math:2:30: this `else` gives a `Text`, but the value in front of it holds a `Z`"
    );
    assert_eq!(
        error("main {\n    x = make_folder(\"a\") else { return }\n}\n"),
        "main.math:2:9: a bare `Result` holds no value, so an `else` behind it has nothing to give"
    );
}

/// A guard on a local or a field of one reads it where it is, with no
/// copy, and leaves it as it was.
#[test]
fn a_guard_on_a_local_or_a_field_reads_it_with_no_copy() {
    let source = r#"Box {
    size: Z?
}

main {
    count: Z? = Some(3)
    first = count else { 0 }
    print(first)
    again = count else { -1 }
    print(again)
    box = Box { size: None }
    size = box.size else { 7 }
    print(size)
}
"#;
    let (dir, output) = build(source);
    assert!(
        output.status.success(),
        "{}",
        String::from_utf8_lossy(&output.stderr)
    );
    let c = read_to_string(dir.path().join("target/.c/main/main.c")).unwrap();
    assert!(!c.contains(" value = "), "{c}");
    assert_eq!(freed(source), "3\n3\n7\n");
}

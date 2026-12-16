//! Functions as values in the index of a file: a type with `->`, a call
//! of a local that holds a function, and the methods of an array.

use super::{Role, Symbol, alone, full, index, known, local, marked, symbol};

const VALUES: &str = "double F64 -> F64 = 2 * a

apply(f: F64 -> F64, x: F64) = f(x)

pick(test: (F64, I64) -> Bool) -> F64 -> F64 {
    step = 1
    a + step
}

main {
    half: F64 -> F64 = a / 2
    y = half(5)
    xs = [3 1 4]
    big = xs.filter(a > 2)
    top = xs.first
    sum = xs.fold(0.5, a + b)
    chance = random
}
";

/// `main` is the 4th function, after `double`, `apply` and `pick`.
const MAIN: usize = 3;

#[test]
fn a_function_type_is_read_in_a_head_and_in_a_body() {
    let index = index(VALUES);
    let known = alone(&index);
    let describe = |symbol: &Symbol| known.describe(symbol, VALUES).unwrap();
    let function = |name: &str| Symbol::Function(name.to_string());
    // The `->` behind the type of 1 value starts what the function gives.
    assert_eq!(describe(&function("double")), "double F64 -> F64");
    assert_eq!(describe(&local(0, "a")), "a: F64");
    assert_eq!(describe(&local(1, "f")), "f: F64 -> F64");
    assert_eq!(
        describe(&function("apply")),
        "apply(f: F64 -> F64, x: F64) -> F64"
    );
    assert_eq!(describe(&local(2, "test")), "test: (F64, I64) -> Bool");
    assert_eq!(
        describe(&function("pick")),
        "pick(test: (F64, I64) -> Bool) -> F64 -> F64"
    );
    assert_eq!(describe(&local(MAIN, "half")), "half: F64 -> F64");
    // A call of a local that holds a function gives what the function gives.
    assert_eq!(describe(&local(MAIN, "y")), "y: F64");
}

#[test]
fn a_method_of_an_array_says_what_it_gives() {
    let index = full(VALUES);
    let known = known(&index);
    let describe = |name: &str| known.describe(&local(MAIN, name), VALUES).unwrap();
    assert_eq!(describe("xs"), "xs: [I64]");
    assert_eq!(describe("big"), "big: [I64]");
    assert_eq!(describe("top"), "top: I64?");
    // `fold` gives a value of the type it starts with.
    assert_eq!(describe("sum"), "sum: F64");
    assert_eq!(describe("chance"), "chance: F64");
}

#[test]
fn the_values_of_a_function_in_place_have_the_color_of_a_parameter() {
    let index = index(VALUES);
    assert_eq!(
        marked(&index, VALUES, Role::Parameter),
        ["a", "f", "x", "f", "x", "test", "a", "a", "a", "a", "b"]
    );
}

#[test]
fn the_functions_of_time_have_heads_and_types() {
    let source = "main {\n    start = clock\n    sleep(0.5).join\n    today = now\n    christmas = time(2026, 12, 24, 18, 0, 0)\n}\n";
    let index = full(source);
    let known = known(&index);
    let describe = |symbol: &Symbol| known.describe(symbol, source).unwrap();
    let function = |name: &str| Symbol::Function(name.to_string());
    // `clock` and `sleep` are functions of `time.hl`, `now` and `time` built in.
    assert_eq!(
        describe(&symbol(&index, source, "clock", 0)),
        "clock -> F64"
    );
    assert_eq!(
        describe(&symbol(&index, source, "sleep", 0)),
        "sleep(seconds: F64)"
    );
    assert_eq!(describe(&function("now")), "now -> Time");
    assert_eq!(
        describe(&function("time")),
        "time(year: I64, month: I64, day: I64, hour: I64, minute: I64, second: I64) -> Time"
    );
    assert_eq!(describe(&local(0, "start")), "start: F64");
    assert_eq!(describe(&local(0, "today")), "today: Time");
    assert_eq!(describe(&local(0, "christmas")), "christmas: Time");
}

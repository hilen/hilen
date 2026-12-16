//! A `test` block, and the built in functions of tests and of the system,
//! as the server reads them.

use super::{byte, full, known, labels, local, marked};
use crate::lsp::index::{Role, Symbol};

const TESTED: &str = r#"double F64 = 2 * a

test doubles {
    line = read_line
    home = env("HOME")
    all = read_input
    expect(double(2) == 4)
    eprint(all)
}
"#;

#[test]
fn a_test_is_read_like_a_function_that_no_call_reaches() {
    let index = full(TESTED);
    let known = known(&index);
    // The test is the 2nd function of the text.
    let describe = |symbol: &Symbol| known.describe(symbol, TESTED).unwrap();
    assert_eq!(describe(&local(1, "line")), "line: Text?");
    assert_eq!(describe(&local(1, "home")), "home: Text?");
    assert_eq!(describe(&local(1, "all")), "all: Text");
    let built_in = |name: &str| describe(&Symbol::Function(name.to_string()));
    assert_eq!(built_in("expect"), "fn expect(a: Bool) -> Void");
    assert_eq!(built_in("eprint"), "fn eprint<T>(a: T) -> Void");
    assert_eq!(built_in("env"), "env(name: Text) -> Text?");
    assert_eq!(built_in("read_line"), "read_line -> Text?");
    assert_eq!(built_in("read_input"), "read_input -> Text");
    assert_eq!(marked(&index, TESTED, Role::Keyword), ["test"]);
    assert_eq!(
        marked(&index, TESTED, Role::Function),
        [
            "double",
            "doubles",
            "read_line",
            "env",
            "read_input",
            "expect",
            "double",
            "eprint"
        ]
    );
    // Inside the test its locals are offered, and the test itself nowhere.
    let offers = known.offers(byte(TESTED, "eprint", 0), TESTED);
    let offered = labels(&offers);
    assert!(offered.contains(&"line") && offered.contains(&"double"));
    assert!(!offered.contains(&"doubles"));
}

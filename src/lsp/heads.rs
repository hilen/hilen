//! The built in functions, as an editor shows them: the head of each as a
//! line of code.

use crate::{
    ast::EXPECT,
    check::{EPRINT, PRINT, REFUSE},
};

/// The head of `print` as a line of code. It takes a number or a struct,
/// so its 1 value is a `T`.
const PRINT_HEADER: &str = "fn print<T>(a: T) -> Void";
/// The heads of `eprint`, which takes what `print` takes, and of `expect`.
const EPRINT_HEADER: &str = "fn eprint<T>(a: T) -> Void";
const EXPECT_HEADER: &str = "fn expect(a: Bool) -> Void";
/// The head of `refuse`, which stops the build with its text.
const REFUSE_HEADER: &str = "fn refuse(a: Text) -> Void";

/// Every built in function, by its name, with its head as a line of code.
pub fn built_in_heads() -> Vec<(&'static str, String)> {
    vec![
        (PRINT, PRINT_HEADER.to_string()),
        (EPRINT, EPRINT_HEADER.to_string()),
        (EXPECT, EXPECT_HEADER.to_string()),
        (REFUSE, REFUSE_HEADER.to_string()),
    ]
}

/// The head of the built in function `name`, None for any other name.
pub fn built_in_head(name: &str) -> Option<String> {
    built_in_heads()
        .into_iter()
        .find(|(known, _)| *known == name)
        .map(|(_, head)| head)
}

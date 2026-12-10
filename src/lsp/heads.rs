//! The built in functions that are no methods, as an editor shows them:
//! the head of each as a line of code, and what each gives as the tokens
//! write a type.

use super::index::Ty;
use crate::{
    ast::{EXPECT, OPTION, RESULT, TEXT, TIME},
    builtins::{FileOp, Gives, SystemGives, SystemOp, TimeOp},
    check::{EPRINT, PRINT, RANDOM, REFUSE, SEED},
    number::name_of,
    typed::{TextOp, Type},
};

/// The head of `print` as a line of code. It takes a number or a struct,
/// so its 1 value is a `T`.
const PRINT_HEADER: &str = "print T";
/// The heads of `random` and `seed` as lines of code.
const RANDOM_HEADER: &str = "random -> R";
const SEED_HEADER: &str = "seed Z";
/// The heads of `eprint`, which takes what `print` takes, and of `expect`.
const EPRINT_HEADER: &str = "eprint T";
const EXPECT_HEADER: &str = "expect Bool";
/// The head of `refuse`, which stops the build with its text.
const REFUSE_HEADER: &str = "refuse Text";
/// The head of `letter`, which gives the text of the letter with a number.
const LETTER_HEADER: &str = "letter(code: Z) -> Text";

/// Every built in function that is no method, by its name, with its head
/// as a line of code.
pub fn built_in_heads() -> Vec<(&'static str, String)> {
    let mut heads = vec![
        (PRINT, PRINT_HEADER.to_string()),
        (EPRINT, EPRINT_HEADER.to_string()),
        (EXPECT, EXPECT_HEADER.to_string()),
        (REFUSE, REFUSE_HEADER.to_string()),
    ];
    heads.extend(FileOp::ALL.map(|op| (op.name(), file_header(op))));
    heads.push((RANDOM, RANDOM_HEADER.to_string()));
    heads.push((SEED, SEED_HEADER.to_string()));
    heads.extend(TimeOp::ALL.map(|op| (op.name(), time_header(op))));
    heads.extend(SystemOp::ALL.map(|op| (op.name(), system_header(op))));
    heads.push((TextOp::Letter.name(), LETTER_HEADER.to_string()));
    heads
}

/// The head of the built in function `name`, None for any other name.
pub fn built_in_head(name: &str) -> Option<String> {
    built_in_heads()
        .into_iter()
        .find(|(known, _)| *known == name)
        .map(|(_, head)| head)
}

/// What a file function gives, as the tokens write a type.
pub fn file_gives(op: FileOp) -> Ty {
    let result = |of: Ty| Ty::Of(RESULT.to_string(), Box::new(of));
    match op.gives() {
        Gives::Bool => Ty::Bool,
        Gives::Done => Ty::Struct(RESULT.to_string()),
        Gives::Text => result(Ty::Text),
        Gives::Texts => result(Ty::Array(Box::new(Ty::Text))),
    }
}

/// The head of a file function as a line of code, like
/// `read_file(path: Text) -> Result<Text>`.
fn file_header(op: FileOp) -> String {
    let params: Vec<String> = op
        .params()
        .iter()
        .map(|name| format!("{name}: {TEXT}"))
        .collect();
    format!(
        "{}({}) -> {}",
        op.name(),
        params.join(", "),
        file_gives(op).written()
    )
}

/// What a function of time gives, as the tokens write a type. None for
/// `sleep`, which gives nothing.
pub fn time_gives(op: TimeOp) -> Option<Ty> {
    match op {
        TimeOp::Clock => Some(Ty::Real),
        TimeOp::Sleep => None,
        TimeOp::Now | TimeOp::Local => Some(Ty::Struct(TIME.to_string())),
    }
}

/// The head of a function of time as a line of code, like
/// `sleep(seconds: R)`.
fn time_header(op: TimeOp) -> String {
    let gives = time_gives(op).map_or_else(String::new, |ty| format!(" -> {}", ty.written()));
    if op.params().is_empty() {
        return format!("{}{gives}", op.name());
    }
    let takes = name_of(op.takes()).unwrap_or_default();
    let params: Vec<String> = op
        .params()
        .iter()
        .map(|name| format!("{name}: {takes}"))
        .collect();
    format!("{}({}){gives}", op.name(), params.join(", "))
}

/// What a function of the system gives, as the tokens write a type. None
/// for `exit`, which gives nothing.
pub fn system_gives(op: SystemOp) -> Option<Ty> {
    match op.gives() {
        SystemGives::Nothing => None,
        SystemGives::Text => Some(Ty::Text),
        SystemGives::MaybeText => Some(Ty::Of(OPTION.to_string(), Box::new(Ty::Text))),
        SystemGives::Texts => Some(Ty::Array(Box::new(Ty::Text))),
    }
}

/// The head of a function of the system as a line of code, like
/// `env(name: Text) -> Text?`.
fn system_header(op: SystemOp) -> String {
    let gives = system_gives(op).map_or_else(String::new, |ty| format!(" -> {}", ty.written()));
    if op.params().is_empty() {
        return format!("{}{gives}", op.name());
    }
    let takes = match op.takes() {
        Type::Text => TEXT.to_string(),
        ty => name_of(ty).unwrap_or_default(),
    };
    let params: Vec<String> = op
        .params()
        .iter()
        .map(|name| format!("{name}: {takes}"))
        .collect();
    format!("{}({}){gives}", op.name(), params.join(", "))
}

//! The standard library: Math code that is a part of every program. It
//! lives inside the compiler, so `math` needs no files next to it.

use crate::{
    ast::{HEAP, Program, WEAK},
    error::{Error, Origin, Unit},
    lexer::{Token, lex},
    parser::parse,
};

pub struct File {
    /// The name of the file, like `complex.math`.
    pub name: &'static str,
    pub text: &'static str,
    /// Made only in a build that calls it, so only that build links its C
    /// library.
    pub on_use: bool,
}

/// The files in the order the compiler reads them. A constant sees only
/// the constants above it, so a file that uses one comes after its file.
pub const FILES: [File; 9] = [
    File {
        name: "consts.math",
        text: include_str!("../std/consts.math"),
        on_use: false,
    },
    File {
        name: "functions.math",
        text: include_str!("../std/functions.math"),
        on_use: false,
    },
    File {
        name: "complex.math",
        text: include_str!("../std/complex.math"),
        on_use: false,
    },
    File {
        name: "option.math",
        text: include_str!("../std/option.math"),
        on_use: false,
    },
    File {
        name: "result.math",
        text: include_str!("../std/result.math"),
        on_use: false,
    },
    File {
        name: "heap.math",
        text: include_str!("../std/heap.math"),
        on_use: false,
    },
    File {
        name: "time.math",
        text: include_str!("../std/time.math"),
        on_use: false,
    },
    File {
        name: "sqlite.math",
        text: include_str!("../std/sqlite.math"),
        on_use: true,
    },
    File {
        name: "json.math",
        text: include_str!("../std/json.math"),
        on_use: false,
    },
];

/// Reads the standard library into `program`.
pub fn standard(program: &mut Program) -> Result<(), Error> {
    for (index, file) in FILES.iter().enumerate() {
        parse(file.text, lex(file.text, Origin::Library(index))?, program)?;
    }
    // `Heap` and `Weak` are built in types, their file only says what they
    // are and holds their functions.
    program
        .structs
        .retain(|item| !(item.pos.origin.unit() == Unit::Std && is_heap_type(&item.name)));
    Ok(())
}

/// The name of `Heap` or `Weak`, which the compiler knows by it.
pub fn is_heap_type(name: &str) -> bool {
    name == HEAP || name == WEAK
}

/// The standard library with the code of a program after it, as 1 program.
pub fn with(text: &str, tokens: Vec<Token>) -> Result<Program, Error> {
    let mut program = Program::default();
    standard(&mut program)?;
    parse(text, tokens, &mut program)?;
    Ok(program)
}

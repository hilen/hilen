//! The standard library: Math code that is a part of every program. It
//! lives inside the compiler, so `math` needs no files next to it.

use crate::{
    ast::Program,
    error::{Error, Origin},
    lexer::{Token, lex},
    parser::parse,
};

pub struct File {
    /// The name of the file, like `complex.math`.
    pub name: &'static str,
    pub text: &'static str,
}

/// The files in the order the compiler reads them. A constant sees only
/// the constants above it, so a file that uses one comes after its file.
pub const FILES: [File; 6] = [
    File {
        name: "consts.math",
        text: include_str!("../std/consts.math"),
    },
    File {
        name: "functions.math",
        text: include_str!("../std/functions.math"),
    },
    File {
        name: "complex.math",
        text: include_str!("../std/complex.math"),
    },
    File {
        name: "option.math",
        text: include_str!("../std/option.math"),
    },
    File {
        name: "result.math",
        text: include_str!("../std/result.math"),
    },
    File {
        name: "time.math",
        text: include_str!("../std/time.math"),
    },
];

/// Reads the standard library into `program`.
pub fn standard(program: &mut Program) -> Result<(), Error> {
    for (index, file) in FILES.iter().enumerate() {
        parse(lex(file.text, Origin::Library(index))?, program)?;
    }
    Ok(())
}

/// The standard library with the code of a program after it, as 1 program.
pub fn with(tokens: Vec<Token>) -> Result<Program, Error> {
    let mut program = Program::default();
    standard(&mut program)?;
    parse(tokens, &mut program)?;
    Ok(program)
}

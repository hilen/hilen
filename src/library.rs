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
pub const FILES: [File; 16] = [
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
        name: "text.math",
        text: include_str!("../std/text.math"),
        on_use: false,
    },
    File {
        name: "array.math",
        text: include_str!("../std/array.math"),
        on_use: false,
    },
    File {
        name: "dictionary.math",
        text: include_str!("../std/dictionary.math"),
        on_use: false,
    },
    File {
        name: "number.math",
        text: include_str!("../std/number.math"),
        on_use: false,
    },
    File {
        name: "random.math",
        text: include_str!("../std/random.math"),
        on_use: false,
    },
    File {
        name: "system.math",
        text: include_str!("../std/system.math"),
        on_use: false,
    },
    File {
        name: "file.math",
        text: include_str!("../std/file.math"),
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

/// A C file of the standard library.
pub struct CFile {
    pub name: &'static str,
    pub text: &'static str,
}

macro_rules! c_file {
    ($name:literal) => {
        CFile {
            name: $name,
            text: include_str!(concat!("../std/", $name)),
        }
    };
}

/// The header the C of every Math file includes, which includes the others.
pub const STD_HEADER: &str = "std.h";

/// The headers a program sees: `std.h` and the 14 it includes.
pub const HEADERS: [CFile; 15] = [
    c_file!("std.h"),
    c_file!("array.h"),
    c_file!("dictionary.h"),
    c_file!("file.h"),
    c_file!("function.h"),
    c_file!("heap.h"),
    c_file!("number.h"),
    c_file!("option.h"),
    c_file!("print.h"),
    c_file!("random.h"),
    c_file!("result.h"),
    c_file!("system.h"),
    c_file!("test.h"),
    c_file!("text.h"),
    c_file!("time.h"),
];

/// The header only the C of the standard library includes.
pub const MEMORY_HEADER: CFile = c_file!("memory.h");

pub const SOURCES: [CFile; 13] = [
    c_file!("array.c"),
    c_file!("dictionary.c"),
    c_file!("file.c"),
    c_file!("function.c"),
    c_file!("heap.c"),
    c_file!("memory.c"),
    c_file!("number.c"),
    c_file!("print.c"),
    c_file!("random.c"),
    c_file!("system.c"),
    c_file!("test.c"),
    c_file!("text.c"),
    c_file!("time.c"),
];

/// The C file of the standard library named `name`: a header like
/// `text.h` or its code like `text.c`.
pub fn c_file(name: &str) -> Option<&'static CFile> {
    HEADERS
        .iter()
        .chain([&MEMORY_HEADER])
        .chain(&SOURCES)
        .find(|file| file.name == name)
}

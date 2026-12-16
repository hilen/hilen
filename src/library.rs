//! The standard library: Hilen code that is a part of every program. It
//! lives inside the compiler, so `hilen` needs no files next to it.

use crate::{
    ast::{HEAP, Program, WEAK},
    error::{Error, Origin, Unit},
    lexer::{Token, lex},
    parser::parse,
};

pub struct File {
    /// The name of the file, like `complex.hl`.
    pub name: &'static str,
    pub text: &'static str,
    /// Made only in a build that calls it, so only that build links its C
    /// library.
    pub on_use: bool,
}

/// The files in the order the compiler reads them. A constant sees only
/// the constants above it, so a file that uses one comes after its file.
pub const FILES: [File; 21] = [
    File {
        name: "consts.hl",
        text: include_str!("../std/consts.hl"),
        on_use: false,
    },
    File {
        name: "functions.hl",
        text: include_str!("../std/functions.hl"),
        on_use: false,
    },
    File {
        name: "complex.hl",
        text: include_str!("../std/complex.hl"),
        on_use: false,
    },
    File {
        name: "option.hl",
        text: include_str!("../std/option.hl"),
        on_use: false,
    },
    File {
        name: "result.hl",
        text: include_str!("../std/result.hl"),
        on_use: false,
    },
    File {
        name: "heap.hl",
        text: include_str!("../std/heap.hl"),
        on_use: false,
    },
    File {
        name: "time.hl",
        text: include_str!("../std/time.hl"),
        on_use: false,
    },
    File {
        name: "text.hl",
        text: include_str!("../std/text.hl"),
        on_use: false,
    },
    File {
        name: "array.hl",
        text: include_str!("../std/array.hl"),
        on_use: false,
    },
    File {
        name: "dictionary.hl",
        text: include_str!("../std/dictionary.hl"),
        on_use: false,
    },
    File {
        name: "number.hl",
        text: include_str!("../std/number.hl"),
        on_use: false,
    },
    File {
        name: "random.hl",
        text: include_str!("../std/random.hl"),
        on_use: false,
    },
    File {
        name: "system.hl",
        text: include_str!("../std/system.hl"),
        on_use: false,
    },
    File {
        name: "file.hl",
        text: include_str!("../std/file.hl"),
        on_use: false,
    },
    File {
        name: "sqlite.hl",
        text: include_str!("../std/sqlite.hl"),
        on_use: true,
    },
    File {
        name: "json.hl",
        text: include_str!("../std/json.hl"),
        on_use: false,
    },
    File {
        name: "toml.hl",
        text: include_str!("../std/toml.hl"),
        on_use: false,
    },
    File {
        name: "thread.hl",
        text: include_str!("../std/thread.hl"),
        on_use: false,
    },
    File {
        name: "cli.hl",
        text: include_str!("../std/cli.hl"),
        on_use: false,
    },
    File {
        name: "socket.hl",
        text: include_str!("../std/socket.hl"),
        on_use: false,
    },
    File {
        name: "net.hl",
        text: include_str!("../std/net.hl"),
        on_use: false,
    },
];

pub fn task_type(name: &str) -> bool {
    matches!(name, "Task" | "DetachedTask" | "Future")
}

pub fn shared_type(name: &str) -> bool {
    task_type(name)
        || matches!(
            name,
            "Thread" | "Mutex" | "MutexLock" | "MutexGuard" | "Channel" | "Atomic"
        )
}

pub fn element_lookup(symbol: &str) -> bool {
    matches!(
        symbol,
        "Array_first" | "Array_last" | "Array_find" | "Dictionary_get"
    )
}

pub fn shared_method(symbol: &str) -> bool {
    symbol
        .split_once('_')
        .is_some_and(|(name, _)| shared_type(name))
}

/// The header of the C of the Hilen file `name` of the standard library,
/// like `text.hl.h` for `text.hl`. `std.h` includes each one.
pub fn header_of(name: &str) -> String {
    format!("{name}.h")
}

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

/// The header the C of every Hilen file includes, which includes the others.
pub const STD_HEADER: &str = "std.h";

/// The folder next to the C of a program or a library that holds the
/// headers of the standard library.
pub const STD_FOLDER: &str = "std";

pub const HEADERS: [CFile; 19] = [
    c_file!("std.h"),
    c_file!("array.h"),
    c_file!("callbacks.h"),
    c_file!("dictionary.h"),
    c_file!("file.h"),
    c_file!("hilen_net.h"),
    c_file!("function.h"),
    c_file!("heap.h"),
    c_file!("number.h"),
    c_file!("option.h"),
    c_file!("print.h"),
    c_file!("process.h"),
    c_file!("random.h"),
    c_file!("result.h"),
    c_file!("system.h"),
    c_file!("test.h"),
    c_file!("text.h"),
    c_file!("time.h"),
    c_file!("thread.h"),
];

/// The header only the C of the standard library includes.
pub const MEMORY_HEADER: CFile = c_file!("memory.h");

pub const SOURCES: [CFile; 20] = [
    c_file!("array.c"),
    c_file!("callbacks.c"),
    c_file!("dictionary.c"),
    c_file!("file.c"),
    c_file!("net.c"),
    c_file!("readiness.c"),
    c_file!("function.c"),
    c_file!("heap.c"),
    c_file!("memory.c"),
    c_file!("number.c"),
    c_file!("print.c"),
    c_file!("process.c"),
    c_file!("random.c"),
    c_file!("shortest.c"),
    c_file!("system.c"),
    c_file!("test.c"),
    c_file!("text.c"),
    c_file!("time.c"),
    c_file!("thread.c"),
    c_file!("tasks.c"),
];

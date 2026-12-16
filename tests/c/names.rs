//! No name of C has a `_` at an end or 2 of them in a row, in the standard
//! library and in the C that hilen writes. Only words of C and of its
//! compilers have them.

use std::fs::read_to_string;

use super::{c_of_programs, code_only, std_files};

/// The words of C and of its compilers that the C uses and that have a
/// `_` at an end or 2 of them in a row. A builtin of the compiler starts
/// with `__builtin_`.
const WORDS_OF_C: &[&str] = &[
    "_Alignof",
    "_Atomic",
    "_DARWIN_C_SOURCE",
    "_DEFAULT_SOURCE",
    "_GNU_SOURCE",
    "__APPLE__",
    "__linux__",
    "_POSIX_C_SOURCE",
    "_SC_NPROCESSORS_ONLN",
    "_SC_PAGESIZE",
    "_XOPEN_SOURCE",
    "__aarch64__",
    "__asm__",
    "__x86_64__",
    "_Static_assert",
    "__attribute__",
    "__int128",
];

/// The names of a text of C with a `_` at an end or 2 of them in a row,
/// each with its line from 1.
fn broken_names(text: &str) -> Vec<(usize, String)> {
    let code = code_only(text);
    let mut found = Vec::new();
    for (at, line) in code.lines().enumerate() {
        // `##` pastes 2 words of a macro into 1 name, like `Class##_add`.
        let line = line.replace("##", "");
        let words = line.split(|letter: char| !(letter.is_alphanumeric() || letter == '_'));
        for word in words {
            let broken = word.starts_with('_') || word.ends_with('_') || word.contains("__");
            if broken && !WORDS_OF_C.contains(&word) && !word.starts_with("__builtin_") {
                found.push((at + 1, word.to_string()));
            }
        }
    }
    found
}

#[test]
fn a_name_with_a_broken_underscore_is_found() {
    let text = "Text hilen_fn_gm__hello(void);\nint64_t case_ = 0;\n// a__b\nprint(\"_x\");\n_Static_assert(1, \"\");\ndouble _0 = __builtin_inf();\ntype Class##_add(type a);\n";
    let found = [
        (1, "hilen_fn_gm__hello".to_string()),
        (2, "case_".to_string()),
        (6, "_0".to_string()),
    ];
    assert_eq!(broken_names(text), found);
}

#[test]
fn the_standard_library_has_no_broken_name() {
    let mut broken = Vec::new();
    for file in std_files() {
        for (line, name) in broken_names(&read_to_string(&file).unwrap()) {
            broken.push(format!("{}:{line}: {name}", file.display()));
        }
    }
    assert!(broken.is_empty(), "{}", broken.join("\n"));
}

#[test]
fn the_c_of_hilen_has_no_broken_name() {
    let mut broken = Vec::new();
    for (file, c) in c_of_programs(&["tests/sources", "examples", "benchmarks"]) {
        for (line, name) in broken_names(&c) {
            broken.push(format!("{}, line {line} of the C: {name}", file.display()));
        }
    }
    assert!(broken.is_empty(), "{}", broken.join("\n"));
}

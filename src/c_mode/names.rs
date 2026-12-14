//! The names of the C. A name of the source stays as it is where C lets
//! it, gets a `_` behind it where it is a word of C, and a number behind
//! that where another name has it already.

use std::collections::HashSet;

/// The words C keeps for itself. A name of the source that is one of them
/// gets a `_` behind it.
const KEYWORDS: &[&str] = &[
    "auto",
    "break",
    "case",
    "char",
    "const",
    "continue",
    "default",
    "do",
    "double",
    "else",
    "enum",
    "extern",
    "float",
    "for",
    "goto",
    "if",
    "inline",
    "int",
    "long",
    "register",
    "restrict",
    "return",
    "short",
    "signed",
    "sizeof",
    "static",
    "struct",
    "switch",
    "typedef",
    "union",
    "unsigned",
    "void",
    "volatile",
    "while",
    "bool",
    "true",
    "false",
    "NULL",
    "nullptr",
    "constexpr",
    "typeof",
    "typeof_unqual",
    "static_assert",
    "alignas",
    "alignof",
    "thread_local",
];

/// Names of the C library that a C compiler knows with no header. A
/// function of that name would meet the one of C, so it gets a `_` behind
/// it. A local can have such a name: it hides only a function the C of the
/// file does not call.
const LIBRARY: &[&str] = &[
    "main", "abs", "acos", "asin", "atan", "atan2", "cbrt", "ceil", "copysign", "cos", "cosh",
    "exp", "exp2", "fabs", "floor", "fmax", "fmin", "fmod", "hypot", "log", "log10", "log2", "pow",
    "round", "sin", "sinh", "sqrt", "tan", "tanh", "trunc", "free", "malloc", "calloc", "realloc",
    "exit", "printf", "puts", "strlen", "memcpy", "memset", "memcmp", "time", "clock", "random",
    "index", "remove", "rename", "read", "write", "signal",
];

#[derive(Clone, Default)]
pub(super) struct Names {
    taken: HashSet<String>,
}

impl Names {
    /// Keeps a name that something has already, like a C function.
    pub(super) fn keep(&mut self, name: &str) {
        self.taken.insert(name.to_string());
    }

    /// A new name from `base`, free of every name taken so far.
    pub(super) fn fresh(&mut self, base: &str) -> String {
        self.free(clean(base))
    }

    /// A new name from `base` with a `_` behind it, for a name a macro of
    /// C has.
    pub(super) fn fresh_apart(&mut self, base: &str) -> String {
        self.free(format!("{}_", clean(base)))
    }

    /// A new name of a local from `base`, which only C keywords keep from
    /// it.
    pub(super) fn local(&mut self, base: &str) -> String {
        self.free(clean_local(base))
    }

    /// Frees a name that nothing has any more.
    pub(super) fn give_up(&mut self, name: &str) {
        self.taken.remove(name);
    }

    fn free(&mut self, base: String) -> String {
        let mut name = base.clone();
        let mut number = 2;
        let gap = if base.ends_with('_') { "" } else { "_" };
        while self.taken.contains(&name) {
            name = format!("{base}{gap}{number}");
            number += 1;
        }
        self.taken.insert(name.clone());
        name
    }

    /// The name of the symbol `base` with no number behind it, for a
    /// function that another unit names the same way.
    pub(super) fn fixed(&mut self, base: &str) -> String {
        let name = linked_name(base).unwrap_or_else(|| clean(base));
        self.taken.insert(name.clone());
        name
    }
}

/// The starts of the symbols of Math functions, which no name of the C of
/// std or of a program has.
const SYMBOL_STARTS: [&str; 4] = ["math_fn_", "math_op_", "math_static_", "math_test"];

/// The C name of the symbol of a function that links with another unit, so
/// 2 symbols never share 1. Its start stays, each `.` is `__`, and a part
/// between 2 `.` that could meet another part that way, one with a `_` at
/// an end, a `__` inside or a digit first, is a `0` and the hex of its
/// bytes. None for a symbol of no Math function.
fn linked_name(symbol: &str) -> Option<String> {
    let (start, rest) = SYMBOL_STARTS
        .iter()
        .find_map(|start| Some((*start, symbol.strip_prefix(start)?)))?;
    if rest.is_empty() {
        return None;
    }
    let parts: Vec<String> = rest.split('.').map(part_name).collect();
    Some(format!("{start}{}", parts.join("__")))
}

fn part_name(part: &str) -> String {
    let plain = !part.starts_with('_')
        && !part.ends_with('_')
        && !part.contains("__")
        && !part.starts_with(|first: char| first.is_ascii_digit())
        && part.chars().all(|c| c.is_ascii_alphanumeric() || c == '_');
    if part.is_empty() || plain {
        return part.to_string();
    }
    let hex: String = part.bytes().map(|byte| format!("{byte:02x}")).collect();
    format!("0{hex}")
}

/// The classes of the standard library. Its C names a type by its class, and
/// a function of a class by the class, a `_` and the method.
const CLASSES: &[&str] = &[
    "Text",
    "Array",
    "Dictionary",
    "Heap",
    "Weak",
    "R",
    "F32",
    "Z",
    "N",
    "I8",
    "I16",
    "I32",
    "I128",
    "U8",
    "U16",
    "U32",
    "U128",
];

/// A name the C of the standard library can have. None of them ends with a
/// `_`, so a `_` behind such a name of a program keeps the 2 apart.
fn is_std(name: &str) -> bool {
    name.starts_with("math_")
        || CLASSES.iter().any(|class| {
            name.strip_prefix(class)
                .is_some_and(|rest| rest.is_empty() || rest.starts_with('_'))
        })
}

/// A name C takes: each character that is no letter, digit or `_` becomes a
/// `_`, and a word of C or a name of the C library gets a `_` behind it.
pub(super) fn clean(text: &str) -> String {
    let mut name = clean_local(text);
    if LIBRARY.contains(&name.as_str()) {
        name.push('_');
    }
    name
}

/// `clean` for a local, which can have the name of a function of the C
/// library.
fn clean_local(text: &str) -> String {
    let mut name = String::with_capacity(text.len());
    for letter in text.chars() {
        let kept = if letter.is_alphanumeric() || letter == '_' {
            letter
        } else {
            '_'
        };
        if kept == '_' && name.ends_with('_') {
            continue;
        }
        name.push(kept);
    }
    let mut name = name.trim_matches('_').to_string();
    if name.is_empty() {
        name.push_str("value");
    }
    if name.starts_with(|first: char| first.is_ascii_digit()) {
        name.insert(0, 'n');
    }
    if KEYWORDS.contains(&name.as_str()) || is_std(&name) {
        name.push('_');
    }
    name
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{
        cdecl::std_structs,
        library::{HEADERS, MEMORY_HEADER},
    };

    // The failure this prevents: `b_c` of the library `a` and `c` of the
    // library `a_b` were both `math_fn_a_b_c_`, and a program that used
    // both did not link.
    #[test]
    fn no_2_symbols_share_a_c_name() {
        assert_eq!(
            linked_name("math_fn_gm.hello").unwrap(),
            "math_fn_gm__hello"
        );
        assert_eq!(linked_name("math_fn_a.b_c").unwrap(), "math_fn_a__b_c");
        assert_eq!(linked_name("math_fn_a_b.c").unwrap(), "math_fn_a_b__c");
        assert_eq!(
            linked_name("math_op_Text.add.Text").unwrap(),
            "math_op_Text__add__Text"
        );
        assert_eq!(
            linked_name("math_fn_Array..Z.count").unwrap(),
            "math_fn_Array____Z__count"
        );
        // A test is no function of the C of std, like `math_test_pick`.
        assert_eq!(linked_name("math_test.pick").unwrap(), "math_test__pick");
        // A part that could meet another one is written in hex.
        assert_eq!(linked_name("math_fn_a._b").unwrap(), "math_fn_a__05f62");
        assert_ne!(linked_name("math_fn_a_._b"), linked_name("math_fn_a.__b"));
        assert_eq!(linked_name("free"), None);
    }

    /// The names a header declares outside a struct: a function, a type, a
    /// type of a function, a variable.
    fn declared_names(text: &str) -> Vec<String> {
        let word = |text: &str| {
            let text = text.trim_end_matches(|c: char| !(c.is_alphanumeric() || c == '_'));
            let start = text
                .rfind(|c: char| !(c.is_alphanumeric() || c == '_'))
                .map_or(0, |at| at + 1);
            text[start..].to_string()
        };
        let mut names = Vec::new();
        let mut comment = false;
        for line in text.lines() {
            if comment || line.starts_with("/*") {
                comment = !line.contains("*/");
                continue;
            }
            if line.is_empty() || line.starts_with([' ', '#']) {
                continue;
            }
            let name = match (line.find("(*"), line.find('(')) {
                (Some(at), _) => word(&line[..at + line[at..].find(')').unwrap_or(0)]),
                (None, Some(at)) => word(&line[..at]),
                (None, None) => word(line),
            };
            if !name.is_empty() && name != "struct" {
                names.push(name);
            }
        }
        names
    }

    // The failure this guards: a function of a program with the name of
    // one of the standard library, which C would see as 1 function.
    #[test]
    fn every_name_of_the_standard_library_is_kept_from_a_program() {
        let headers = HEADERS.iter().chain([&MEMORY_HEADER]);
        let names: Vec<String> = headers
            .flat_map(|header| declared_names(header.text))
            .collect();
        assert!(names.len() > 100, "{names:?}");
        for name in &names {
            assert!(!name.ends_with('_'), "{name}");
            // A struct name is kept in `name_structs`, the C of a program
            // uses the struct of the header.
            if std_structs().any(|known| known == name) {
                continue;
            }
            assert_ne!(clean(name), *name, "a program can name something `{name}`");
        }
    }

    #[test]
    fn a_name_of_the_source_stays_where_c_lets_it() {
        assert_eq!(clean("Point.length"), "Point_length");
        assert_eq!(clean("square..R"), "square_R");
        assert_eq!(clean("int"), "int_");
        assert_eq!(clean("län"), "län");
        let mut names = Names::default();
        assert_eq!(names.fresh("x"), "x");
        assert_eq!(names.fresh("x"), "x_2");
        assert_eq!(names.fresh("x"), "x_3");
        assert_eq!(names.local("case"), "case_");
        assert_eq!(names.local("case"), "case_2");
        assert_eq!(names.local("round"), "round");
        assert_eq!(names.fresh("round"), "round_");
    }
}

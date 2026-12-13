//! The names of the C. A name of the source stays as it is where C lets
//! it, gets a `_` behind it where it is a word of C, and a number behind
//! that where another name has it already.

use std::collections::HashSet;

/// The words C keeps for itself. A name of the source that is one of them
/// gets a `_` behind it.
const KEYWORDS: &[&str] = &[
    "auto", "break", "case", "char", "const", "continue", "default", "do", "double", "else",
    "enum", "extern", "float", "for", "goto", "if", "inline", "int", "long", "register",
    "restrict", "return", "short", "signed", "sizeof", "static", "struct", "switch", "typedef",
    "union", "unsigned", "void", "volatile", "while", "bool", "true", "false", "NULL",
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

    /// A new name of a local from `base`, which only C keywords keep from
    /// it.
    pub(super) fn local(&mut self, base: &str) -> String {
        self.free(clean_local(base))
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

    /// The name of `base` with no number behind it, for a function that
    /// another unit names the same way.
    pub(super) fn fixed(&mut self, base: &str) -> String {
        let name = clean(base);
        self.taken.insert(name.clone());
        name
    }
}

/// A name C takes: each sign that is no letter, digit or `_` becomes a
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
    if KEYWORDS.contains(&name.as_str()) || name.starts_with("math_rt_") {
        name.push('_');
    }
    name
}

#[cfg(test)]
mod tests {
    use super::*;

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

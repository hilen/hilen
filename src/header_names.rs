//! The names a header of C gives the C that includes it, as the `cc` of
//! this machine reads them: its macros, and each name it declares outside a
//! function and a struct, like `sqrt`, `FILE` and the cases of an enum. A
//! name of the C that is one of them would meet the one of the header.

use std::{
    collections::{HashMap, HashSet},
    fs::{create_dir_all, read_to_string, write},
    io,
    iter::from_fn,
    path::Path,
    process::{Command, Stdio},
    sync::{Arc, LazyLock, Mutex, PoisonError},
};

use tempfile::tempdir;

use crate::{
    build::COMPILER,
    cache::{name_of, root, store, trim},
    options::C_STANDARD,
};

/// The folder of the cache with the names of each header.
const FOLDER: &str = "headers";
const ENDING: &str = "txt";
/// How many lists the folder keeps.
const KEPT: usize = 64;
/// The start of the line of a macro in a kept list.
const MACRO: &str = "#";

/// The names of 1 header.
#[derive(Default)]
pub struct HeaderNames {
    pub macros: HashSet<String>,
    pub declared: HashSet<String>,
}

static READ: LazyLock<Mutex<HashMap<String, Arc<HeaderNames>>>> = LazyLock::new(Mutex::default);

/// The names of the header `header`, like `math.h`. `cc` is asked once
/// for each compiler and the list is kept. A header `cc` does not find
/// gives no names and is asked for again next time: a C file that includes
/// it does not compile anyway.
pub fn names_of(header: &str) -> Arc<HeaderNames> {
    let mut read = READ.lock().unwrap_or_else(PoisonError::into_inner);
    if let Some(names) = read.get(header) {
        return Arc::clone(names);
    }
    let names = Arc::new(load(header));
    read.insert(header.to_string(), Arc::clone(&names));
    names
}

fn load(header: &str) -> HeaderNames {
    let name = format!(
        "{}.{ENDING}",
        name_of(&[COMPILER.as_bytes(), header.as_bytes()])
    );
    let kept = root().map(|root| root.join(FOLDER).join(name));
    if let Some(text) = kept.as_ref().and_then(|path| read_to_string(path).ok()) {
        return from_kept(&text);
    }
    let Some(names) = ask(header) else {
        return HeaderNames::default();
    };
    if let Some(path) = &kept
        && let Err(error) = keep(&names, path)
    {
        eprintln!("hl: the names of {header} were not kept: {error}");
    }
    names
}

/// Asks `cc` for the text of the header with its macros. None when `cc`
/// cannot read it.
fn ask(header: &str) -> Option<HeaderNames> {
    let folder = tempdir().ok()?;
    let source = folder.path().join("names.c");
    // The C of a program sees a header the way `std.h` asks for it.
    write(
        &source,
        format!("#define _DEFAULT_SOURCE\n#include <{header}>\n"),
    )
    .ok()?;
    let output = Command::new("cc")
        .args([C_STANDARD, "-E", "-dD", "-P"])
        .arg(&source)
        .stdin(Stdio::null())
        .stderr(Stdio::null())
        .output()
        .ok()?;
    if !output.status.success() {
        return None;
    }
    Some(read(&String::from_utf8_lossy(&output.stdout)))
}

/// The names of the text `cc -E -dD` writes: the name of each `#define`,
/// and the names the rest declares. A name with a `_` in front is left
/// out, no name of Hilen starts with one.
fn read(text: &str) -> HeaderNames {
    let mut names = HeaderNames::default();
    let mut code = String::with_capacity(text.len());
    for line in text.lines() {
        match line.trim_start().strip_prefix('#') {
            Some(rest) => {
                if let Some(name) = rest
                    .trim_start()
                    .strip_prefix("define ")
                    .and_then(|rest| rest.split([' ', '(']).next())
                    .filter(|name| !name.is_empty() && !name.starts_with('_'))
                {
                    names.macros.insert(name.to_string());
                }
            }
            None => {
                code.push_str(line);
                code.push('\n');
            }
        }
    }
    names.declared = declared(&code);
    names
}

/// The names C code declares outside a function and a struct: each word
/// outside of all `( )` and `{ }`, each name behind a `(*` like the one of a
/// type of a function, and each case of an enum. A word that is no name,
/// like `extern` or `double`, is a word of C, which no name of C takes
/// anyway.
fn declared(code: &str) -> HashSet<String> {
    let mut names = HashSet::new();
    let mut parens = 0usize;
    let mut braces = 0usize;
    // The depth of each `{ }` of an enum that is open.
    let mut enums: Vec<usize> = Vec::new();
    let mut enum_head = false;
    let mut last = "";
    let mut before_last = "";
    for token in tokens(code) {
        match token {
            "(" => parens += 1,
            ")" => parens = parens.saturating_sub(1),
            "{" => {
                braces += 1;
                if enum_head {
                    enums.push(braces);
                }
                enum_head = false;
            }
            "}" => {
                if enums.last() == Some(&braces) {
                    enums.pop();
                }
                braces = braces.saturating_sub(1);
                enum_head = false;
            }
            ";" => enum_head = false,
            "enum" if parens == 0 => enum_head = true,
            word if word.starts_with(|first: char| first.is_ascii_alphabetic()) => {
                let pointed = matches!(last, "*" | "^") && before_last == "(";
                let outside = braces == 0 && (parens == 0 || pointed);
                let case = parens == 0 && enums.last() == Some(&braces);
                if outside || case {
                    names.insert(word.to_string());
                }
            }
            _ => {}
        }
        before_last = last;
        last = token;
    }
    names
}

/// The tokens of C code: words, numbers and single marks. Texts and chars
/// in quotes are left out.
fn tokens(code: &str) -> impl Iterator<Item = &str> {
    let bytes = code.as_bytes();
    let mut at = 0;
    from_fn(move || {
        loop {
            let byte = *bytes.get(at)?;
            let start = at;
            if byte.is_ascii_whitespace() {
                at += 1;
                continue;
            }
            if byte == b'"' || byte == b'\'' {
                at += 1;
                while let Some(&inner) = bytes.get(at) {
                    at += 1;
                    if inner == b'\\' {
                        at += 1;
                    } else if inner == byte {
                        break;
                    }
                }
                continue;
            }
            if byte.is_ascii_alphanumeric() || byte == b'_' {
                while bytes
                    .get(at)
                    .is_some_and(|next| next.is_ascii_alphanumeric() || *next == b'_')
                {
                    at += 1;
                }
                return code.get(start..at);
            }
            at += 1;
            return code.get(start..at);
        }
    })
}

/// Writes the names into the file `path`, 1 on each line, a macro with a
/// `#` in front.
fn keep(names: &HeaderNames, path: &Path) -> io::Result<()> {
    let folder = path.parent().unwrap_or(Path::new("."));
    create_dir_all(folder)?;
    let mut lines: Vec<String> = names
        .macros
        .iter()
        .map(|name| format!("{MACRO}{name}"))
        .chain(names.declared.iter().cloned())
        .collect();
    lines.sort_unstable();
    store(lines.join("\n").as_bytes(), path)?;
    trim(folder, ENDING, KEPT)
}

fn from_kept(text: &str) -> HeaderNames {
    let mut names = HeaderNames::default();
    for line in text.lines() {
        match line.strip_prefix(MACRO) {
            Some(name) => names.macros.insert(name.to_string()),
            None => names.declared.insert(line.to_string()),
        };
    }
    names
}

#[cfg(test)]
mod tests {
    use super::*;

    fn sorted(names: &HashSet<String>) -> Vec<&str> {
        let mut names: Vec<&str> = names.iter().map(String::as_str).collect();
        names.sort_unstable();
        names
    }

    #[test]
    fn a_header_declares_its_functions_types_and_cases() {
        let code = "typedef unsigned long size_t;\nextern double sqrt(double __x) __attribute__((const));\ntypedef void (*handler)(int);\nstruct point { int x; };\nenum { RED = 1, GREEN };\nstatic inline int twice(int a) { int b = a; return b * 2; }\nextern const char *text_of(const char *quoted, char mark);\nchar *made = \"a ( b\";\n";
        assert_eq!(
            sorted(&declared(code)),
            [
                "GREEN", "RED", "char", "const", "double", "extern", "handler", "inline", "int",
                "long", "made", "point", "size_t", "sqrt", "static", "struct", "text_of", "twice",
                "typedef", "unsigned", "void"
            ]
        );
    }

    #[test]
    fn a_define_names_its_macro() {
        let names = read(
            "#define NAN __builtin_nanf(\"\")\n#define isnan(x) x\n#define _HIDDEN 1\nextern double y0(double);\n",
        );
        assert_eq!(sorted(&names.macros), ["NAN", "isnan"]);
        assert_eq!(sorted(&names.declared), ["double", "extern", "y0"]);
    }

    #[test]
    fn cc_tells_the_names_of_hilen_h() {
        let names = names_of("math.h");
        for name in ["sqrt", "pow", "hypot", "sqrtf", "double_t"] {
            assert!(names.declared.contains(name), "{name}");
        }
        for name in ["NAN", "INFINITY", "isnan"] {
            assert!(names.macros.contains(name), "{name}");
        }
        assert!(!names.declared.contains("x"));
        let none = names_of("no/such/header.h");
        assert!(none.macros.is_empty() && none.declared.is_empty());
    }
}

//! The declarations of the headers of the standard library. A function
//! with the body `{ import C }` has no code to read, so its C declaration
//! says what it does with each value: `const` in front of a value means it
//! only reads it.

use std::{
    collections::{HashMap, HashSet},
    sync::LazyLock,
};

use crate::library::{CFile, HEADERS, MEMORY_HEADER};

/// A type of C, like the `const Text *` of `const Text *self`.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct CType {
    pub name: String,
    pub constant: bool,
    pub pointers: usize,
}

impl CType {
    pub fn is_void(&self) -> bool {
        self.name == "void" && self.pointers == 0
    }
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct CParam {
    pub ty: CType,
    pub name: String,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct CDecl {
    pub result: CType,
    pub params: Vec<CParam>,
}

struct Headers {
    functions: HashMap<String, CDecl>,
    structs: HashSet<String>,
}

static READ: LazyLock<Headers> = LazyLock::new(|| {
    let mut headers = Headers {
        functions: HashMap::new(),
        structs: HashSet::new(),
    };
    for file in HEADERS.iter().chain([&MEMORY_HEADER]) {
        read(file, &mut headers);
    }
    headers
});

/// The C function of the standard library named `name`.
pub fn declaration(name: &str) -> Option<&'static CDecl> {
    READ.functions.get(name)
}

/// A header of the standard library defines the struct `name`, so the C of
/// a program uses it and writes none of its own.
pub fn defines_struct(name: &str) -> bool {
    READ.structs.contains(name)
}

/// The structs the headers of the standard library define.
pub fn std_structs() -> impl Iterator<Item = &'static str> {
    READ.structs.iter().map(String::as_str)
}

/// The text with no comments, no attributes like `[[noreturn]]` and no
/// lines of the preprocessor.
fn plain(text: &str) -> String {
    let mut out = String::with_capacity(text.len());
    let mut rest = text;
    while let Some(start) = rest.find("/*") {
        out.push_str(&rest[..start]);
        rest = rest[start..]
            .find("*/")
            .map_or("", |end| &rest[start + end + 2..]);
    }
    out.push_str(rest);
    let mut text = String::with_capacity(out.len());
    let mut rest = out.as_str();
    while let Some(start) = rest.find("[[") {
        text.push_str(&rest[..start]);
        rest = rest[start..]
            .find("]]")
            .map_or("", |end| &rest[start + end + 2..]);
    }
    text.push_str(rest);
    let out = text;
    out.lines()
        .filter(|line| !line.trim_start().starts_with('#'))
        .collect::<Vec<_>>()
        .join("\n")
}

fn read(file: &CFile, headers: &mut Headers) {
    let text = plain(file.text);
    let mut statement = String::new();
    let mut depth = 0usize;
    for c in text.chars() {
        match c {
            '{' => depth += 1,
            '}' => depth = depth.saturating_sub(1),
            ';' if depth == 0 => {
                take(&statement, headers);
                statement.clear();
                continue;
            }
            _ => {}
        }
        if depth == 0 && c != '}' {
            statement.push(c);
        }
    }
}

/// 1 declaration outside every struct, with no `;`.
fn take(statement: &str, headers: &mut Headers) {
    let words: Vec<&str> = statement.split_whitespace().collect();
    match words.as_slice() {
        ["typedef", "struct", tag, name] if tag == name => {
            headers.structs.insert((*name).to_string());
        }
        ["typedef", "struct", name] | ["struct", name] => {
            headers.structs.insert((*name).to_string());
        }
        ["typedef", ..] | ["extern", ..] | [] => {}
        _ => {
            if let Some((name, decl)) = function(statement) {
                headers.functions.insert(name, decl);
            }
        }
    }
}

/// A function head like `Text *Text_new(const char *bytes, int64_t length)`.
fn function(statement: &str) -> Option<(String, CDecl)> {
    let open = statement.find('(')?;
    let close = statement.rfind(')')?;
    let (result, name) = typed(&statement[..open])?;
    let inside = statement[open + 1..close].trim();
    let mut params = Vec::new();
    if inside != "void" && !inside.is_empty() {
        for param in inside.split(',') {
            let (ty, name) = typed(param)?;
            params.push(CParam { ty, name });
        }
    }
    Some((name, CDecl { result, params }))
}

/// A type and the name behind it, like `const Text *self`.
fn typed(text: &str) -> Option<(CType, String)> {
    let text = text.trim();
    let start = text
        .rfind(|c: char| !(c.is_alphanumeric() || c == '_'))
        .map_or(0, |at| at + 1);
    let name = text[start..].to_string();
    let front = &text[..start];
    let pointers = front.matches('*').count();
    let mut constant = false;
    let mut base = Vec::new();
    let spaced = front.replace('*', " ");
    for word in spaced.split_whitespace() {
        if word == "const" {
            constant = true;
        } else {
            base.push(word);
        }
    }
    if name.is_empty() || base.is_empty() {
        return None;
    }
    let ty = CType {
        name: base.join(" "),
        constant,
        pointers,
    };
    Some((ty, name))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_header_says_what_each_function_takes_and_gives() {
        let found = declaration("Array_sorted_by").unwrap();
        assert_eq!(found.result.name, "Array");
        assert_eq!(found.result.pointers, 1);
        let names: Vec<&str> = found
            .params
            .iter()
            .map(|param| param.name.as_str())
            .collect();
        assert_eq!(names, ["list", "less", "closure", "type"]);
        assert!(found.params[0].ty.constant);
        assert_eq!(found.params[1].ty.name, "math_less");
        let append = declaration("Array_append").unwrap();
        assert_eq!(append.params[0].ty.pointers, 2);
        assert!(!append.params[0].ty.constant);
        assert!(declaration("math_clock").unwrap().params.is_empty());
        assert!(defines_struct("Text") && defines_struct("math_type"));
        assert!(!defines_struct("Point"));
    }
}

//! The declarations of the headers of the standard library. A function
//! with the body `{ import C }` has no code to read, so its C declaration
//! says what it does with each value: `const` in front of a value means it
//! only reads it.

use std::{collections::HashMap, sync::LazyLock};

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
    /// The header that defines each struct.
    structs: HashMap<String, &'static str>,
    /// Each enum of C and each of its constants.
    enums: HashMap<String, &'static str>,
}

static READ: LazyLock<Headers> = LazyLock::new(|| {
    let mut headers = Headers {
        functions: HashMap::new(),
        structs: HashMap::new(),
        enums: HashMap::new(),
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
    READ.structs.contains_key(name)
}

/// The header of the standard library that defines `name`.
pub fn type_header(name: &str) -> Option<&'static str> {
    READ.structs
        .get(name)
        .or_else(|| READ.enums.get(name))
        .copied()
}

/// The structs the headers of the standard library define.
pub fn std_structs() -> impl Iterator<Item = &'static str> {
    READ.structs.keys().map(String::as_str)
}

/// The enums of C the headers of the standard library define, like the
/// one of the cases of `Option`, and their constants.
pub fn std_enums() -> impl Iterator<Item = &'static str> {
    READ.enums.keys().map(String::as_str)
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
    let mut inside = String::new();
    let mut depth = 0usize;
    for c in text.chars() {
        match c {
            '{' => depth += 1,
            '}' => depth = depth.saturating_sub(1),
            ';' if depth == 0 => {
                take(&statement, &inside, file.name, headers);
                statement.clear();
                inside.clear();
                continue;
            }
            _ => {}
        }
        if depth == 0 && c != '}' {
            statement.push(c);
        } else if depth > 0 && c != '{' {
            inside.push(c);
        }
    }
}

/// 1 declaration outside every struct, with no `;`, and what its braces
/// hold.
fn take(statement: &str, inside: &str, header: &'static str, headers: &mut Headers) {
    let words: Vec<&str> = statement.split_whitespace().collect();
    match words.as_slice() {
        ["typedef", "struct", tag, name] if tag == name => {
            headers.structs.insert((*name).to_string(), header);
        }
        ["typedef", "enum", tag, ":", _, name] if tag == name => {
            headers.enums.insert((*name).to_string(), header);
            let constants = inside.split(',').filter_map(|constant| {
                let name = constant.split('=').next()?.trim();
                (!name.is_empty()).then(|| name.to_string())
            });
            headers.enums.extend(constants.map(|name| (name, header)));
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
        assert_eq!(found.result.pointers, 0);
        let names: Vec<&str> = found
            .params
            .iter()
            .map(|param| param.name.as_str())
            .collect();
        assert_eq!(names, ["list", "less", "closure", "type"]);
        assert!(found.params[0].ty.constant);
        assert_eq!(found.params[1].ty.name, "hilen_less");
        let append = declaration("Array_append").unwrap();
        assert_eq!(append.params[0].ty.pointers, 1);
        assert!(!append.params[0].ty.constant);
        assert!(declaration("hilen_clock").unwrap().params.is_empty());
        assert!(defines_struct("Text") && defines_struct("hilen_type"));
        assert!(!defines_struct("Point"));
    }

    #[test]
    fn a_header_gives_the_enum_of_the_cases_of_its_structs() {
        let enums: Vec<&str> = std_enums().collect();
        for name in [
            "Option_Case",
            "OPTION_SOME",
            "OPTION_NONE",
            "Result_Case",
            "RESULT_ERR",
        ] {
            assert!(enums.contains(&name), "{name}: {enums:?}");
        }
    }
}

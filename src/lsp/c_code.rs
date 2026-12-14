//! The C of an open file, see `c_mode`. An editor asks for it with the
//! request `math/c` and shows it next to the file, under an address of its
//! own like `math:c/main.c?of=file%3A%2F%2F%2Fapp%2Fmain.math`. The server
//! colors that text with a scanner of C. It keeps the last C of each file
//! that built, which an editor shows while the file has a problem.

use std::{collections::HashSet, fs::read_to_string, ops::Range, str::FromStr};

use lsp_types::{
    Hover, HoverContents, Location, MarkupContent, MarkupKind, TextDocumentPositionParams, Uri,
    request::Request as RequestKind,
};
use url::Url;

use super::{
    Server,
    c_names::{Declared, declared, word_at},
    content::{Named, SCHEME, named, std_uri},
    explicit::{ExplicitParams, ExplicitResult, Problem},
    file_of,
    index::Role,
    text::Lines,
};
use crate::{
    build::{Failed, c_of_project, c_of_text},
    c_mode::CCode,
    error::Origin,
    library::{HEADERS, SOURCES, c_file},
};

const C: &str = "c";
/// The key of the query that holds the address of the file.
const OF: &str = "of";

/// The editor asks for the C of the file at an address.
pub enum CRequest {}

impl RequestKind for CRequest {
    type Params = ExplicitParams;
    type Result = ExplicitResult;
    const METHOD: &'static str = "math/c";
}

/// The C the server keeps of a file.
#[derive(Default)]
pub(super) struct KeptC {
    text: String,
    starts: Vec<(u32, u32)>,
}

/// The address of the C of the file at `uri`. Its last part is the name of
/// the file with `.c` in place of `.math`, so an editor shows it like a
/// file of C.
pub fn c_uri(uri: &Uri) -> Option<Uri> {
    let source = Url::parse(uri.as_str()).ok()?;
    let name = source
        .path()
        .rsplit('/')
        .next()
        .filter(|name| !name.is_empty())?;
    let name = format!("{}.c", name.strip_suffix(".math").unwrap_or(name));
    let mut url = Url::parse(&format!("{SCHEME}:{C}/{name}")).ok()?;
    url.query_pairs_mut().append_pair(OF, uri.as_str());
    Uri::from_str(url.as_str()).ok()
}

/// The address of the file whose C is at `uri`, None for an address of no
/// C.
pub fn c_source_of(uri: &Uri) -> Option<Uri> {
    let url = Url::parse(uri.as_str()).ok()?;
    if url.scheme() != SCHEME || !url.path().starts_with(&format!("{C}/")) {
        return None;
    }
    let (_, source) = url.query_pairs().find(|(key, _)| key == OF)?;
    Uri::from_str(&source).ok()
}

/// The address holds C: the C of a file, or a header of the standard
/// library.
pub fn is_c(uri: &Uri) -> bool {
    c_source_of(uri).is_some() || matches!(named(uri), Some(Named::C(_)))
}

/// The pairs of lines of the C in the numbers of the protocol. `source`
/// is the text of the file.
fn starts_of(made: &CCode, source: &str) -> Vec<(u32, u32)> {
    let number = |line: usize| u32::try_from(line).unwrap_or(u32::MAX);
    made.starts(source)
        .iter()
        .map(|&(source, line)| (number(source), number(line)))
        .collect()
}

impl Server {
    /// The C of the file at `uri`, made from the texts the editor has open.
    /// A file with a problem gives the last C that built.
    pub(super) fn c_code(&self, uri: &Uri) -> Result<ExplicitResult, String> {
        let address = c_uri(uri).ok_or_else(|| format!("{} names no file", uri.as_str()))?;
        let made = match self.around(uri) {
            Some(around) => {
                let source = around.project.files[around.own].text.clone();
                c_of_project(&around.project, around.own).map(|made| (made, source))
            }
            None => {
                let text = match self.docs.get(uri) {
                    Some(text) => text.clone(),
                    None => {
                        let path = file_of(uri)
                            .ok_or_else(|| format!("math makes no C of {}", uri.as_str()))?;
                        read_to_string(&path)
                            .map_err(|error| format!("cannot read {}: {error}", path.display()))?
                    }
                };
                let name = file_of(uri)
                    .and_then(|path| Some(path.file_name()?.to_string_lossy().into_owned()))
                    .unwrap_or_else(|| "main.math".to_string());
                c_of_text(&text, &name).map(|made| (made, text))
            }
        };
        let mut kept = self.c.borrow_mut();
        match made {
            Ok((made, source)) => {
                let entry = kept.entry(uri.clone()).or_default();
                entry.text.clone_from(&made.text);
                entry.starts = starts_of(&made, &source);
                Ok(ExplicitResult {
                    uri: address,
                    text: made.text,
                    starts: entry.starts.clone(),
                    problem: None,
                })
            }
            Err(failed) => {
                let entry = kept.entry(uri.clone()).or_default();
                Ok(ExplicitResult {
                    uri: address,
                    text: entry.text.clone(),
                    starts: entry.starts.clone(),
                    problem: Some(problem_of(&failed)),
                })
            }
        }
    }

    /// The text of the C at the address `uri`, the last one the server
    /// made.
    pub(super) fn c_text(&self, uri: &Uri) -> Option<String> {
        let source = c_source_of(uri)?;
        self.c.borrow().get(&source).map(|kept| kept.text.clone())
    }

    /// Where the name at a place of a text of C is declared: in that text,
    /// or in a C file of the standard library, its code before its
    /// headers. Gives the address, the text and what the text says of the
    /// name.
    fn c_declared(&self, place: &TextDocumentPositionParams) -> Option<(Uri, String, Declared)> {
        let uri = &place.text_document.uri;
        let text = match self.docs.get(uri) {
            Some(text) => text.clone(),
            None => match named(uri) {
                Some(Named::C(name)) => c_file(&name)?.text.to_string(),
                _ => self.c_text(uri)?,
            },
        };
        let byte = Lines::new(&text, self.encoding).byte(place.position);
        let word = word_at(&text, byte)?;
        let role = c_marks(&text)
            .into_iter()
            .find(|(bytes, _)| bytes.start <= word.start && word.end <= bytes.end)
            .map(|(_, role)| role);
        if !matches!(
            role,
            Some(Role::Function | Role::Variable | Role::Type | Role::Constant)
        ) {
            return None;
        }
        let name = &text[word];
        if let Some(found) = declared(&text, name, byte) {
            return Some((uri.clone(), text, found));
        }
        // A function of the standard library has its body in a `.c` file,
        // a type only its header.
        SOURCES.iter().chain(&HEADERS).find_map(|file| {
            let found = declared(file.text, name, usize::MAX)?;
            Some((std_uri(file.name)?, file.text.to_string(), found))
        })
    }

    /// The jump from a name of a text of C to where it is declared.
    pub(super) fn c_definition(&self, place: &TextDocumentPositionParams) -> Option<Location> {
        let (uri, text, found) = self.c_declared(place)?;
        let lines = Lines::new(&text, self.encoding);
        Some(Location::new(uri, lines.range(&found.name)))
    }

    /// The hover of a name of a text of C: how the C declares it.
    pub(super) fn c_hover(&self, place: &TextDocumentPositionParams) -> Option<Hover> {
        let (_, _, found) = self.c_declared(place)?;
        Some(Hover {
            contents: HoverContents::Markup(MarkupContent {
                kind: MarkupKind::Markdown,
                value: format!("```{C}\n{}\n```", found.shown),
            }),
            range: None,
        })
    }
}

/// Where the problem of a failed build of C is: the line of the file, or
/// its first line when the mistake has no place in it.
fn problem_of(failed: &Failed) -> Problem {
    let line = failed
        .error
        .pos()
        .filter(|pos| matches!(pos.origin, Origin::Program | Origin::File(_)))
        .map_or(0, |pos| pos.line.saturating_sub(1));
    Problem {
        file: None,
        line: u32::try_from(line).unwrap_or(u32::MAX),
    }
}

/// The words of C that pick what runs.
const CONTROL: &[&str] = &[
    "if", "else", "while", "for", "do", "break", "continue", "return", "goto", "switch", "case",
    "default",
];

/// The other words of C.
const KEYWORDS: &[&str] = &[
    "static",
    "const",
    "struct",
    "union",
    "typedef",
    "enum",
    "extern",
    "sizeof",
    "inline",
    "_Static_assert",
    "_Alignof",
    "constexpr",
    "typeof",
    "typeof_unqual",
    "static_assert",
    "alignas",
    "alignof",
    "thread_local",
];

/// The types C has with no header, and the numbers of `stdint.h`.
const TYPES: &[&str] = &[
    "void", "char", "int", "long", "short", "unsigned", "signed", "float", "double", "__int128",
    "bool",
];

/// What each word and each other character of a text of C is, for its colors,
/// with the bytes it takes.
pub(super) fn c_marks(text: &str) -> Vec<(Range<usize>, Role)> {
    let types = named_types(text);
    let bytes = text.as_bytes();
    let mut marks = Vec::new();
    let mut at = 0;
    // The last word, which tells a field behind `.` or `->`.
    let mut after_member = false;
    while at < bytes.len() {
        let byte = bytes[at];
        let start = at;
        if text[at..].starts_with("//") {
            at = text[at..].find('\n').map_or(bytes.len(), |end| at + end);
            marks.push((start..at, Role::Comment));
            continue;
        }
        if text[at..].starts_with("/*") {
            at = text[at + 2..]
                .find("*/")
                .map_or(bytes.len(), |end| at + 2 + end + 2);
            marks.push((start..at, Role::Comment));
            continue;
        }
        if byte == b'"' || byte == b'\'' {
            at += 1;
            while at < bytes.len() && bytes[at] != byte && bytes[at] != b'\n' {
                at += if bytes[at] == b'\\' { 2 } else { 1 };
            }
            at = (at + 1).min(bytes.len());
            marks.push((start..at, Role::Text));
            after_member = false;
            continue;
        }
        if byte == b'#' {
            at += 1;
            while at < bytes.len() && bytes[at].is_ascii_alphabetic() {
                at += 1;
            }
            marks.push((start..at, Role::Keyword));
            continue;
        }
        if byte.is_ascii_digit() {
            while at < bytes.len()
                && (bytes[at].is_ascii_alphanumeric()
                    || bytes[at] == b'.'
                    || ((bytes[at] == b'-' || bytes[at] == b'+')
                        && matches!(bytes[at - 1], b'e' | b'E')))
            {
                at += 1;
            }
            marks.push((start..at, Role::Number));
            after_member = false;
            continue;
        }
        if byte.is_ascii_alphabetic() || byte == b'_' || byte >= 0x80 {
            while at < bytes.len()
                && (bytes[at].is_ascii_alphanumeric() || bytes[at] == b'_' || bytes[at] >= 0x80)
            {
                at += 1;
            }
            let word = &text[start..at];
            let called = text[at..].trim_start().starts_with('(');
            let role = if after_member {
                Role::Field
            } else if CONTROL.contains(&word) {
                Role::Control
            } else if KEYWORDS.contains(&word) {
                Role::Keyword
            } else if TYPES.contains(&word) || word.ends_with("_t") || types.contains(word) {
                Role::Type
            } else if ["NULL", "nullptr", "true", "false"].contains(&word)
                || word.chars().all(|letter| {
                    letter.is_ascii_uppercase() || letter.is_ascii_digit() || letter == '_'
                })
            {
                Role::Constant
            } else if called {
                Role::Function
            } else {
                Role::Variable
            };
            marks.push((start..at, role));
            after_member = false;
            continue;
        }
        after_member = byte == b'.' || (byte == b'>' && at > 0 && bytes[at - 1] == b'-');
        at += 1;
    }
    marks
}

/// The names a text of C gives types: each `struct`, each `typedef`, and
/// the name behind the `}` of a `typedef struct { }` at the start of a line.
fn named_types(text: &str) -> HashSet<&str> {
    let mut types = HashSet::new();
    let words: Vec<&str> = text
        .split(|letter: char| !(letter.is_alphanumeric() || letter == '_'))
        .filter(|word| !word.is_empty())
        .collect();
    for pair in words.windows(2) {
        if pair[0] == "struct" {
            types.insert(pair[1]);
        }
    }
    for line in text.lines() {
        if let Some(rest) = line.strip_prefix('}')
            && let Some(name) = rest.trim().strip_suffix(';')
            && is_word(name)
        {
            types.insert(name);
        }
        let Some(rest) = line.strip_prefix("typedef ") else {
            continue;
        };
        // A type of a function names itself in `(*name)`.
        let name = match rest.split_once("(*") {
            Some((_, behind)) => behind.split(')').next().unwrap_or_default(),
            None => rest
                .trim_end_matches(';')
                .rsplit(|letter: char| !(letter.is_alphanumeric() || letter == '_'))
                .next()
                .unwrap_or_default(),
        };
        if is_word(name) {
            types.insert(name);
        }
    }
    types
}

/// The text is 1 name of C.
fn is_word(text: &str) -> bool {
    !text.is_empty()
        && text
            .chars()
            .all(|letter| letter.is_alphanumeric() || letter == '_')
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_address_of_c_names_its_file() {
        let file = Uri::from_str("file:///app/main.math").unwrap();
        let address = c_uri(&file).unwrap();
        assert_eq!(
            address.as_str(),
            "math:c/main.c?of=file%3A%2F%2F%2Fapp%2Fmain.math"
        );
        assert_eq!(c_source_of(&address), Some(file));
    }

    #[test]
    fn each_word_of_c_has_its_color() {
        let text = "typedef struct Point Point;\nstatic double area(Point p) {\n    if (p.x > 0) return p.x * 2.5; // half\n    math_print_c(\"a\");\n}\n";
        let roles: Vec<(&str, Role)> = c_marks(text)
            .into_iter()
            .map(|(bytes, role)| (&text[bytes], role))
            .collect();
        for wanted in [
            ("typedef", Role::Keyword),
            ("Point", Role::Type),
            ("double", Role::Type),
            ("area", Role::Function),
            ("p", Role::Variable),
            ("if", Role::Control),
            ("x", Role::Field),
            ("2.5", Role::Number),
            ("// half", Role::Comment),
            ("math_print_c", Role::Function),
            ("\"a\"", Role::Text),
        ] {
            assert!(roles.contains(&wanted), "{wanted:?} in {roles:?}");
        }
    }
}

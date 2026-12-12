//! The explicit code of an open file: the same code with everything the
//! compiler finds on its own written out. An editor asks for it with the
//! request `math/explicit` and shows it next to the file, under an address
//! of its own like `math:explicit/main.math?of=file%3A%2F%2F%2Fapp%2Fmain.math`.
//! It opens that address like a file, so colors, hovers and jumps work in
//! the explicit code too. The server keeps the last explicit code of each
//! file that built, an editor shows it while the file has a problem.

use std::str::FromStr;

use lsp_types::{Uri, request::Request as RequestKind};
use serde::{Deserialize, Serialize};
use url::Url;

use super::{
    Server,
    content::{Named, SCHEME, named},
    shelf::{REFLECTION_NAME, std_names, std_text},
};
use crate::{
    ast::Program,
    check::{Facts, World, check},
    error::Origin,
    explicit::{self, Explicit},
    lexer::{lex, scan},
    library,
    parser::parse,
};

const EXPLICIT: &str = "explicit";
/// The key of the query that holds the address of the file.
const OF: &str = "of";

/// The editor asks for the explicit code of the file at an address.
pub enum ExplicitRequest {}

impl RequestKind for ExplicitRequest {
    type Params = ExplicitParams;
    type Result = ExplicitResult;
    const METHOD: &'static str = "math/explicit";
}

#[derive(Debug, Deserialize, Serialize)]
pub struct ExplicitParams {
    /// The address of the file.
    pub uri: Uri,
}

#[derive(Debug, Deserialize, Serialize)]
pub struct ExplicitResult {
    /// The address of the explicit code.
    pub uri: Uri,
    pub text: String,
    /// Where the code of the lines of the file starts in the text: pairs
    /// of a line of the file and a line of the text, both from 0, in their
    /// order. The lines up to the next pair became the lines of the text up
    /// to the next pair. Empty when no code built yet.
    pub starts: Vec<(u32, u32)>,
    /// The problem of the file, when it has one. The text is then the last
    /// one that built.
    pub problem: Option<Problem>,
}

#[derive(Clone, Debug, Deserialize, Serialize, PartialEq, Eq)]
pub struct Problem {
    /// The name of the file that has the problem, None for the file
    /// itself.
    pub file: Option<String>,
    /// The line of the problem in that file, from 0.
    pub line: u32,
}

/// The explicit code the server keeps of a file.
pub(super) struct Kept {
    text: String,
    starts: Vec<(u32, u32)>,
    problem: Option<Problem>,
}

/// The address of the explicit code of the file at `uri`. Its last part
/// is the name of the file, so an editor shows it like one.
pub fn explicit_uri(uri: &Uri) -> Option<Uri> {
    let source = Url::parse(uri.as_str()).ok()?;
    let name = source
        .path()
        .rsplit('/')
        .next()
        .filter(|name| !name.is_empty())?
        .to_string();
    let mut url = Url::parse(&format!("{SCHEME}:{EXPLICIT}/{name}")).ok()?;
    url.query_pairs_mut().append_pair(OF, uri.as_str());
    Uri::from_str(url.as_str()).ok()
}

/// The address of the file whose explicit code is at `uri`, None for an
/// address of no explicit code.
pub fn source_of(uri: &Uri) -> Option<Uri> {
    let url = Url::parse(uri.as_str()).ok()?;
    if url.scheme() != SCHEME || !url.path().starts_with(&format!("{EXPLICIT}/")) {
        return None;
    }
    let (_, source) = url.query_pairs().find(|(key, _)| key == OF)?;
    Uri::from_str(&source).ok()
}

/// The pairs of lines of the explicit code in the numbers of the protocol.
fn starts_of(made: &Explicit) -> Vec<(u32, u32)> {
    let number = |line: usize| u32::try_from(line).unwrap_or(u32::MAX);
    made.starts
        .iter()
        .map(|&(source, line)| (number(source), number(line)))
        .collect()
}

impl Server {
    /// The file at `uri` built, `made` is its explicit code.
    pub(super) fn built(&mut self, uri: &Uri, made: &Explicit) {
        let kept = Kept {
            text: made.text.clone(),
            starts: starts_of(made),
            problem: None,
        };
        self.explicit.insert(uri.clone(), kept);
    }

    /// The file at `uri` has a problem. Its explicit code stays the last
    /// one that built.
    pub(super) fn broke(&mut self, uri: &Uri, problem: Problem) {
        let kept = self.explicit.entry(uri.clone()).or_insert_with(|| Kept {
            text: String::new(),
            starts: Vec::new(),
            problem: None,
        });
        kept.problem = Some(problem);
    }

    /// The explicit code of the file at `uri`. A file the server checked
    /// has some, the text is empty while no code of it built. A file of
    /// the standard library gets its code from a check of the standard
    /// library alone.
    pub(super) fn explicit(&self, uri: &Uri) -> Result<ExplicitResult, String> {
        let address = explicit_uri(uri).ok_or_else(|| format!("{} names no file", uri.as_str()))?;
        if let Some(Named::Std(name)) = named(uri) {
            let made = std_explicit(&name)?;
            return Ok(ExplicitResult {
                uri: address,
                starts: starts_of(&made),
                text: made.text,
                problem: None,
            });
        }
        let kept = self
            .explicit
            .get(uri)
            .ok_or_else(|| format!("math has no explicit code of {}", uri.as_str()))?;
        Ok(ExplicitResult {
            uri: address,
            text: kept.text.clone(),
            starts: kept.starts.clone(),
            problem: kept.problem.clone(),
        })
    }

    /// The text of the explicit code at the address `uri`.
    pub(super) fn explicit_text(&self, uri: &Uri) -> Option<String> {
        let source = source_of(uri)?;
        self.explicit(&source).ok().map(|made| made.text)
    }
}

/// The explicit code of the file `name` of the standard library.
fn std_explicit(name: &str) -> Result<Explicit, String> {
    let at = std_names()
        .position(|known| known == name)
        .ok_or_else(|| format!("the standard library has no file `{name}`"))?;
    let text = std_text(name).unwrap_or_default();
    let origin = Origin::Library(at);
    if name == REFLECTION_NAME {
        // The compiler knows these types by itself and never checks their
        // file, which writes every type.
        let mut program = Program::default();
        let tokens = lex(text, origin).map_err(|error| error.message().to_string())?;
        parse(text, tokens, &mut program).map_err(|error| error.message().to_string())?;
        return Ok(explicit::write(text, origin, &program, &Facts::default()));
    }
    // A program needs a `main`, the standard library is all this one has.
    let alone = "main {}\n";
    let scan = scan(alone, Origin::Program);
    let program = library::with(alone, scan.tokens).map_err(|error| error.message().to_string())?;
    let checked = check(&program, &World::EDITOR).map_err(|error| error.message().to_string())?;
    Ok(explicit::write(text, origin, &program, &checked.facts))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_address_of_explicit_code_names_its_file() {
        let file = Uri::from_str("file:///my%20app/main.math").unwrap();
        let address = explicit_uri(&file).unwrap();
        assert_eq!(
            address.as_str(),
            "math:explicit/main.math?of=file%3A%2F%2F%2Fmy%2520app%2Fmain.math"
        );
        assert_eq!(source_of(&address), Some(file));
        let std = Uri::from_str("math:std/heap.math").unwrap();
        let address = explicit_uri(&std).unwrap();
        assert_eq!(
            address.as_str(),
            "math:explicit/heap.math?of=math%3Astd%2Fheap.math"
        );
        assert_eq!(source_of(&address), Some(std.clone()));
        assert_eq!(source_of(&std), None);
    }

    #[test]
    fn the_types_of_reflection_have_explicit_code() {
        let made = std_explicit(REFLECTION_NAME).unwrap();
        for line in [
            "enum Type {",
            "struct StructType {",
            "    fn builder<Made>(self: StructType) -> Builder<Made> { .. }",
            "    fn is<Owner>(self: Case, value: Owner) -> Bool { .. }",
            "    fn get<Owner, Value>(self: Field, value: Owner) -> Value { .. }",
            "    fn call<Owner, Value>(self: Method, value: Owner) -> Value { .. }",
            "struct Builder<T> {}",
            "    fn set<Value>(mut self: Builder<T>, field: Field, value: Value) -> Void { self = .. }",
            "    fn build(self: Builder<T>) -> Option<T> { .. }",
        ] {
            assert!(
                made.text.lines().any(|written| written == line),
                "{line}\n{}",
                made.text
            );
        }
    }
}

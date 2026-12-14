//! The file `export.math` of a library: the names of what the library
//! gives to the code that uses it. A struct alone gives the struct and all
//! its methods, a struct with names in braces gives the struct and only
//! those methods. Everything else of the library is its own.

pub mod text;

use std::{
    iter::once,
    ops::Range,
    path::{Path, PathBuf},
};

use crate::{
    ast::{BinaryOp, Overload},
    error::{Error, Origin, Place},
    lexer::{TokenKind, scan},
};

/// The name of the file, next to the project file of a library.
pub const FILE: &str = "export.math";

/// 1 name of the file, with the bytes it stands on.
#[derive(Debug, PartialEq, Eq)]
pub struct Export {
    pub name: String,
    pub bytes: Range<usize>,
    /// The methods a struct gives, each with its bytes. None gives all of
    /// them.
    pub methods: Option<Vec<(String, Range<usize>)>>,
    /// The byte behind the name, or behind the `}` of its list.
    pub end: usize,
}

/// What a library gives, as its `export.math` names it.
#[derive(Debug, PartialEq, Eq)]
pub struct Exports {
    pub path: PathBuf,
    pub items: Vec<Export>,
}

impl Exports {
    /// Reads the text of the file at `path`.
    pub fn read(text: &str, path: &Path) -> Result<Self, Error> {
        let told = |bytes: Range<usize>, problem: String| {
            Error::new(format!("{}: {problem}", path.display())).placed(Place {
                file: path.to_path_buf(),
                bytes,
            })
        };
        let scanned = scan(text, Origin::Program);
        if let Some(error) = scanned.error {
            return Err(Error::new(format!(
                "{}: {}",
                path.display(),
                error.message()
            )));
        }
        let mut tokens = scanned
            .tokens
            .into_iter()
            .filter(|token| token.kind != TokenKind::End)
            .peekable();
        let mut items: Vec<Export> = Vec::new();
        while let Some(token) = tokens.next() {
            let TokenKind::Ident(first) = &token.kind else {
                return Err(told(
                    token.range,
                    format!(
                        "{} is no name of a struct, a function or a constant",
                        token.kind
                    ),
                ));
            };
            let mut name = first.clone();
            let mut bytes = token.range.clone();
            // A struct of another library, with methods this one adds.
            if tokens.next_if(|next| next.kind == TokenKind::Dot).is_some() {
                let Some(second) = tokens.next() else {
                    return Err(told(bytes, format!("`{name}.` names no struct")));
                };
                let TokenKind::Ident(owned) = &second.kind else {
                    return Err(told(second.range, format!("`{name}.` names no struct")));
                };
                name = format!("{name}.{owned}");
                bytes.end = second.range.end;
            }
            let mut end = bytes.end;
            let methods = if tokens
                .next_if(|next| next.kind == TokenKind::LeftBrace)
                .is_some()
            {
                let mut methods = Vec::new();
                loop {
                    let Some(method) = tokens.next() else {
                        return Err(told(bytes, format!("the list of `{name}` has no `}}`")));
                    };
                    if method.kind == TokenKind::RightBrace {
                        end = method.range.end;
                        break;
                    }
                    if let TokenKind::Ident(word) = &method.kind {
                        methods.push((word.clone(), method.range));
                        continue;
                    }
                    // The sign of an operator, like `[]=`, is the signs that
                    // touch each other.
                    let mut bytes = method.range.clone();
                    while let Some(next) = tokens.next_if(|next| {
                        next.range.start == bytes.end
                            && !matches!(next.kind, TokenKind::Ident(_) | TokenKind::RightBrace)
                    }) {
                        bytes.end = next.range.end;
                    }
                    let sign = &text[bytes.clone()];
                    if BinaryOp::of_operator(sign).is_none()
                        && Overload::of_operator(sign).is_none()
                    {
                        return Err(told(bytes, format!("`{sign}` is no method of `{name}`")));
                    }
                    methods.push((sign.to_string(), bytes));
                }
                Some(methods)
            } else {
                None
            };
            if items.iter().any(|item| item.name == name) {
                return Err(told(bytes, format!("`{name}` stands twice in {FILE}")));
            }
            items.push(Export {
                name,
                bytes,
                methods,
                end,
            });
        }
        Ok(Self {
            path: path.to_path_buf(),
            items,
        })
    }

    /// The thing of the library named `name` is given.
    pub fn gives(&self, name: &str) -> bool {
        self.items.iter().any(|item| item.name == name)
    }

    /// The place of the name `name` in the file, from 0.
    pub fn rank(&self, name: &str) -> Option<usize> {
        self.items.iter().position(|item| item.name == name)
    }

    /// The method `method` of the struct `owner` is given.
    pub fn gives_method(&self, owner: &str, method: &str) -> bool {
        self.items
            .iter()
            .find(|item| item.name == owner)
            .is_some_and(|item| match &item.methods {
                None => true,
                Some(methods) => methods.iter().any(|(name, _)| name == method),
            })
    }

    /// Where the code of each name starts in `export`, the text the
    /// compiler writes from the file: pairs of a line of the file and a line
    /// of `export`, both from 0, in their order. `source` is the text of the
    /// file. The code of a name starts with the comment above it, and a C
    /// function with the `import C` block it stands in.
    pub fn lines(&self, source: &str, export: &str) -> Vec<(usize, usize)> {
        let scanned = scan(export, Origin::Program);
        let starts: Vec<usize> = once(0)
            .chain(export.match_indices('\n').map(|(at, _)| at + 1))
            .collect();
        let line_of = |byte: usize| starts.partition_point(|start| *start <= byte) - 1;
        // The first token of each line, by its line from 0.
        let mut heads: Vec<(usize, usize)> = Vec::new();
        for (at, token) in scanned.tokens.iter().enumerate() {
            let line = line_of(token.range.start);
            if heads.last().is_none_or(|(last, _)| *last != line) {
                heads.push((line, at));
            }
        }
        let commented: Vec<usize> = scanned
            .comments
            .iter()
            .map(|range| range.start)
            .filter(|start| export[starts[line_of(*start)]..*start].trim().is_empty())
            .map(line_of)
            .collect();
        let token = |at: usize| scanned.tokens.get(at).map(|token| &token.kind);
        let mut pairs = Vec::with_capacity(self.items.len());
        let mut last = 0;
        for item in &self.items {
            let mut parts = item.name.splitn(2, '.');
            let first = parts.next().unwrap_or_default();
            let second = parts.next();
            let names = |at: usize| {
                matches!(token(at), Some(TokenKind::Ident(word)) if word == first)
                    && second.is_none_or(|second| {
                        token(at + 1) == Some(&TokenKind::Dot)
                            && matches!(token(at + 2), Some(TokenKind::Ident(word)) if word == second)
                    })
            };
            let found = heads
                .iter()
                .filter(|(_, at)| names(*at))
                .min_by_key(|(line, at)| (scanned.tokens[*at].pos.column, *line));
            let Some(&(mut line, at)) = found else {
                continue;
            };
            // A C function stands inside its block.
            if scanned.tokens[at].pos.column > 1
                && let Some(&(block, _)) = heads
                    .iter()
                    .rev()
                    .find(|(above, at)| *above < line && token(*at) == Some(&TokenKind::Import))
            {
                line = block;
            }
            while line > 0 && commented.contains(&(line - 1)) {
                line -= 1;
            }
            last = last.max(line);
            pairs.push((source[..item.bytes.start].matches('\n').count(), last));
        }
        pairs
    }

    /// A mistake about the bytes `bytes` of the file.
    pub fn told(&self, bytes: Range<usize>, problem: &str) -> Error {
        Error::new(format!("{}: {problem}", self.path.display())).placed(Place {
            file: self.path.clone(),
            bytes,
        })
    }
}

/// The file as `math fmt` writes it: each name on a line of its own, a
/// list with 1 space around each method, each comment where it stands, and
/// at most 1 empty line between 2 names. None for a text that is no list of
/// names.
pub fn format(text: &str) -> Option<String> {
    let exports = Exports::read(text, Path::new(FILE)).ok()?;
    let scanned = scan(text, Origin::Program);
    let mut pieces: Vec<(usize, usize, String, bool)> = exports
        .items
        .iter()
        .map(|item| {
            let written = match &item.methods {
                None => item.name.clone(),
                Some(methods) if methods.is_empty() => format!("{} {{}}", item.name),
                Some(methods) => {
                    let names: Vec<&str> = methods.iter().map(|(name, _)| name.as_str()).collect();
                    format!("{} {{ {} }}", item.name, names.join(" "))
                }
            };
            (item.bytes.start, item.end, written, false)
        })
        .collect();
    for comment in &scanned.comments {
        let written = text[comment.clone()].trim_end().to_string();
        pieces.push((comment.start, comment.end, written, true));
    }
    pieces.sort_by_key(|(start, ..)| *start);
    let mut out = String::new();
    let mut last = None;
    for (start, end, written, comment) in pieces {
        if let Some(last) = last {
            let lines = text[last..start].matches('\n').count();
            // A comment on the line of a name stays behind it.
            if lines == 0 && comment {
                out.push(' ');
            } else {
                out.push('\n');
                if lines > 1 {
                    out.push('\n');
                }
            }
        }
        out.push_str(&written);
        last = Some(end);
    }
    if last.is_some() {
        out.push('\n');
    }
    Some(out)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn read(text: &str) -> Result<Exports, String> {
        Exports::read(text, Path::new("export.math")).map_err(|error| error.message().to_string())
    }

    #[test]
    fn a_struct_alone_gives_every_method_and_a_list_only_its_own() {
        let exports = read("// what geo gives\nPoint\nShape { area + }\narea\nTAU\n").unwrap();
        assert!(exports.gives("Point") && exports.gives("area") && exports.gives("TAU"));
        assert!(!exports.gives("helper"));
        assert!(exports.gives_method("Point", "length"));
        assert!(exports.gives_method("Shape", "area"));
        assert!(exports.gives_method("Shape", "+"));
        assert!(!exports.gives_method("Shape", "perimeter"));
        assert!(!exports.gives_method("helper", "area"));
    }

    #[test]
    fn a_struct_of_another_library_has_the_library_in_front() {
        let exports = read("geo.Point { far }\nGrid { [] []= == }\n").unwrap();
        assert!(exports.gives_method("geo.Point", "far"));
        assert!(exports.gives_method("Grid", "[]") && exports.gives_method("Grid", "[]="));
    }

    #[test]
    fn a_mistake_in_the_file_is_told_with_its_place() {
        assert_eq!(
            read("Point\nPoint\n").unwrap_err(),
            "export.math: `Point` stands twice in export.math"
        );
        assert_eq!(
            read("Shape { area\n").unwrap_err(),
            "export.math: the list of `Shape` has no `}`"
        );
        assert_eq!(
            read("42\n").unwrap_err(),
            "export.math: `42` is no name of a struct, a function or a constant"
        );
    }

    #[test]
    fn each_name_has_the_line_its_code_starts_on() {
        let source = "area\nPoint { length }\ntoupper\n";
        let export = "area(w: R, h: R) -> R = w * h\n\n// A point.\nPoint { x: R y: R }\n\nPoint {\n    length -> R = 1\n}\n\nimport C {\n    toupper I32 -> I32\n}\n";
        let exports = read(source).unwrap();
        assert_eq!(exports.lines(source, export), [(0, 0), (1, 2), (2, 9)]);
    }

    #[test]
    fn the_file_is_written_1_name_on_a_line() {
        assert_eq!(
            format("// top\nPoint   {length +}  area // the area\n\n\n\nTAU\n").unwrap(),
            "// top\nPoint { length + }\narea // the area\n\nTAU\n"
        );
        assert_eq!(format("main {\n    print(1)\n}\n"), None);
        assert_eq!(
            read("Point { ( }\n").unwrap_err(),
            "export.math: `(` is no method of `Point`"
        );
    }
}

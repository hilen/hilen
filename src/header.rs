//! The header of a library: what the library gives to the code that uses
//! it, as Math code the compiler writes from the source. A struct, a
//! constant, an `import C` block, a template and a small function stand in
//! it as the source has them. A bigger function has only its head, with a
//! body of `..`: its code is in the library file.

use std::collections::HashMap;

use crate::{
    ast::{self, Body, EXPECT, Function, function_type},
    check::World,
    error::{Error, Origin, Pos, Unit},
    format::{Refused, format},
    lexer::{TokenKind, scan},
    number::name_of,
    project::File,
    typed::{Program, Type},
};

/// 1 step of the indent, the one the formatter sets.
const INDENT: &str = "    ";

/// Where a thing stands: its file, its line and its column.
type Place = (usize, usize, usize);

/// The most tokens the body of a function has that the header shows
/// whole, so a program can take the body into its callers.
const SMALL: usize = 64;

struct Writer<'a> {
    checked: &'a Program,
    world: &'a World<'a>,
    files: &'a [File],
    /// The functions the library gives to its users, by where the source
    /// names them. A template is not among them.
    shared: HashMap<Place, usize>,
}

/// Writes the header of the library `name`. `source` is the code of the
/// build and `checked` what the checker made of it, and `files` are the
/// source files of the library.
pub fn write(
    name: &str,
    source: &ast::Program,
    checked: &Program,
    world: &World,
    files: &[File],
) -> Result<String, Error> {
    let shared = checked
        .functions
        .iter()
        .enumerate()
        .filter(|(_, function)| function.shared)
        .filter_map(|(index, function)| Some((place(function.pos)?, index)))
        .collect();
    let writer = Writer {
        checked,
        world,
        files,
        shared,
    };
    let mut pieces: Vec<(Place, String)> = Vec::new();
    for item in &source.structs {
        if let Some((place, text)) = writer.own(item.pos) {
            let whole = &text[item.whole.clone()];
            pieces.push((place, with_comments(text, item.whole.start, "", whole)));
        }
    }
    for item in &source.constants {
        if let Some((place, text)) = writer.own(item.pos) {
            let whole = &text[item.whole.clone()];
            pieces.push((place, with_comments(text, item.whole.start, "", whole)));
        }
    }
    for block in &source.imports {
        if let Some((place, text)) = writer.own(block.pos) {
            let whole = &text[block.whole.clone()];
            pieces.push((place, with_comments(text, block.whole.start, "", whole)));
        }
    }
    let foreign = |function: &&Function| matches!(function.body, Body::Foreign(_));
    for function in source
        .functions
        .iter()
        .filter(|function| !foreign(function))
    {
        if let Some((place, _)) = writer.own(function.pos) {
            pieces.push((place, writer.function(function, "")));
        }
    }
    for block in &source.impls {
        let Some((place, _)) = writer.own(block.target.pos) else {
            continue;
        };
        let target = match &block.target.library {
            Some(library) => format!("{library}.{}", block.target.name),
            None => block.target.name.clone(),
        };
        let mut methods: Vec<String> = block
            .methods
            .iter()
            .map(|method| writer.function(method, INDENT))
            .collect();
        // The word `static` stands in front of the name, below its comments.
        methods.extend(block.statics.iter().map(|function| {
            let text = writer.function(function, INDENT);
            let head = format!("\n{INDENT}{}", function.name);
            match text.find(&head) {
                Some(at) => format!(
                    "{}\n{INDENT}static {}",
                    &text[..at],
                    &text[at + 1 + INDENT.len()..]
                ),
                None => text.replacen(INDENT, &format!("{INDENT}static "), 1),
            }
        }));
        pieces.push((place, format!("{target} {{\n{}\n}}", methods.join("\n\n"))));
    }
    pieces.sort_by_key(|(place, _)| *place);
    let mut text =
        format!("// The header of the library `{name}`. The compiler writes it from the source.\n");
    for (_, piece) in pieces {
        text.push('\n');
        text.push_str(&piece);
        text.push('\n');
    }
    // A header that the formatter refuses is a fault of this writer.
    format(&text).map_err(|refused| {
        let why = match refused {
            Refused::Unparsed(error) => error.describe("the header"),
            Refused::Changed => "the formatter changed its code".to_string(),
        };
        Error::new(format!("the header of `{name}` is no Math code: {why}"))
    })
}

/// The code calls `expect`.
/// The code of a body has at most `SMALL` tokens, and does not call the
/// function `name` it is the body of, which no caller could take in whole.
fn small(code: &str, name: &str) -> bool {
    let tokens = scan(code, Origin::Program).tokens;
    let calls_itself = tokens
        .iter()
        .any(|token| matches!(&token.kind, TokenKind::Ident(word) if word == name));
    tokens.len() <= SMALL && !calls_itself
}

fn expects(code: &str) -> bool {
    let tokens = scan(code, Origin::Program).tokens;
    tokens.windows(2).any(|pair| {
        matches!(&pair[0].kind, TokenKind::Ident(name) if name == EXPECT)
            && pair[1].kind == TokenKind::LeftParen
    })
}

/// Where a place of a source file of the library stands. None for a place
/// in another text.
fn place(pos: Pos) -> Option<Place> {
    match pos.origin {
        Origin::File(file) => Some((file, pos.line, pos.column)),
        Origin::Program | Origin::Library(_) | Origin::Header(_) => None,
    }
}

impl Writer<'_> {
    /// The place of a thing of the library itself and the text it stands
    /// in. None for a thing of another unit.
    fn own(&self, pos: Pos) -> Option<(Place, &str)> {
        let place = place(pos)?;
        Some((place, &self.files.get(place.0)?.text))
    }

    /// A function as the header has it, with the comment above it. Each
    /// line of the comment and the first line of the function start with
    /// `indent`.
    fn function(&self, function: &Function, indent: &str) -> String {
        let Some((place, text)) = self.own(function.pos) else {
            return String::new();
        };
        let head = &text[function.head.clone()];
        let body = &text[function.head.end..function.whole.end];
        let shown = match self.shared.get(&place) {
            // A template: each use makes its own copy from the body.
            None => format!("{head}{body}"),
            Some(&index) => {
                let made = &self.checked.functions[index];
                // The header says what a function gives, also where the
                // source leaves that to the body.
                let gives = if function.result.is_none() && made.result != Type::Unit {
                    format!(" -> {}", self.written(made.result))
                } else {
                    String::new()
                };
                // A failed `expect` names its place in the source of the
                // library, which a copy in the header would not have.
                if small(body, &function.name) && !expects(body) {
                    format!("{head}{gives}{body}")
                } else if made.changing {
                    format!("{head}{gives} {{ self = .. }}")
                } else {
                    format!("{head}{gives} {{ .. }}")
                }
            }
        };
        with_comments(text, function.whole.start, indent, &shown)
    }

    /// A type as the header writes it. The struct of another library has
    /// its library in front of it, so the name means the same struct in
    /// every build that reads the header.
    fn written(&self, ty: Type) -> String {
        let index = match ty {
            Type::Struct(index) => index,
            Type::Bool => return ast::BOOL.to_string(),
            Type::Text => return ast::TEXT.to_string(),
            Type::Array(at) => return format!("[{}]", self.written(self.checked.arrays[at])),
            Type::Dict(at) => {
                let (key, value) = self.checked.dicts[at];
                return format!("[{}: {}]", self.written(key), self.written(value));
            }
            Type::Function(at) => {
                let (takes, gives) = &self.checked.callables[at];
                let one = matches!(takes.as_slice(), [only] if !matches!(only, Type::Function(_)));
                let taken: Vec<String> = takes.iter().map(|ty| self.written(*ty)).collect();
                return function_type(&taken, one, &self.written(*gives));
            }
            Type::Float32 | Type::Whole(_) => return name_of(ty).unwrap_or_default(),
            Type::Handle(at) => {
                let handle = &self.checked.handles[at];
                return match handle.unit {
                    Unit::Library(at) => format!("{}.{}", self.world.library_name(at), handle.name),
                    Unit::Own | Unit::Std => handle.name.clone(),
                };
            }
            Type::Heap(at) => {
                return format!("{}<{}>", ast::HEAP, self.written(self.checked.heaps[at]));
            }
            Type::Weak(at) => {
                return format!("{}<{}>", ast::WEAK, self.written(self.checked.heaps[at]));
            }
            Type::Meta(meta) => return meta.name().to_string(),
            Type::Real | Type::Unit | Type::Unknown | Type::Open(_) | Type::Args(_) => {
                return ast::REAL.to_string();
            }
        };
        let item = &self.checked.structs[index];
        let bare = match item.of.as_slice() {
            // The `Option` of the standard library has its short form.
            [of] if item.name == ast::OPTION && item.unit == Unit::Std => {
                return format!("{}?", self.written(*of));
            }
            // A bare `Result` is the one whose `Ok` holds no value.
            [] | [Type::Unit] => item.name.clone(),
            types => {
                let written: Vec<String> = types.iter().map(|ty| self.written(*ty)).collect();
                format!("{}<{}>", item.name, written.join(", "))
            }
        };
        match item.unit {
            Unit::Library(at) => format!("{}.{bare}", self.world.library_name(at)),
            Unit::Own | Unit::Std => bare,
        }
    }
}

/// A piece of the header with the lines of comment that stand right above
/// it in the source. `start` is the byte of `text` the piece starts at, and
/// each line of the comment and the first line of the piece start with
/// `indent`.
fn with_comments(text: &str, start: usize, indent: &str, piece: &str) -> String {
    let mut shown = String::new();
    for comment in comments_above(text, start) {
        shown.push_str(indent);
        shown.push_str(comment);
        shown.push('\n');
    }
    shown.push_str(indent);
    shown.push_str(piece);
    shown
}

/// The lines of comment right above the line the byte `start` is on, from
/// the top one down. An empty line ends them.
fn comments_above(text: &str, start: usize) -> Vec<&str> {
    let line_start = |end: usize| text[..end].rfind('\n').map_or(0, |at| at + 1);
    let mut found = Vec::new();
    let mut top = line_start(start);
    // A thing that does not start its line has no comment of its own.
    if !text[top..start].trim().is_empty() {
        return found;
    }
    while top > 0 {
        let above = line_start(top - 1);
        let line = text[above..top - 1].trim();
        if !line.starts_with("//") {
            break;
        }
        found.push(line);
        top = above;
    }
    found.reverse();
    found
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_comment_above_a_thing_is_the_lines_right_above_it() {
        let text =
            "// far\n\n// one\n  // two\nthing\n    // inner\n    method\nlast // tail\nsame line";
        let at = |word: &str| text.find(word).unwrap();
        assert_eq!(comments_above(text, at("thing")), ["// one", "// two"]);
        assert_eq!(comments_above(text, at("method")), ["// inner"]);
        assert!(comments_above(text, at("last")).is_empty());
        // The comment on the line above ends that line, it is not above.
        assert!(comments_above(text, at("same")).is_empty());
        assert!(comments_above(text, at("line")).is_empty());
        assert!(comments_above("// top\nx", 7) == ["// top"]);
        assert!(comments_above("x", 0).is_empty());
    }
}

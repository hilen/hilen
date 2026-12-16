//! The export of a library: what the library gives to the code that uses
//! it, as Hilen code the compiler writes from the source. A struct, a
//! constant, an `import C` block, a template and a small function stand in
//! it as the source has them. A bigger function has only its head, with a
//! body of `..`: its code is in the library file.

use std::collections::{HashMap, HashSet};

use crate::{
    ast::{self, Body, EXPECT, Function, function_type},
    check::World,
    error::{Error, Origin, Pos, Unit},
    export::{Exports, FILE},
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

/// The most tokens the body of a function has that the export shows
/// whole, so a program can take the body into its callers.
const SMALL: usize = 64;

struct Writer<'a> {
    checked: &'a Program,
    world: &'a World<'a>,
    files: &'a [File],
    /// The functions the library gives to its users, by where the source
    /// names them. A template is not among them.
    shared: HashMap<Place, usize>,
    exports: &'a Exports,
    /// The names of the structs, functions and constants of the library
    /// that `export.hl` does not give, and of the methods it gives on no
    /// struct.
    private: HashSet<String>,
    private_methods: HashSet<String>,
}

/// The things the source of the library defines, by their names.
#[derive(Default)]
struct Defined {
    /// Every struct, function, constant and C type.
    things: HashSet<String>,
    structs: HashSet<String>,
    /// The methods of each struct, by the name the source gives the
    /// struct, with its library in front for a struct of another library.
    methods: HashMap<String, HashSet<String>>,
}

/// Writes the export of the library `name`: what `exports` gives of it.
/// `source` is the code of the build and `checked` what the checker made
/// of it, and `files` are the source files of the library.
pub fn write(
    name: &str,
    source: &ast::Program,
    checked: &Program,
    world: &World,
    files: &[File],
    exports: &Exports,
) -> Result<String, Error> {
    let shared = checked
        .functions
        .iter()
        .enumerate()
        .filter(|(_, function)| function.shared)
        .filter_map(|(index, function)| Some((place(function.pos)?, index)))
        .collect();
    let mut writer = Writer {
        checked,
        world,
        files,
        shared,
        exports,
        private: HashSet::new(),
        private_methods: HashSet::new(),
    };
    let defined = writer.defined(source);
    writer.check_names(name, &defined)?;
    writer.keep_private(&defined);
    // The pieces stand in the order of `export.hl`, each by the place of
    // its name there, then by its place in the source.
    let rank = |name: &str| exports.rank(name).unwrap_or(usize::MAX);
    let mut pieces: Vec<((usize, Place), String)> = Vec::new();
    for item in source
        .structs
        .iter()
        .filter(|item| exports.gives(&item.name))
    {
        if let Some((place, text)) = writer.own(item.pos) {
            let whole = &text[item.whole.clone()];
            writer.check_struct(item, whole)?;
            let piece = with_comments(text, item.whole.start, "", whole);
            pieces.push(((rank(&item.name), place), piece));
        }
    }
    for item in source
        .constants
        .iter()
        .filter(|item| exports.gives(&item.name))
    {
        if let Some((place, text)) = writer.own(item.pos) {
            let whole = &text[item.whole.clone()];
            writer.only_given(&item.name, whole, item.pos)?;
            let piece = with_comments(text, item.whole.start, "", whole);
            pieces.push(((rank(&item.name), place), piece));
        }
    }
    for (index, block) in source.imports.iter().enumerate() {
        if let Some((place, text)) = writer.own(block.pos)
            && let Some((first, shown)) = writer.import(source, index, text)
        {
            let piece = with_comments(text, block.whole.start, "", &shown);
            pieces.push(((first, place), piece));
        }
    }
    let foreign = |function: &&Function| matches!(function.body, Body::Foreign(_));
    for function in source
        .functions
        .iter()
        .filter(|function| !foreign(function) && exports.gives(&function.name))
    {
        if let Some((place, _)) = writer.own(function.pos) {
            writer.check_function(&function.name, function)?;
            pieces.push((
                (rank(&function.name), place),
                writer.function(function, "")?,
            ));
        }
    }
    for block in &source.impls {
        let Some((place, _)) = writer.own(block.target.pos) else {
            continue;
        };
        let target = target_of(block);
        let given = |function: &&Function| exports.gives_method(&target, &function.name);
        let mut methods = Vec::new();
        for method in block.methods.iter().filter(given) {
            writer.check_function(&format!("{target}.{}", method.name), method)?;
            methods.push(writer.function(method, INDENT)?);
        }
        // The word `static` stands in front of the name, below its comments.
        for function in block.statics.iter().filter(given) {
            writer.check_function(&format!("{target}.{}", function.name), function)?;
            let text = writer.function(function, INDENT)?;
            let head = format!("\n{INDENT}{}", function.name);
            methods.push(match text.find(&head) {
                Some(at) => format!(
                    "{}\n{INDENT}static {}",
                    &text[..at],
                    &text[at + 1 + INDENT.len()..]
                ),
                None => text.replacen(INDENT, &format!("{INDENT}static "), 1),
            });
        }
        if !methods.is_empty() {
            let piece = format!("{target} {{\n{}\n}}", methods.join("\n\n"));
            pieces.push(((rank(&target), place), piece));
        }
    }
    pieces.sort_by_key(|(key, _)| *key);
    let pieces: Vec<String> = pieces.into_iter().map(|(_, piece)| piece).collect();
    let mut text = pieces.join("\n\n");
    if !text.is_empty() {
        text.push('\n');
    }
    // An export that the formatter refuses is a fault of this writer.
    format(&text).map_err(|refused| {
        let why = match refused {
            Refused::Unparsed(error) => error.describe("the export"),
            Refused::Changed => "the formatter changed its code".to_string(),
        };
        Error::new(format!("the export of `{name}` is no Hilen code: {why}"))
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
        Origin::Program | Origin::Library(_) | Origin::Export(_) => None,
    }
}

impl Writer<'_> {
    /// The place of a thing of the library itself and the text it stands
    /// in. None for a thing of another unit.
    fn own(&self, pos: Pos) -> Option<(Place, &str)> {
        let place = place(pos)?;
        Some((place, &self.files.get(place.0)?.text))
    }

    /// A function as the export has it, with the comment above it. Each
    /// line of the comment and the first line of the function start with
    /// `indent`.
    fn function(&self, function: &Function, indent: &str) -> Result<String, Error> {
        let Some((place, text)) = self.own(function.pos) else {
            return Ok(String::new());
        };
        let name = &text[function.head.clone()];
        let head = if function.asynchronous {
            format!("async {name}")
        } else {
            name.to_string()
        };
        let body = &text[function.head.end..function.whole.end];
        let shown = match self.shared.get(&place) {
            // A template: each use makes its own copy from the body.
            None => {
                self.only_given(&function.name, body, function.pos)?;
                format!("{head}{body}")
            }
            Some(&index) => {
                let made = &self.checked.functions[index];
                // The export says what a function gives, also where the
                // source leaves that to the body.
                let gives = if function.result.is_none() && made.result != Type::Unit {
                    format!(" -> {}", self.written(made.result))
                } else {
                    String::new()
                };
                // A failed `expect` names its place in the source of the
                // library, which a copy in the export would not have. A body
                // that names what the library keeps stays in the library.
                if small(body, &function.name)
                    && !expects(body)
                    && self.names_private(body).is_none()
                {
                    format!("{head}{gives}{body}")
                } else {
                    let takes: Vec<_> =
                        made.taking.iter().map(|&i| made.names[i].clone()).collect();
                    let mutates: Vec<_> = (0..made.params)
                        .filter(|&at| made.mutates(at))
                        .map(|at| made.names[at].clone())
                        .collect();
                    let hidden = Body::hidden(made.changing, &takes, &mutates);
                    format!("{head}{gives}{hidden}")
                }
            }
        };
        Ok(with_comments(text, function.whole.start, indent, &shown))
    }

    /// The structs, functions, constants and methods of the library.
    fn defined(&self, source: &ast::Program) -> Defined {
        let mut defined = Defined::default();
        for item in &source.structs {
            if self.own(item.pos).is_some() {
                defined.things.insert(item.name.clone());
                defined.structs.insert(item.name.clone());
            }
        }
        let poses = source
            .constants
            .iter()
            .map(|item| (&item.name, item.pos))
            .chain(source.functions.iter().map(|item| (&item.name, item.pos)));
        for (name, pos) in poses {
            if self.own(pos).is_some() {
                defined.things.insert(name.clone());
            }
        }
        for block in &source.imports {
            if self.own(block.pos).is_some() {
                let handles = block.handles.iter().map(|handle| handle.name.clone());
                defined.things.extend(handles);
            }
        }
        for block in &source.impls {
            if self.own(block.target.pos).is_some() {
                let methods = defined.methods.entry(target_of(block)).or_default();
                let named = block.methods.iter().chain(&block.statics);
                methods.extend(named.map(|function| function.name.clone()));
            }
        }
        defined
    }

    /// Each name of `export.hl` is a thing of the library, and each
    /// method of a list a method of its struct.
    fn check_names(&self, library: &str, defined: &Defined) -> Result<(), Error> {
        for item in &self.exports.items {
            let methods = defined.methods.get(&item.name);
            let other = item.name.contains('.');
            if !defined.things.contains(&item.name) && !(other && methods.is_some()) {
                return Err(self.exports.told(
                    item.bytes.clone(),
                    &format!(
                        "the library `{library}` has no struct, function or constant `{}`",
                        item.name
                    ),
                ));
            }
            let Some(listed) = &item.methods else {
                continue;
            };
            if !other && !defined.structs.contains(&item.name) {
                return Err(self.exports.told(
                    item.bytes.clone(),
                    &format!("`{}` is no struct, so it has no methods to list", item.name),
                ));
            }
            for (method, bytes) in listed {
                if !methods.is_some_and(|methods| methods.contains(method)) {
                    return Err(self.exports.told(
                        bytes.clone(),
                        &format!("`{}` has no method `{method}`", item.name),
                    ));
                }
            }
        }
        Ok(())
    }

    /// Keeps the names of what `export.hl` does not give.
    fn keep_private(&mut self, defined: &Defined) {
        self.private = defined
            .things
            .iter()
            .filter(|name| !self.exports.gives(name))
            .cloned()
            .collect();
        let mut given = HashSet::new();
        let mut hidden = HashSet::new();
        for (owner, methods) in &defined.methods {
            for method in methods {
                if self.exports.gives_method(owner, method) {
                    given.insert(method.clone());
                } else {
                    hidden.insert(method.clone());
                }
            }
        }
        // A method name that 1 struct gives and another keeps may be the
        // given one.
        self.private_methods = hidden.difference(&given).cloned().collect();
    }

    /// The first thing `code` names that the library keeps: a name of its
    /// own, or a method behind a `.`.
    fn names_private(&self, code: &str) -> Option<String> {
        let tokens = scan(code, Origin::Program).tokens;
        tokens.iter().enumerate().find_map(|(at, token)| {
            let TokenKind::Ident(word) = &token.kind else {
                return None;
            };
            let method = at > 0 && tokens[at - 1].kind == TokenKind::Dot;
            let kept = if method {
                self.private_methods.contains(word)
            } else {
                self.private.contains(word)
            };
            kept.then(|| word.clone())
        })
    }

    /// The code of `what`, which the export shows whole, names only what
    /// the library gives.
    fn only_given(&self, what: &str, code: &str, pos: Pos) -> Result<(), Error> {
        match self.names_private(code) {
            Some(kept) => Err(Error::at(
                pos,
                format!(
                    "{FILE} gives `{what}`, but its code names `{kept}`, which {FILE} does not give"
                ),
            )),
            None => Ok(()),
        }
    }

    /// An exported function takes and gives only what the library gives.
    /// The code of a template is checked as its text.
    fn check_function(&self, what: &str, function: &Function) -> Result<(), Error> {
        let Some(&index) = place(function.pos).and_then(|place| self.shared.get(&place)) else {
            return Ok(());
        };
        let made = &self.checked.functions[index];
        let takes = made.locals.iter().take(made.params);
        for (verb, ty) in takes
            .map(|ty| ("takes", *ty))
            .chain([("gives", made.result)])
        {
            if let Some(kept) = self.private_in(ty) {
                return Err(Error::at(
                    function.pos,
                    format!(
                        "`{what}` is exported, but it {verb} a `{kept}`, which {FILE} does not name"
                    ),
                ));
            }
        }
        Ok(())
    }

    /// The fields and the cases of an exported struct hold only what the
    /// library gives. A template struct is checked as its text.
    fn check_struct(&self, item: &ast::Struct, whole: &str) -> Result<(), Error> {
        if !item.types.is_empty() {
            return self.only_given(&item.name, whole, item.pos);
        }
        let Some(made) = self
            .checked
            .structs
            .iter()
            .find(|made| made.unit == Unit::Own && made.name == item.name)
        else {
            return Ok(());
        };
        let fields = made.fields.iter().map(|field| (&field.name, field.ty));
        let cases = made
            .cases
            .iter()
            .flat_map(|case| case.data.iter().map(move |ty| (&case.name, *ty)));
        for (part, ty) in fields.chain(cases) {
            if let Some(kept) = self.private_in(ty) {
                return Err(Error::at(
                    item.pos,
                    format!(
                        "`{}` is exported, but its `{part}` holds a `{kept}`, which {FILE} does not name",
                        item.name
                    ),
                ));
            }
        }
        Ok(())
    }

    /// A struct or a C type of the library in `ty` that it keeps.
    fn private_in(&self, ty: Type) -> Option<String> {
        let checked = self.checked;
        match ty {
            Type::Struct(index) => {
                let item = &checked.structs[index];
                if item.unit == Unit::Own && self.private.contains(&item.name) {
                    return Some(item.name.clone());
                }
                item.of.iter().find_map(|of| self.private_in(*of))
            }
            Type::Array(at) => self.private_in(checked.arrays[at]),
            Type::Dict(at) => {
                let (key, value) = checked.dicts[at];
                self.private_in(key).or_else(|| self.private_in(value))
            }
            Type::Heap(at) | Type::Weak(at) => self.private_in(checked.heaps[at]),
            Type::Function(at) => {
                let (takes, gives) = &checked.callables[at];
                takes
                    .iter()
                    .chain([gives])
                    .find_map(|ty| self.private_in(*ty))
            }
            Type::Handle(at) => {
                let handle = &checked.handles[at];
                (handle.unit == Unit::Own && self.private.contains(&handle.name))
                    .then(|| handle.name.clone())
            }
            _ => None,
        }
    }

    /// The `import C` block at `index` with the C types and functions the
    /// library gives, and the first place in `export.hl` of a name it
    /// gives. None when it gives none of them.
    fn import(&self, source: &ast::Program, index: usize, text: &str) -> Option<(usize, String)> {
        let block = &source.imports[index];
        let of_block = |function: &&Function| matches!(&function.body, Body::Foreign(foreign) if foreign.block == index);
        let all: Vec<&Function> = source.functions.iter().filter(of_block).collect();
        let functions: Vec<&Function> = all
            .iter()
            .copied()
            .filter(|function| self.exports.gives(&function.name))
            .collect();
        let handles: Vec<&ast::CHandle> = block
            .handles
            .iter()
            .filter(|handle| self.exports.gives(&handle.name))
            .collect();
        let first = functions
            .iter()
            .map(|function| function.name.as_str())
            .chain(handles.iter().map(|handle| handle.name.as_str()))
            .filter_map(|name| self.exports.rank(name))
            .min()?;
        let whole = &text[block.whole.clone()];
        if functions.len() == all.len() && handles.len() == block.handles.len() {
            return Some((first, whole.to_string()));
        }
        let open = whole.find('{')?;
        let mut shown = format!("{}\n", &whole[..=open]);
        for handle in handles {
            shown.push_str(&format!("{INDENT}{} = {}\n", handle.name, handle.c_type));
        }
        if let Some(frees) = &block.frees {
            shown.push_str(&format!("{INDENT}{} frees {}\n", frees.name, ast::TEXT));
        }
        for function in functions {
            shown.push_str(&format!("{INDENT}{}\n", &text[function.whole.clone()]));
        }
        shown.push('}');
        Some((first, shown))
    }

    /// A type as the export writes it. The struct of another library has
    /// its library in front of it, so the name means the same struct in
    /// every build that reads the export.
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
                let written: Vec<String> = types
                    .iter()
                    .map(|ty| match ty {
                        Type::Unit => ast::VOID.to_string(),
                        _ => self.written(*ty),
                    })
                    .collect();
                format!("{}<{}>", item.name, written.join(", "))
            }
        };
        match item.unit {
            Unit::Library(at) => format!("{}.{bare}", self.world.library_name(at)),
            Unit::Own | Unit::Std => bare,
        }
    }
}

/// The name of the struct a block of methods is for, with its library in
/// front for a struct of another library.
fn target_of(block: &ast::Impl) -> String {
    match &block.target.library {
        Some(library) => format!("{library}.{}", block.target.name),
        None => block.target.name.clone(),
    }
}

/// A piece of the export with the lines of comment that stand right above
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

//! Explicit code: implicit code with everything the checker finds on its
//! own written out, laid out the way rustfmt lays out Rust. Each explicit
//! text is implicit code too.

mod arms;
mod body;
mod doc;
mod value;

use std::{
    collections::{HashMap, HashSet},
    ops::Range,
};

use self::doc::{Doc, lay, text};
use crate::{
    ast::{
        ANY, Body, Constant, Function, HEAP, Impl, Import, Overload, Program, Struct, TypeName,
        VOID, WEAK,
    },
    check::{Facts, Written},
    error::{Origin, Pos, Unit},
    lexer::{Token, TokenKind, scan},
};

/// The explicit text of 1 source.
pub struct Explicit {
    pub signatures: HashMap<String, String>,
    pub text: String,
    /// Where the code of the lines of the source starts in the text: pairs
    /// of a line of the source and a line of the text, both from 0, in
    /// their order. The lines up to the next pair became the lines of the
    /// text up to the next pair.
    pub starts: Vec<(usize, usize)>,
}

/// The explicit text of the source at `origin`. `program` holds what the
/// source parsed into, and `facts` what the checker found in it.
pub fn write(source: &str, origin: Origin, program: &Program, facts: &Facts) -> Explicit {
    let scanned = scan(source, origin);
    let mut at = HashMap::new();
    let mut words = HashSet::new();
    for (index, token) in scanned.tokens.iter().enumerate() {
        at.insert((token.pos.line, token.pos.column), index);
        if let TokenKind::Ident(word) = &token.kind {
            words.insert(word.clone());
        }
    }
    let comments = scanned
        .comments
        .iter()
        .map(|range| {
            let line = source[..range.start].matches('\n').count() + 1;
            let start = source[..range.start].rfind('\n').map_or(0, |at| at + 1);
            let alone = source[start..range.start].trim().is_empty();
            (line, source[range.clone()].trim_end().to_string(), alone)
        })
        .collect();
    let mut printer = Printer {
        signatures: HashMap::new(),
        source,
        tokens: scanned.tokens,
        at,
        comments,
        next_comment: 0,
        facts,
        program,
        opened: HashSet::new(),
        words,
        gives: None,
        hoisting: HashMap::new(),
        lets: Vec::new(),
        named: HashMap::new(),
        handed: HashSet::new(),
    };
    let doc = printer.program(origin);
    let (mut text, marks) = lay(&doc);
    text.push('\n');
    Explicit {
        text,
        starts: starts(&marks),
        signatures: printer.signatures,
    }
}

/// The pairs of `Explicit::starts` from the marks of the layout, each a
/// line of the source from 1 and a line of the text from 0. A mark that
/// does not go on after the one before in both texts joins it.
fn starts(marks: &[(usize, usize)]) -> Vec<(usize, usize)> {
    let mut starts = vec![(0, 0)];
    for &(source, line) in marks {
        let source = source.saturating_sub(1);
        let Some(&(last_source, last_line)) = starts.last() else {
            continue;
        };
        if source > last_source && line > last_line {
            starts.push((source, line));
        }
    }
    starts
}

/// An item of a source, by where it stands.
enum Item<'a> {
    Struct(&'a Struct),
    Impl(&'a Impl),
    Function(&'a Function),
    Test(&'a Function),
    Constant(&'a Constant),
    Import(usize, &'a Import),
}

pub(super) struct Printer<'a> {
    signatures: HashMap<String, String>,
    source: &'a str,
    tokens: Vec<Token>,
    /// The place of each token in the list, by its line and its column.
    at: HashMap<(usize, usize), usize>,
    /// Each comment by its line, with its text and whether it stands alone
    /// on its line.
    comments: Vec<(usize, String, bool)>,
    /// The first comment not written so far.
    next_comment: usize,
    facts: &'a Facts,
    program: &'a Program,
    /// The places of the functions written in place whose value is being
    /// written now, with their head written already.
    opened: HashSet<Pos>,
    /// Each name the source writes. A name explicit code adds is none of
    /// them.
    words: HashSet<String>,
    /// The type the named function being written gives.
    gives: Option<String>,
    /// The values with no name of the line being written, by their place,
    /// with their types. Each one gets a name and a `let` line in front.
    hoisting: HashMap<Pos, Written>,
    /// The `let` lines of the line being written, in the order its values
    /// are made.
    lets: Vec<Doc>,
    /// The name each value with no name got, by its place.
    named: HashMap<Pos, String>,
    /// The names explicit code added in the function being written.
    handed: HashSet<String>,
}

impl<'a> Printer<'a> {
    fn program(&mut self, origin: Origin) -> Doc {
        let program = self.program;
        let mut items: Vec<(Pos, Item<'a>)> = Vec::new();
        let mine = |pos: Pos| pos.origin == origin;
        for item in &program.structs {
            if mine(item.pos) {
                items.push((item.pos, Item::Struct(item)));
            }
        }
        for block in &program.impls {
            if mine(block.target.pos) {
                items.push((block.target.pos, Item::Impl(block)));
            }
        }
        for function in &program.functions {
            if mine(function.pos) && !matches!(function.body, Body::Foreign(_)) {
                items.push((function.pos, Item::Function(function)));
            }
        }
        for test in &program.tests {
            if mine(test.pos) {
                items.push((test.pos, Item::Test(test)));
            }
        }
        for constant in &program.constants {
            if mine(constant.pos) {
                items.push((constant.pos, Item::Constant(constant)));
            }
        }
        for (index, import) in program.imports.iter().enumerate() {
            if mine(import.pos) {
                items.push((import.pos, Item::Import(index, import)));
            }
        }
        items.sort_by_key(|(pos, _)| (pos.line, pos.column));
        let mut docs = Vec::new();
        let mut last_end = None;
        for (index, (pos, item)) in items.iter().enumerate() {
            if index > 0 {
                docs.push(Doc::Hard);
                // An empty line stands between 2 items only where the source
                // has one, so both sides keep the same lines. A block of
                // methods with none in it has no end to tell, it keeps one.
                match last_end {
                    Some(end) => {
                        if let Some(mark) = self.gap(Some(end), pos.line) {
                            docs.push(mark);
                            docs.push(Doc::Hard);
                        }
                    }
                    None => docs.push(Doc::Hard),
                }
            }
            docs.extend(self.comments_before(pos.line));
            docs.push(Doc::Mark(pos.line));
            docs.push(match item {
                Item::Struct(item) => self.structure(item),
                Item::Impl(block) => self.methods(block),
                Item::Function(function) => self.function(function, None, "", None),
                Item::Test(test) => self.function(test, None, "test ", None),
                Item::Constant(constant) => self.constant(constant),
                Item::Import(index, import) => self.import(*index, import),
            });
            docs.extend(self.trailing(pos.line));
            last_end = match item {
                Item::Struct(item) => Some(self.line_of(item.whole.end)),
                Item::Impl(block) => self.impl_end(block),
                Item::Function(function) | Item::Test(function) => {
                    Some(self.line_of(function.whole.end))
                }
                Item::Constant(constant) => Some(self.line_of(constant.whole.end)),
                Item::Import(_, import) => Some(self.line_of(import.whole.end)),
            };
        }
        docs.extend(self.comments_before(usize::MAX));
        Doc::Group(Some(0), docs)
    }

    /// The comments that stand alone on lines in front of `line`, each on
    /// a line of its own. A blank line between 2 of them, or between the
    /// last one and `line`, stays.
    fn comments_before(&mut self, line: usize) -> Vec<Doc> {
        let mut docs = Vec::new();
        let mut last = None;
        while let Some((at, comment, _)) = self.comments.get(self.next_comment) {
            if *at >= line {
                break;
            }
            if let Some(last) = last
                && last + 1 < *at
            {
                docs.extend([Doc::Mark(last + 1), Doc::Hard]);
            }
            docs.push(Doc::Mark(*at));
            docs.push(text(comment.clone()));
            docs.push(Doc::Hard);
            last = Some(*at);
            self.next_comment += 1;
        }
        // `usize::MAX` takes the comments at the end of the source, which
        // have no code under them.
        if let Some(last) = last
            && last + 1 < line
            && line != usize::MAX
        {
            docs.extend([Doc::Mark(last + 1), Doc::Hard]);
        }
        docs
    }

    /// The comment behind the code of `line`, when it has one.
    fn trailing(&mut self, line: usize) -> Vec<Doc> {
        match self.comments.get(self.next_comment) {
            Some((at, comment, false)) if *at == line => {
                let comment = format!("  {comment}");
                self.next_comment += 1;
                vec![text(comment)]
            }
            _ => Vec::new(),
        }
    }

    /// The text of the token at `pos` as the source has it.
    pub(super) fn token_text(&self, pos: Pos) -> Option<&'a str> {
        let index = self.at.get(&(pos.line, pos.column))?;
        let range = self.tokens[*index].range.clone();
        Some(&self.source[range])
    }

    /// The tokens of the source from the one at `pos` on.
    pub(super) fn tokens_from(&self, pos: Pos) -> &[Token] {
        match self.at.get(&(pos.line, pos.column)) {
            Some(index) => &self.tokens[*index..],
            None => &[],
        }
    }

    /// The source between 2 byte places names the type name `T`.
    fn names_any(&self, bytes: &Range<usize>) -> bool {
        self.tokens.iter().any(|token| {
            bytes.contains(&token.range.start)
                && matches!(&token.kind, TokenKind::Ident(name) if name == ANY)
        })
    }

    pub(super) fn facts(&self) -> &'a Facts {
        self.facts
    }

    /// The type names a struct declares, or `T` when it names it.
    fn struct_types(&self, name: &str) -> Vec<String> {
        if name == HEAP || name == WEAK {
            return vec![ANY.to_string()];
        }
        let Some(item) = self.program.structs.iter().find(|item| item.name == name) else {
            return Vec::new();
        };
        if !item.types.is_empty() {
            return item.types.iter().map(|named| named.name.clone()).collect();
        }
        if self.names_any(&item.whole) {
            return vec![ANY.to_string()];
        }
        Vec::new()
    }

    fn structure(&mut self, item: &Struct) -> Doc {
        let word = if item.cases.is_empty() {
            "struct"
        } else {
            "enum"
        };
        let mut head = format!("{word} {}", item.name);
        let mut types = self.struct_types(&item.name);
        for (name, declared) in types.iter_mut().zip(&item.types) {
            if let Some(default) = &declared.default {
                name.push_str(" = ");
                name.push_str(&type_text(default));
            }
        }
        if !types.is_empty() {
            head.push_str(&format!("<{}>", types.join(", ")));
        }
        if let Some(parent) = &item.parent {
            head.push_str(&format!(": {}", type_text(parent)));
        }
        let mut inside = Vec::new();
        for field in &item.fields {
            inside.push(Doc::Hard);
            inside.extend(self.comments_before(field.pos.line));
            let mut ty = type_text(&field.ty);
            if let Some(details) = &field.details {
                if details.flag {
                    ty = "Flag".to_string();
                } else if details.named {
                    ty = format!("Named<{ty}>");
                }
                if details.default.is_some() {
                    ty.push_str(" = ");
                    ty.push_str(&details.spelling);
                }
            }
            inside.push(text(format!("{}: {ty}", field.name)));
        }
        for case in &item.cases {
            inside.push(Doc::Hard);
            inside.extend(self.comments_before(case.pos.line));
            let mut line = case.name.clone();
            if !case.data.is_empty() {
                let data: Vec<String> = case.data.iter().map(type_text).collect();
                line.push_str(&format!("({})", data.join(" ")));
            }
            inside.push(text(line));
        }
        if item.fields.is_empty() && item.cases.is_empty() {
            return text(format!("{head} {{}}"));
        }
        Doc::Group(
            Some(0),
            vec![
                text(format!("{head} {{")),
                Doc::Nest(inside),
                Doc::Hard,
                text("}"),
            ],
        )
    }

    fn methods(&mut self, block: &Impl) -> Doc {
        let types = self.struct_types(&block.target.name);
        let mut owner = match &block.target.library {
            Some(library) => format!("{library}.{}", block.target.name),
            None => block.target.name.clone(),
        };
        if !types.is_empty() {
            owner.push_str(&format!("<{}>", types.join(", ")));
        }
        let mut inside = Vec::new();
        let mut functions: Vec<(&Function, bool)> = block
            .methods
            .iter()
            .map(|method| (method, false))
            .chain(block.statics.iter().map(|function| (function, true)))
            .collect();
        functions.sort_by_key(|(function, _)| (function.pos.line, function.pos.column));
        let mut last_end = None;
        for (at, (function, is_static)) in functions.into_iter().enumerate() {
            inside.push(Doc::Hard);
            if at > 0 {
                inside.extend(self.gap(last_end, function.pos.line));
                inside.push(Doc::Hard);
            }
            last_end = Some(self.line_of(function.whole.end));
            inside.extend(self.comments_before(function.pos.line));
            let receiver = (!is_static).then_some(owner.as_str());
            let word = if is_static { "static " } else { "" };
            inside.push(self.function(function, receiver, word, Some(&block.target.name)));
        }
        Doc::Group(
            Some(0),
            vec![
                text(format!("impl {owner} {{")),
                Doc::Nest(inside),
                Doc::Hard,
                self.impl_end(block).map_or(Doc::Soft, Doc::Mark),
                text("}"),
            ],
        )
    }

    /// The line of the source the bytes up to `end` end on, from 1.
    fn line_of(&self, end: usize) -> usize {
        let end = end.saturating_sub(1).min(self.source.len());
        self.source[..end].matches('\n').count() + 1
    }

    /// The line of the `}` of a block of methods: the first `}` behind its
    /// last method.
    fn impl_end(&self, block: &Impl) -> Option<usize> {
        let last = block
            .methods
            .iter()
            .chain(&block.statics)
            .map(|function| function.whole.end)
            .max()?;
        self.tokens
            .iter()
            .find(|token| token.range.start >= last && token.kind == TokenKind::RightBrace)
            .map(|token| token.pos.line)
    }

    /// The mark of the lines between a piece of code that ends on the line
    /// `end` and the next one, which starts on the line `next` or on a
    /// comment in front of it. None when the source has no line between.
    fn gap(&self, end: Option<usize>, next: usize) -> Option<Doc> {
        let next = match self.comments.get(self.next_comment) {
            Some((at, _, _)) if *at < next => *at,
            _ => next,
        };
        let end = end?;
        (end + 1 < next).then_some(Doc::Mark(end + 1))
    }

    /// The head and the body of a function. `receiver` is the type of the
    /// `self` of a method, `word` stands in front of `fn`.
    fn function(
        &mut self,
        function: &Function,
        receiver: Option<&str>,
        word: &str,
        owner: Option<&str>,
    ) -> Doc {
        self.named.clear();
        self.handed.clear();
        let mark = Doc::Mark(function.pos.line);
        let mode = if function.asynchronous { "async " } else { "" };
        let mut head = format!("{word}{mode}fn {}", function.name);
        let mut own: Vec<String> = function
            .types
            .iter()
            .map(|named| named.name.clone())
            .collect();
        // A template struct the head names with no `< >` gives the
        // function its type names, which explicit code writes out.
        let mut bare = Vec::new();
        // A head of `[]=` writes the new element, the `b` of a body of
        // Hilen, as the type behind its `->`.
        let element =
            function.name == Overload::IndexMut.written() && matches!(function.body, Body::Code(_));
        let shown = function.params.len() - usize::from(element);
        let mut param_types: Vec<String> = function
            .params
            .iter()
            .map(|param| self.head_type(&param.ty, &mut bare))
            .collect();
        let written_result = if element {
            param_types.pop()
        } else {
            function
                .result
                .as_ref()
                .map(|result| self.head_type(result, &mut bare))
        };
        for name in bare {
            if !own.contains(&name) {
                own.push(name);
            }
        }
        // A function that names `T` is a template, unless the `T` is the
        // one of the struct of its method.
        let of_struct = receiver.is_some_and(|owner| owner.contains('<'))
            || word == "static "
                && self
                    .struct_of(function)
                    .is_some_and(|types| !types.is_empty());
        if !own.is_empty() {
            head.push_str(&format!("<{}>", own.join(", ")));
        } else if !of_struct && self.names_any(&function.head) {
            head.push_str(&format!("<{ANY}>"));
        }
        let mut params = Vec::new();
        if let Some(owner) = receiver {
            let changing = self.facts.changing.contains(&function.pos)
                || matches!(function.body, Body::Hidden { changes: true, .. });
            let written = function.receiver.as_ref();
            let mutable = written.map_or(changing, |receiver| receiver.mutable);
            let ty = written.map_or_else(|| owner.to_string(), |receiver| type_text(&receiver.ty));
            params.push(format!("{}self: {ty}", if mutable { "mut " } else { "" }));
        }
        for (param, ty) in function.params[..shown].iter().zip(param_types) {
            let mutable = param.mutable || self.facts.changed.contains(&param.pos);
            let lent = param.lent || self.facts.lent.contains(&param.pos);
            params.push(format!(
                "{}{}: {}{ty}",
                if mutable { "mut " } else { "" },
                param.name,
                if lent { "&" } else { "" },
            ));
        }
        let mut signature = format!("{head}({})", params.join(", "));
        let mut docs = vec![
            mark,
            text(head),
            self::value::list("(", params.into_iter().map(text).collect(), ")", ","),
        ];
        let result = match written_result {
            Some(result) => Some(result),
            None => match self.facts.gives.get(&function.pos) {
                Some(Written::Is(given)) => Some(given.clone()),
                // A head with a body of `..` writes what it gives.
                _ if matches!(function.body, Body::Hidden { .. } | Body::ImportC) => {
                    Some(VOID.to_string())
                }
                _ => None,
            },
        };
        let gives = result.as_ref().is_some_and(|result| result != VOID);
        if let Some(result) = &result {
            let suffix = format!(" -> {result}");
            signature.push_str(&suffix);
            docs.push(text(suffix));
        }
        let key = match owner {
            Some(owner) => format!("{owner}.{}", function.name),
            None => function.name.clone(),
        };
        self.signatures.insert(key, signature);
        match &function.body {
            Body::Code(block) => {
                docs.push(text(" "));
                let around = self.gives.replace(result.unwrap_or_default());
                docs.push(self.block(block, gives));
                self.gives = around;
            }
            Body::Hidden {
                changes,
                takes,
                mutates,
            } => {
                docs.push(text(Body::hidden(*changes, takes, mutates)));
            }
            Body::ImportC => docs.push(text(" { import C }")),
            Body::Foreign(_) => {}
        }
        Doc::Group(Some(0), docs)
    }

    /// A type in the head of a function, with the type names of a template
    /// struct of the own code that stands with no `< >`, like `Table` for
    /// `Table<Key, Value>`. Those names go into `bare`.
    fn head_type(&self, ty: &TypeName, bare: &mut Vec<String>) -> String {
        use crate::ast::List;
        match &ty.list {
            Some(List::Array(of)) => format!("[{}]", self.head_type(of, bare)),
            Some(List::Dict(key, value)) => {
                format!(
                    "[{}: {}]",
                    self.head_type(key, bare),
                    self.head_type(value, bare)
                )
            }
            Some(List::Function(..)) => type_text(ty),
            None if ty.args.is_empty() && ty.library.is_none() => {
                let own = self
                    .program
                    .structs
                    .iter()
                    .any(|item| item.name == ty.name && item.pos.origin.unit() == Unit::Own);
                let names = self.struct_types(&ty.name);
                let defaults = self.program.structs.iter().any(|item| {
                    item.name == ty.name && item.types.first().is_some_and(|p| p.default.is_some())
                });
                if !own || names.is_empty() || defaults {
                    return type_text(ty);
                }
                bare.extend(names.iter().cloned());
                format!("{}<{}>", ty.name, names.join(", "))
            }
            None => type_text(ty),
        }
    }

    /// The type names of the struct whose block holds the `static`
    /// function, when the program has the struct.
    fn struct_of(&self, function: &Function) -> Option<Vec<String>> {
        let name = function.on_type.as_ref()?;
        Some(self.struct_types(name))
    }

    fn constant(&mut self, constant: &Constant) -> Doc {
        let ty = match &constant.ty {
            Some(ty) => Some(type_text(ty)),
            None => match self.facts.gives.get(&constant.pos) {
                Some(Written::Is(given)) => Some(given.clone()),
                _ => None,
            },
        };
        let head = match ty {
            Some(ty) => format!("const {}: {ty} = ", constant.name),
            None => format!("const {} = ", constant.name),
        };
        Doc::Group(None, vec![text(head), self.value(&constant.value, 0)])
    }

    fn import(&mut self, index: usize, import: &Import) -> Doc {
        let mut head = "import C".to_string();
        if let Some(library) = &import.library {
            head.push_str(&format!(" {library:?}"));
        }
        for header in &import.headers {
            head.push_str(&format!(" <{header}>"));
        }
        let mut inside = Vec::new();
        for handle in &import.handles {
            inside.push(Doc::Hard);
            inside.push(text(format!("{} = {}", handle.name, handle.c_type)));
        }
        if let Some(frees) = &import.frees {
            inside.push(Doc::Hard);
            inside.push(text(format!("{} frees Text", frees.name)));
        }
        let functions = self.program.functions.iter().filter(
            |function| matches!(&function.body, Body::Foreign(foreign) if foreign.block == index),
        );
        for function in functions {
            let Body::Foreign(foreign) = &function.body else {
                continue;
            };
            inside.push(Doc::Hard);
            inside.extend(self.comments_before(function.pos.line));
            if foreign.constant
                && let Some(result) = &function.result
            {
                inside.push(text(format!("{}: {}", function.name, type_text(result))));
                continue;
            }
            let params: Vec<String> = function
                .params
                .iter()
                .zip(&foreign.outs)
                .map(|(param, out)| {
                    let between = if *out { " ->" } else { ":" };
                    format!("{}{between} {}", param.name, type_text(&param.ty))
                })
                .collect();
            // C has no value for nothing, so such a head has no `->`.
            let result = function
                .result
                .as_ref()
                .map_or_else(String::new, |result| format!(" -> {}", type_text(result)));
            inside.push(text(format!(
                "fn {}({}){result}",
                function.name,
                params.join(", ")
            )));
        }
        Doc::Group(
            Some(0),
            vec![
                text(format!("{head} {{")),
                Doc::Nest(inside),
                Doc::Hard,
                text("}"),
            ],
        )
    }
}

/// A type as explicit code writes it.
pub(super) fn type_text(ty: &TypeName) -> String {
    use crate::ast::{ARRAY, DICTIONARY, List};
    match &ty.list {
        Some(List::Array(of)) => format!("{ARRAY}<{}>", type_text(of)),
        Some(List::Dict(key, value)) => {
            format!("{DICTIONARY}<{}, {}>", type_text(key), type_text(value))
        }
        Some(List::Function(takes, gives)) => {
            let one = matches!(takes.as_slice(), [only] if !matches!(only.list, Some(List::Function(..))));
            let taken: Vec<String> = takes.iter().map(type_text).collect();
            crate::ast::function_type(&taken, one, &type_text(gives))
        }
        None => {
            let name = match &ty.library {
                Some(library) => format!("{library}.{}", ty.name),
                None => ty.name.clone(),
            };
            match ty.args.as_slice() {
                [] => name,
                args => {
                    let args: Vec<String> = args.iter().map(type_text).collect();
                    format!("{name}<{}>", args.join(", "))
                }
            }
        }
    }
}

//! Reads the tokens of a source into its index. It never fails: a piece
//! that does not fit is stepped over, so a line that is still being typed
//! keeps what can be known of it.

mod structs;

use std::ops::Range;

use super::{
    body::Body,
    index::{Constant, Function, Index, Local, LocalKind, Role, Struct, Symbol, Ty, Written},
    shelf::Book,
};
use crate::{
    ast::{ANY, ARRAY, BinaryOp, DICTIONARY, FREES, KEY, Overload, PARAM, SECOND, TEST, VALUE},
    lexer::{Token, TokenKind},
    names::starts_capital,
};

pub fn read(tokens: &[Token], index: &mut Index, library: &[Book]) {
    let mut items = Items {
        tokens,
        at: 0,
        index,
        owner: None,
        import: false,
        block: None,
        bodies: Vec::new(),
        values: Vec::new(),
    };
    items.run();
    let Items {
        index,
        bodies,
        values,
        ..
    } = items;
    // The values and the bodies come after every head, so they know a
    // function or a struct that stands below them in the file. What a
    // function gives is read from its body, and that body can call a
    // function below it. So the bodies are read in rounds, each on a copy
    // of the heads, until a round finds no new type. The last copy stays.
    let most = bodies.len() + values.len();
    let mut rounds = 0;
    loop {
        let mut copy = index.clone();
        // The values come first, in their order: a body needs the type of
        // a constant.
        for (constant, value) in &values {
            let found = Body::new(tokens, value.clone(), None, &mut copy, library).value();
            let ty = &mut copy.constants[*constant].ty;
            if ty.is_none() {
                *ty = found;
            }
        }
        for (function, body) in &bodies {
            let found =
                Body::new(tokens, body.clone(), Some(*function), &mut copy, library).statements();
            let function = &mut copy.functions[*function];
            if !function.written && function.result.is_none() {
                function.result = found;
            }
        }
        rounds += 1;
        if typed(&copy) == typed(index) || rounds > most {
            *index = copy;
            return;
        }
        for (old, new) in index.functions.iter_mut().zip(&copy.functions) {
            old.result.clone_from(&new.result);
        }
        for (old, new) in index.constants.iter_mut().zip(&copy.constants) {
            old.ty.clone_from(&new.ty);
        }
    }
}

/// How many functions and constants have their type.
pub fn typed(index: &Index) -> usize {
    let functions = index.functions.iter().filter(|item| item.result.is_some());
    let constants = index.constants.iter().filter(|item| item.ty.is_some());
    functions.count() + constants.count()
}

/// The end of the tokens, where a body with no end yet stops.
fn ends_text(kind: Option<&TokenKind>) -> bool {
    matches!(kind, None | Some(TokenKind::End))
}

/// The operator a token is, when a method can have it as its name.
fn operator(kind: &TokenKind) -> Option<BinaryOp> {
    Some(match kind {
        TokenKind::Plus => BinaryOp::Add,
        TokenKind::Minus => BinaryOp::Subtract,
        TokenKind::Star => BinaryOp::Multiply,
        TokenKind::Slash => BinaryOp::Divide,
        TokenKind::Caret => BinaryOp::Power,
        _ => return None,
    })
}

/// The operator that names a method at the token `at` of `tokens`, with
/// the count of its tokens, like the 3 of `[]=`.
fn operator_at(tokens: &[Token], at: usize) -> Option<(&'static str, usize)> {
    let kind = |ahead: usize| tokens.get(at + ahead).map(|token| &token.kind);
    if let Some(op) = kind(0).and_then(operator) {
        return Some((op.written(), 1));
    }
    Some(match kind(0)? {
        TokenKind::EqualEqual => (Overload::Equal.written(), 1),
        TokenKind::Less => (Overload::Less.written(), 1),
        TokenKind::PlusEquals => (Overload::AddAssign.written(), 1),
        TokenKind::LeftBracket if kind(1) == Some(&TokenKind::RightBracket) => {
            let touches = tokens[at + 1].range.end == tokens.get(at + 2)?.range.start;
            if kind(2) == Some(&TokenKind::Equals) && touches {
                (Overload::IndexMut.written(), 3)
            } else {
                (Overload::Index.written(), 2)
            }
        }
        _ => return None,
    })
}

/// The structs, the constants and the heads of the functions.
struct Items<'a> {
    tokens: &'a [Token],
    at: usize,
    index: &'a mut Index,
    /// The type of the block of methods the walk is in.
    owner: Option<Ty>,
    /// The walk is in an `import C` block.
    import: bool,
    /// The byte behind the `{` of the block of methods the walk is in.
    block: Option<usize>,
    /// The tokens of the body of each function, by its place in the list.
    bodies: Vec<(usize, Range<usize>)>,
    /// The tokens of the value of each constant, by its place in the list.
    values: Vec<(usize, Range<usize>)>,
}

impl<'a> Items<'a> {
    fn kind(&self, at: usize) -> Option<&'a TokenKind> {
        self.tokens.get(at).map(|token| &token.kind)
    }

    fn range(&self, at: usize) -> Range<usize> {
        self.tokens[at].range.clone()
    }

    fn run(&mut self) {
        while let Some(kind) = self.kind(self.at) {
            match kind {
                TokenKind::Import => self.import(),
                // The words of explicit code in front of an item.
                TokenKind::Fn | TokenKind::Struct | TokenKind::Enum | TokenKind::Const => {
                    self.keyword(self.at);
                    self.at += 1;
                }
                TokenKind::Ident(word)
                    if word == TEST && self.kind(self.at + 1) == Some(&TokenKind::Fn) =>
                {
                    self.keyword(self.at);
                    self.at += 1;
                }
                // `impl` holds methods, also where the first one stands
                // left of the name of the type.
                TokenKind::Impl => {
                    self.keyword(self.at);
                    self.at += 1;
                    self.methods();
                }
                _ if self.import && self.alone(self.at) && self.names_type(self.at) => {
                    self.handle();
                }
                _ if self.import
                    && self.starts_line(self.at)
                    && self.names_type(self.at)
                    && self.kind(self.at + 1) == Some(&TokenKind::Equals) =>
                {
                    self.handle();
                    self.skip_rest_of_line();
                }
                TokenKind::Ident(_)
                    if self.import
                        && self.starts_line(self.at)
                        && self.kind(self.at + 1) == Some(&TokenKind::Colon) =>
                {
                    self.c_constant();
                }
                _ if self.import
                    && matches!(self.kind(self.at + 1), Some(TokenKind::Ident(word)) if word == FREES) =>
                {
                    self.at += 3;
                }
                // Every body is stepped over as a whole, so this name
                // with a value stands outside every function.
                _ if self.heads_child(self.at) => self.structure(),
                _ if self.heads_constant(self.at) => self.constant(),
                // Every body is stepped over as a whole, so this `}` ends
                // a block of methods.
                TokenKind::RightBrace => {
                    self.end_block(self.range(self.at).start);
                    self.owner = None;
                    self.import = false;
                    self.at += 1;
                }
                _ if self.heads_block(self.at)
                    && self.holds_methods(self.at, self.declared_end(self.at + 1) + 1) =>
                {
                    self.methods();
                }
                _ if self.heads_block(self.at) => self.structure(),
                _ if self.heads_library_block(self.at)
                    && self.holds_methods(self.at, self.at + 4) =>
                {
                    self.methods();
                }
                _ if self.heads_test(self.at) => self.test(),
                // A function called on the name of the type is kept with
                // the methods of the type.
                TokenKind::Static => {
                    let range = self.range(self.at);
                    self.index.marks.push((range, Role::Keyword));
                    self.at += 1;
                }
                _ if self.heads_function(self.at, self.owner.is_some()) => self.function(),
                _ => self.at += 1,
            }
        }
        self.end_block(usize::MAX);
    }

    /// The block of methods the walk is in ends in front of the byte `end`.
    fn end_block(&mut self, end: usize) {
        if let Some(start) = self.block.take() {
            self.index.methods.push(start..end);
        }
    }

    /// The bytes of a body in braces, whose first token inside is `first`
    /// and whose end `body_end` found at `end`. One with no `}` yet runs to
    /// the next token.
    fn braces(&self, first: usize, end: usize) -> Range<usize> {
        let start = self.range(first - 1).start;
        let stop = if self.kind(end) == Some(&TokenKind::RightBrace) {
            self.range(end).end
        } else {
            self.tokens
                .get(end)
                .map_or(usize::MAX, |token| token.range.start)
        };
        start..stop
    }

    fn keyword(&mut self, at: usize) {
        let range = self.range(at);
        self.index.marks.push((range, Role::Keyword));
    }

    /// The first token of the head of the function whose name is at `at`:
    /// in explicit code the `fn` in front of it, and a `test` or a
    /// `static` in front of that.
    fn head_start(&self, at: usize) -> usize {
        let mut start = at;
        if start > 0 && self.kind(start - 1) == Some(&TokenKind::Fn) {
            start -= 1;
            let test = matches!(self.kind(start.wrapping_sub(1)), Some(TokenKind::Ident(word)) if word == TEST);
            if start > 0 && (test || self.kind(start - 1) == Some(&TokenKind::Static)) {
                start -= 1;
            }
        }
        start
    }

    /// The token at `at` is the first one of its line.
    fn starts_line(&self, at: usize) -> bool {
        let line = |at: usize| self.tokens.get(at).map(|token| token.pos.line);
        let last = |at: usize| self.tokens.get(at).map(|token| token.last_line);
        at == 0 || last(at - 1) < line(at)
    }

    /// The token at `at` stands alone on its line, or with the `}` of its
    /// block behind it.
    fn alone(&self, at: usize) -> bool {
        let next = self.kind(at + 1);
        self.starts_line(at)
            && (self.starts_line(at + 1) || ends_text(next) || next == Some(&TokenKind::RightBrace))
    }

    /// The start of an `import C` block: `import`, `C`, maybe a C library
    /// in quotes, its headers of C in `< >`, and `{`.
    fn import(&mut self) {
        self.owner = None;
        self.at += 1;
        if matches!(self.kind(self.at), Some(TokenKind::Ident(_))) {
            self.at += 1;
        }
        if matches!(self.kind(self.at), Some(TokenKind::Text(_))) {
            self.at += 1;
        }
        while self.kind(self.at) == Some(&TokenKind::Less) {
            while !matches!(
                self.kind(self.at),
                Some(TokenKind::Greater | TokenKind::LeftBrace) | None
            ) {
                self.at += 1;
            }
            if self.kind(self.at) == Some(&TokenKind::Greater) {
                self.at += 1;
            }
        }
        if self.kind(self.at) == Some(&TokenKind::LeftBrace) {
            self.at += 1;
            self.import = true;
        }
    }

    /// Steps over the rest of the line, like the C type of a handle.
    fn skip_rest_of_line(&mut self) {
        while self.kind(self.at).is_some()
            && !self.starts_line(self.at)
            && self.kind(self.at) != Some(&TokenKind::RightBrace)
        {
            self.at += 1;
        }
    }

    /// A constant of C, like `SQLITE_TRANSIENT: Destructor`. The program
    /// holds it as a C function that takes no value.
    fn c_constant(&mut self) {
        let range = self.range(self.at);
        let name = match self.kind(self.at) {
            Some(TokenKind::Ident(name)) => name.clone(),
            _ => String::new(),
        };
        self.index
            .name(&range, Symbol::Function(name.clone()), Role::Constant);
        self.at += 2;
        let result = self.type_name();
        self.index.functions.push(Function {
            name,
            header: range.clone(),
            range,
            owner: None,
            on_type: false,
            types: Vec::new(),
            result,
            written: true,
            locals: Vec::new(),
            test: false,
        });
        self.skip_rest_of_line();
    }

    fn handle(&mut self) {
        let range = self.range(self.at);
        if let Some(TokenKind::Ident(name)) = self.kind(self.at) {
            let symbol = Symbol::Type(Ty::Struct(name.clone()));
            self.index.name(&range, symbol, Role::Type);
            self.index.structs.push(Struct {
                name: name.clone(),
                whole: range.clone(),
                range,
                types: Vec::new(),
                parent: None,
                fields: Vec::new(),
                cases: Vec::new(),
            });
        }
        self.at += 1;
    }

    /// The token at `at` can be the name of a function: a name with a
    /// small first letter, or for a method an operator.
    fn names_function(&self, at: usize, method: bool) -> bool {
        match self.kind(at) {
            Some(TokenKind::Ident(name)) => !starts_capital(name),
            Some(_) => method && operator_at(self.tokens, at).is_some(),
            None => false,
        }
    }

    /// A type stands at `at`: a name with a capital first letter.
    fn names_type(&self, at: usize) -> bool {
        matches!(self.kind(at), Some(TokenKind::Ident(name)) if starts_capital(name))
    }

    /// How many tokens the name of the type at `at` takes: 1, 3 with a
    /// library in front of it, like `geo.Point`, or up to the `]` of an
    /// array or a dictionary type, like `[R]`. None when no type starts
    /// there.
    fn type_len(&self, at: usize) -> Option<usize> {
        if self.names_type(at) {
            return Some(1);
        }
        if self.kind(at) == Some(&TokenKind::LeftBracket) {
            let mut depth = 0_usize;
            let mut end = at;
            loop {
                match self.kind(end)? {
                    TokenKind::LeftBracket => depth += 1,
                    TokenKind::RightBracket if depth == 1 => return Some(end - at + 1),
                    TokenKind::RightBracket => depth -= 1,
                    _ => {}
                }
                end += 1;
            }
        }
        let small = matches!(self.kind(at), Some(TokenKind::Ident(name)) if !starts_capital(name));
        let dotted = small && self.kind(at + 1) == Some(&TokenKind::Dot) && self.names_type(at + 2);
        dotted.then_some(3)
    }

    /// A struct or the methods of one start at `at`: a name with a capital
    /// first letter, maybe its declared type names, and a `{`. No keyword
    /// marks either.
    fn heads_block(&self, at: usize) -> bool {
        self.names_type(at) && self.kind(self.declared_end(at + 1)) == Some(&TokenKind::LeftBrace)
    }

    /// The token behind the `< >` of declared type names that starts at
    /// `at`, like the `<Key, Value>` of `Table<Key, Value>`. With no such
    /// `< >` it is `at` itself.
    fn declared_end(&self, at: usize) -> usize {
        if self.kind(at) != Some(&TokenKind::Less) {
            return at;
        }
        let mut end = at + 1;
        loop {
            if !matches!(self.kind(end), Some(TokenKind::Ident(_))) {
                return at;
            }
            match self.kind(end + 1) {
                Some(TokenKind::Comma) => end += 2,
                Some(TokenKind::Greater) => return end + 2,
                _ => return at,
            }
        }
    }

    /// Steps over the declared type names that start at the walk, each
    /// marked as one, and gives them.
    fn declare(&mut self) -> Vec<String> {
        let end = self.declared_end(self.at);
        let mut names = Vec::new();
        while self.at < end {
            if let Some(TokenKind::Ident(name)) = self.kind(self.at) {
                let range = self.range(self.at);
                self.index.declare_type_name(name, range);
                names.push(name.clone());
            }
            self.at += 1;
        }
        names
    }

    /// The methods of a struct of a library can start at `at`: its name
    /// with the library in front of it and a `{`, like `geo.Point {`.
    fn heads_library_block(&self, at: usize) -> bool {
        matches!(self.kind(at), Some(TokenKind::Ident(_)))
            && self.type_len(at) == Some(3)
            && self.kind(at + 3) == Some(&TokenKind::LeftBrace)
    }

    /// A constant starts at `at`: a name with a capital first letter and
    /// a `=` or a `:` behind it. No keyword marks it.
    fn heads_constant(&self, at: usize) -> bool {
        let follows = matches!(
            self.kind(at + 1),
            Some(TokenKind::Equals | TokenKind::Colon)
        );
        self.names_type(at) && follows
    }

    /// The block whose name stands at `name` holds methods: a function
    /// starts in it before a field does. A field is a name with a `:`
    /// behind it. A block with no `}` yet ends in front of the first line
    /// that starts no further right than its name. `inside` is the first
    /// token behind its `{`.
    fn holds_methods(&self, name: usize, inside: usize) -> bool {
        let column = self.tokens[name].pos.column;
        let mut at = inside;
        loop {
            let outside = self.starts_line(at)
                && self
                    .tokens
                    .get(at)
                    .is_some_and(|token| token.pos.column <= column);
            match (self.kind(at), self.kind(at + 1)) {
                (Some(TokenKind::Ident(_)), Some(TokenKind::Colon))
                | (Some(TokenKind::RightBrace), _) => return false,
                (kind, _) if ends_text(kind) || outside => return false,
                _ if self.heads_function(at, true) => return true,
                _ => at += 1,
            }
        }
    }

    /// A `->` or a body stands at `at`: a `{`, or a `=` with 1 value.
    fn starts_body(&self, at: usize) -> bool {
        matches!(
            self.kind(at),
            Some(TokenKind::LeftBrace | TokenKind::Arrow | TokenKind::Equals)
        )
    }

    /// The token at `at` is the last one of its line.
    fn ends_line(&self, at: usize) -> bool {
        ends_text(self.kind(at + 1)) || self.starts_line(at + 1)
    }

    /// The token behind the type that starts at `at`: behind its name, or
    /// behind the `>` of its `< >`. The flag says that a `>=` ended the
    /// type, which is its `>` and the `=` of a body. None when no type
    /// starts there.
    fn behind_type(&self, at: usize) -> Option<(usize, bool)> {
        let mut end = at + self.type_len(at)?;
        let mut open = 0_usize;
        loop {
            match self.kind(end) {
                Some(TokenKind::Less) => open += 1,
                Some(TokenKind::Greater) if open > 0 => open -= 1,
                Some(TokenKind::GreaterEqual) if open == 1 => return Some((end + 1, true)),
                Some(TokenKind::Ident(_) | TokenKind::Comma) if open > 0 => {}
                // The `?` of an optional type, like `R?`, belongs to it.
                Some(TokenKind::Question) => {}
                // The type ends here, also one with no `>` yet.
                _ => return Some((end, false)),
            }
            end += 1;
        }
    }

    /// The head of a function that takes 1 value goes on at `at`: the type
    /// of the value, then a `->` or the body. A C function has no body, its
    /// head ends with its line.
    fn takes_one(&self, at: usize) -> bool {
        self.behind_type(at)
            .is_some_and(|(end, body)| body || self.starts_body(end) || self.ends_line(end - 1))
    }

    /// A function starts at `at`, where no body is open: its name, then
    /// its parameters, a `->` or its body. No keyword marks it. `method`
    /// says the name can be an operator.
    fn heads_function(&self, at: usize, method: bool) -> bool {
        // An operator like `[]=` takes several tokens.
        let name = match self.kind(at) {
            Some(TokenKind::Ident(_)) => 1,
            _ => operator_at(self.tokens, at).map_or(1, |(_, count)| count),
        };
        let head = self.declared_end(at + name);
        let follows = self.kind(head) == Some(&TokenKind::LeftParen) || self.starts_body(head);
        self.names_function(at, method) && (follows || self.takes_one(head))
    }

    /// A test starts at `at`: the word `test`, a small name and a `{`,
    /// outside every block.
    fn heads_test(&self, at: usize) -> bool {
        let word = matches!(self.kind(at), Some(TokenKind::Ident(word)) if word == TEST);
        let named =
            matches!(self.kind(at + 1), Some(TokenKind::Ident(name)) if !starts_capital(name));
        self.owner.is_none()
            && !self.import
            && word
            && named
            && self.kind(at + 2) == Some(&TokenKind::LeftBrace)
    }

    /// A function starts at `at`, inside a piece that is open and whose
    /// head stands at `column`. A head with a typed parameter, like
    /// `area(width: R`, starts one anywhere: no call reads like that. A
    /// head with no `(`, like `main {`, `double R {` or `double R =`,
    /// starts one when it is the first piece of a line that starts no
    /// further right than `column`: no statement starts there. A struct,
    /// a block of methods and a constant are taken the same way, only
    /// while the piece has no end, as `closed` says: a struct value reads
    /// like the first 2.
    fn interrupts(&self, at: usize, column: usize, closed: bool) -> bool {
        let named = self.names_function(at, self.owner.is_some());
        let next = (self.kind(at + 1), self.kind(at + 2), self.kind(at + 3));
        let declares = matches!(
            next,
            (
                Some(TokenKind::LeftParen),
                Some(TokenKind::Ident(_)),
                Some(TokenKind::Colon)
            )
        );
        if named && declares {
            return true;
        }
        if !self.starts_line(at) || self.tokens[at].pos.column > column {
            return false;
        }
        let bare = self.starts_body(at + 1) || self.takes_one(at + 1);
        let block = self.heads_block(at) || self.heads_library_block(at);
        (named && bare) || self.heads_test(at) || (!closed && (block || self.heads_constant(at)))
    }

    /// The type at this token, with what stands in its `< >`, if a name
    /// stands here.
    fn written(&mut self) -> Option<Written> {
        let written = self
            .index
            .written_type(self.tokens, self.at, self.tokens.len())?;
        self.at = written.next;
        Some(written)
    }

    /// The type at this token that is no function, if one stands here.
    fn plain(&mut self) -> Option<Written> {
        let written = self
            .index
            .plain_type(self.tokens, self.at, self.tokens.len())?;
        self.at = written.next;
        Some(written)
    }

    fn type_name(&mut self) -> Option<Ty> {
        self.written().map(|written| written.ty)
    }

    /// The token behind the last one of a body in `{ }` whose first token
    /// stands at `first`: the `}` that ends it. A body with no end yet
    /// runs to the end of the tokens, but stops in front of the next
    /// function, struct or block of methods, which no keyword marks, see
    /// `interrupts`. So it takes nothing of what stands below it. `column`
    /// is where the head of the body stands.
    fn body_end(&self, first: usize, column: usize) -> usize {
        let mut depth = 1_usize;
        let mut end = first;
        while !ends_text(self.kind(end)) {
            match self.kind(end) {
                Some(TokenKind::LeftBrace) => depth += 1,
                Some(TokenKind::RightBrace) => {
                    depth -= 1;
                    if depth == 0 {
                        break;
                    }
                }
                _ => {}
            }
            end += 1;
        }
        let closed = self.kind(end) == Some(&TokenKind::RightBrace);
        (first..end)
            .find(|at| self.interrupts(*at, column, closed))
            .unwrap_or(end)
    }

    /// The token behind the last one of a value that starts at `first`: a
    /// body behind a `=`, or the value of a constant. The value ends with its
    /// line, and a line that ends inside a `(` or a `{` of it goes on.
    /// `column` is where the head stands: with a bracket that has no end
    /// yet the value stops in front of the next function, like `body_end`
    /// says.
    fn line_end(&self, first: usize, column: usize) -> usize {
        let mut depth = 0_usize;
        let mut end = first;
        while !ends_text(self.kind(end)) {
            if depth == 0 && self.starts_line(end) {
                break;
            }
            match self.kind(end) {
                Some(TokenKind::LeftParen | TokenKind::LeftBrace) => depth += 1,
                Some(TokenKind::RightParen | TokenKind::RightBrace) if depth == 0 => break,
                Some(TokenKind::RightParen | TokenKind::RightBrace) => depth -= 1,
                _ => {}
            }
            end += 1;
        }
        (first..end)
            .find(|at| self.interrupts(*at, column, depth == 0))
            .unwrap_or(end)
    }

    /// The methods of a struct, from its name on. `heads_block` saw the
    /// name and the `{`. The block of the class `Array` or `Dictionary`
    /// is for the list type with its type names, unless its `< >` writes
    /// the types.
    fn methods(&mut self) {
        let param = |name: &str| Box::new(Ty::Param(name.to_string()));
        let range = self.range(self.at);
        self.end_block(range.start);
        self.owner = match self.type_name() {
            Some(Ty::Struct(name)) if name == ARRAY => Some(Ty::Array(param(ANY))),
            // No `< >` declares `K` and `V`, so the name of the class does.
            Some(Ty::Struct(name)) if name == DICTIONARY => {
                for known in [KEY, VALUE] {
                    self.index
                        .type_names
                        .push((known.to_string(), range.clone()));
                }
                Some(Ty::Dict(param(KEY), param(VALUE)))
            }
            owner => owner,
        };
        self.block = self.tokens.get(self.at).map(|token| token.range.end);
        self.at += 1;
    }

    /// A constant, from its name on: a name outside every function with
    /// its value. `heads_constant` saw that one starts here.
    fn constant(&mut self) {
        let start = self.range(self.at).start;
        let column = self.tokens[self.at].pos.column;
        let Some(TokenKind::Ident(name)) = self.kind(self.at) else {
            return;
        };
        let range = self.range(self.at);
        self.at += 1;
        self.index
            .name(&range, Symbol::Constant(name.clone()), Role::Constant);
        let mut ty = None;
        // A `>=` ended the type: it holds the `=` of the value.
        let mut equals = false;
        if self.kind(self.at) == Some(&TokenKind::Colon) {
            self.at += 1;
            let written = self.written();
            equals = written.as_ref().is_some_and(|written| written.equals);
            ty = written.map(|written| written.ty);
        }
        let mut whole = start..self.range(self.at - 1).end - usize::from(equals);
        if equals || self.kind(self.at) == Some(&TokenKind::Equals) {
            let first = if equals { self.at } else { self.at + 1 };
            let end = self.line_end(first, column);
            self.values.push((self.index.constants.len(), first..end));
            whole.end = self.range(end - 1).end;
            self.at = end;
        }
        self.index.constants.push(Constant {
            name: name.clone(),
            range,
            whole,
            ty,
        });
    }

    /// A function, from its name on. `heads_function` saw that one starts
    /// here.
    fn function(&mut self) {
        let range = self.range(self.at);
        let start = self.head_start(self.at);
        let column = self.tokens[start].pos.column;
        let number = self.index.functions.len();
        let after_static = self.at > 0 && self.kind(self.at - 1) == Some(&TokenKind::Static);
        let on_type = after_static || self.kind(start) == Some(&TokenKind::Static);
        let test = matches!(self.kind(start), Some(TokenKind::Ident(word)) if word == TEST);
        let name = match self.kind(self.at) {
            Some(TokenKind::Ident(name)) => {
                let symbol = match self.owner.as_ref().and_then(Ty::owner) {
                    Some(owner) => Symbol::Method {
                        owner: owner.to_string(),
                        name: name.clone(),
                    },
                    None => Symbol::Function(name.clone()),
                };
                self.index.name(&range, symbol, Role::Function);
                name.clone()
            }
            // A method that says what an operator does, like `+ C { .. }`. A
            // operator is no name, so it has no color and no place to jump to.
            _ => match operator_at(self.tokens, self.at) {
                Some((written, count)) => {
                    self.at += count - 1;
                    written.to_string()
                }
                None => String::new(),
            },
        };
        self.at += 1;
        let types = self.declare();
        let mut function = Function {
            name,
            header: range.clone(),
            range,
            owner: self.owner.clone(),
            on_type,
            types,
            result: None,
            written: false,
            locals: Vec::new(),
            test,
        };
        // A `>=` ended the last type of the head: it holds the `=` of a
        // body.
        let mut equals = false;
        if self.kind(self.at) == Some(&TokenKind::LeftParen) {
            self.at += 1;
            loop {
                match (self.kind(self.at), self.kind(self.at + 1)) {
                    // Explicit code writes `mut` in front of a parameter
                    // the function changes, and the `self` of a method
                    // with its type.
                    (Some(TokenKind::Mut), _) => {
                        self.keyword(self.at);
                        self.at += 1;
                    }
                    (Some(TokenKind::SelfValue), Some(TokenKind::Colon)) => {
                        self.keyword(self.at);
                        self.at += 2;
                        self.type_name();
                    }
                    // C gives a value back through a parameter with a `->`.
                    (Some(TokenKind::Ident(param)), Some(TokenKind::Colon | TokenKind::Arrow)) => {
                        let range = self.range(self.at);
                        self.at += 2;
                        let symbol = Symbol::Local {
                            function: number,
                            name: param.clone(),
                        };
                        self.index.name(&range, symbol, Role::Parameter);
                        let ty = self.type_name();
                        function.locals.push(Local {
                            name: param.clone(),
                            range,
                            ty,
                            kind: LocalKind::Parameter,
                        });
                    }
                    (Some(TokenKind::Comma), _) => self.at += 1,
                    (Some(TokenKind::RightParen), _) => {
                        self.at += 1;
                        break;
                    }
                    _ => break,
                }
            }
        } else if self.takes_one(self.at) {
            // The parameter has no name in the head, so it is defined
            // where its type stands.
            let range = self.range(self.at);
            let written = self.plain();
            equals = written.as_ref().is_some_and(|written| written.equals);
            function.locals.push(Local {
                name: PARAM.to_string(),
                range,
                ty: written.map(|written| written.ty),
                kind: LocalKind::Parameter,
            });
        }
        if !equals && self.kind(self.at) == Some(&TokenKind::Arrow) {
            self.at += 1;
            let written = self.written();
            equals = written.as_ref().is_some_and(|written| written.equals);
            function.result = written.map(|written| written.ty);
            function.written = true;
        }
        // A body of Math of `[]=` gets the new element as `b`, and gives
        // nothing.
        let import_c = self.kind(self.at) == Some(&TokenKind::LeftBrace)
            && self.kind(self.at + 1) == Some(&TokenKind::Import);
        if function.name == Overload::IndexMut.written() && !import_c {
            function.locals.push(Local {
                name: SECOND.to_string(),
                range: function.header.clone(),
                ty: function.result.take(),
                kind: LocalKind::Parameter,
            });
        }
        function.header.end = self.range(self.at - 1).end - usize::from(equals);
        let body = !equals && self.kind(self.at) == Some(&TokenKind::LeftBrace);
        let value = equals || self.kind(self.at) == Some(&TokenKind::Equals);
        self.index.functions.push(function);
        // A body behind a `=` is 1 value, and ends with its line.
        if value {
            let first = if equals { self.at } else { self.at + 1 };
            let end = self.line_end(first, column);
            let start = self.range(self.at).start;
            let stop = if end > first {
                self.range(end - 1).end
            } else {
                start
            };
            self.index.bodies.push(start..stop);
            self.bodies.push((number, first..end));
            self.at = end;
            return;
        }
        if !body {
            return;
        }
        let first = self.at + 1;
        let end = self.body_end(first, column);
        let bytes = self.braces(first, end);
        self.index.bodies.push(bytes);
        // A body of `{ import C }` is C of the standard library, and gives
        // no value of Math.
        let import_c = end == first + 2
            && self.kind(first) == Some(&TokenKind::Import)
            && matches!(self.kind(first + 1), Some(TokenKind::Ident(word)) if word == "C");
        if import_c {
            self.keyword(first);
        } else {
            self.bodies.push((number, first..end));
        }
        // The `}` of a body that has its end is stepped over with it.
        let closed = self.kind(end) == Some(&TokenKind::RightBrace);
        self.at = if closed { end + 1 } else { end };
    }

    /// A test, from the word `test` on. `heads_test` saw that one starts
    /// here. Its body is read like the one of a function that takes no
    /// value, and no code can call it.
    fn test(&mut self) {
        let word = self.range(self.at);
        let column = self.tokens[self.at].pos.column;
        let Some(TokenKind::Ident(name)) = self.kind(self.at + 1) else {
            return;
        };
        let range = self.range(self.at + 1);
        self.index.marks.push((word.clone(), Role::Keyword));
        self.index.marks.push((range.clone(), Role::Function));
        let number = self.index.functions.len();
        self.index.functions.push(Function {
            name: name.clone(),
            header: word.start..range.end,
            range,
            owner: None,
            on_type: false,
            types: Vec::new(),
            result: None,
            written: false,
            locals: Vec::new(),
            test: true,
        });
        let first = self.at + 3;
        let end = self.body_end(first, column);
        let bytes = self.braces(first, end);
        self.index.bodies.push(bytes);
        self.bodies.push((number, first..end));
        let closed = self.kind(end) == Some(&TokenKind::RightBrace);
        self.at = if closed { end + 1 } else { end };
    }
}

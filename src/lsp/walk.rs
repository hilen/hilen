//! Reads the tokens of a source into its index. It never fails: a piece
//! that does not fit is stepped over, so a line that is still being typed
//! keeps what can be known of it.

use std::ops::Range;

use super::{
    body::Body,
    index::{Constant, Field, Function, Index, Local, LocalKind, Role, Struct, Symbol, Ty},
    shelf::Book,
};
use crate::{
    ast::BinaryOp,
    lexer::{Token, TokenKind},
    names::starts_capital,
};

pub fn read(tokens: &[Token], index: &mut Index, library: &[Book]) {
    let mut items = Items {
        tokens,
        at: 0,
        index,
        owner: None,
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
fn typed(index: &Index) -> usize {
    let functions = index.functions.iter().filter(|item| item.result.is_some());
    let constants = index.constants.iter().filter(|item| item.ty.is_some());
    functions.count() + constants.count()
}

/// A piece that can only stand outside every function, so a body with no
/// end yet stops in front of it.
fn starts_item(kind: Option<&TokenKind>) -> bool {
    matches!(kind, None | Some(TokenKind::End | TokenKind::Impl))
}

/// The sign a token is, when a method can have it as its name.
fn sign(kind: &TokenKind) -> Option<BinaryOp> {
    Some(match kind {
        TokenKind::Plus => BinaryOp::Add,
        TokenKind::Minus => BinaryOp::Subtract,
        TokenKind::Star => BinaryOp::Multiply,
        TokenKind::Slash => BinaryOp::Divide,
        TokenKind::Caret => BinaryOp::Power,
        _ => return None,
    })
}

/// The structs, the constants and the heads of the functions.
struct Items<'a> {
    tokens: &'a [Token],
    at: usize,
    index: &'a mut Index,
    /// The type of the `impl` block the walk is in.
    owner: Option<Ty>,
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

    fn keyword(&mut self) {
        self.index.marks.push((self.range(self.at), Role::Keyword));
        self.at += 1;
    }

    fn run(&mut self) {
        while let Some(kind) = self.kind(self.at) {
            match kind {
                TokenKind::Impl => self.implementation(),
                // Every body is stepped over as a whole, so this `let`
                // stands outside every function.
                TokenKind::Let => self.constant(),
                // Every body is stepped over as a whole, so this `}` ends
                // an `impl` block.
                TokenKind::RightBrace => {
                    self.owner = None;
                    self.at += 1;
                }
                _ if self.heads_struct(self.at) => self.structure(),
                _ if self.heads_function(self.at) => self.function(),
                _ => self.at += 1,
            }
        }
    }

    /// The token at `at` is the first one of its line.
    fn starts_line(&self, at: usize) -> bool {
        let line = |at: usize| self.tokens.get(at).map(|token| token.pos.line);
        at == 0 || line(at - 1) < line(at)
    }

    /// The token at `at` can be the name of a function: a name with a
    /// small first letter, or in an `impl` a sign.
    fn names_function(&self, at: usize) -> bool {
        match self.kind(at) {
            Some(TokenKind::Ident(name)) => !starts_capital(name),
            Some(kind) => self.owner.is_some() && sign(kind).is_some(),
            None => false,
        }
    }

    /// A struct starts at `at`: a name with a capital first letter and a
    /// `{`. No keyword marks it.
    fn heads_struct(&self, at: usize) -> bool {
        let named = matches!(self.kind(at), Some(TokenKind::Ident(name)) if starts_capital(name));
        named && self.kind(at + 1) == Some(&TokenKind::LeftBrace)
    }

    /// A function starts at `at`, where no body is open: its name, then
    /// its parameters, a `->` or its body. No keyword marks it.
    fn heads_function(&self, at: usize) -> bool {
        let next = self.kind(at + 1);
        let follows = matches!(
            next,
            Some(TokenKind::LeftParen | TokenKind::LeftBrace | TokenKind::Arrow)
        );
        self.names_function(at) && follows
    }

    /// A function starts at `at`, inside a piece that is open and whose
    /// head stands at `column`. A head with a typed parameter, like
    /// `area(width: R`, starts one anywhere: no call reads like that. A
    /// head with no parameters, like `main {`, starts one when it is the
    /// first piece of a line that starts no further right than `column`:
    /// no statement starts like that. A struct is taken the same way,
    /// only while the piece has no end, as `closed` says: a struct value
    /// reads like it.
    fn interrupts(&self, at: usize, column: usize, closed: bool) -> bool {
        let named = self.names_function(at);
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
        let bare = matches!(next.0, Some(TokenKind::LeftBrace | TokenKind::Arrow));
        (named && bare) || (!closed && self.heads_struct(at))
    }

    /// The name at this token as a type, if a name stands here.
    fn type_name(&mut self) -> Option<Ty> {
        let Some(TokenKind::Ident(name)) = self.kind(self.at) else {
            return None;
        };
        let range = self.range(self.at);
        self.at += 1;
        Some(self.index.type_at(name, range))
    }

    /// The token behind the last one of a piece that starts at `first`: a
    /// body up to the `}` that ends it, or a value up to its `;`. A piece
    /// with no end yet stops in front of the next piece that only stands
    /// outside a function. `depth` is how many `{` are open at `first`.
    fn end_of(&self, first: usize, mut depth: usize) -> usize {
        let value = depth == 0;
        let mut at = first;
        while !starts_item(self.kind(at)) {
            match self.kind(at) {
                Some(TokenKind::LeftBrace) => depth += 1,
                Some(TokenKind::RightBrace) if depth > 0 => {
                    depth -= 1;
                    if depth == 0 && !value {
                        break;
                    }
                }
                Some(TokenKind::Semicolon) if depth == 0 => break,
                // No value holds a `let`, so this one starts the next constant.
                Some(TokenKind::Let) if depth == 0 && value => break,
                _ => {}
            }
            at += 1;
        }
        at
    }

    /// `end_of` for a piece whose head stands at `column`. It also stops
    /// in front of the next function, which no keyword marks, see
    /// `interrupts`. So a body with no `}` yet takes nothing of the
    /// functions below it.
    fn piece_end(&self, first: usize, depth: usize, column: usize) -> usize {
        let end = self.end_of(first, depth);
        let closed = matches!(
            self.kind(end),
            Some(TokenKind::RightBrace | TokenKind::Semicolon)
        );
        (first..end)
            .find(|at| self.interrupts(*at, column, closed))
            .unwrap_or(end)
    }

    fn structure(&mut self) {
        self.owner = None;
        let range = self.range(self.at);
        let Some(TokenKind::Ident(name)) = self.kind(self.at) else {
            self.at += 1;
            return;
        };
        self.at += 1;
        let symbol = Symbol::Type(Ty::Struct(name.clone()));
        self.index.name(&range, symbol, Role::Type);
        let mut item = Struct {
            name: name.clone(),
            whole: range.clone(),
            range,
            fields: Vec::new(),
        };
        if self.kind(self.at) == Some(&TokenKind::LeftBrace) {
            self.at += 1;
            loop {
                match (self.kind(self.at), self.kind(self.at + 1)) {
                    (Some(TokenKind::Ident(field)), Some(TokenKind::Colon)) => {
                        let range = self.range(self.at);
                        self.at += 2;
                        let symbol = Symbol::Field {
                            owner: name.clone(),
                            name: field.clone(),
                        };
                        self.index.name(&range, symbol, Role::Field);
                        let ty = self.type_name();
                        item.fields.push(Field {
                            name: field.clone(),
                            range,
                            ty,
                        });
                    }
                    (Some(TokenKind::RightBrace), _) => {
                        item.whole.end = self.range(self.at).end;
                        self.at += 1;
                        break;
                    }
                    (kind, _) if starts_item(kind) => break,
                    // A struct with no `}` yet ends in front of the next
                    // function or struct.
                    _ if self.heads_function(self.at) || self.heads_struct(self.at) => break,
                    _ => self.at += 1,
                }
            }
        }
        self.index.structs.push(item);
    }

    fn implementation(&mut self) {
        self.keyword();
        self.owner = self.type_name();
        if self.kind(self.at) == Some(&TokenKind::LeftBrace) {
            self.at += 1;
        }
    }

    /// A `let` outside every function.
    fn constant(&mut self) {
        let start = self.range(self.at).start;
        let column = self.tokens[self.at].pos.column;
        self.keyword();
        let Some(TokenKind::Ident(name)) = self.kind(self.at) else {
            return;
        };
        let range = self.range(self.at);
        self.at += 1;
        self.index
            .name(&range, Symbol::Constant(name.clone()), Role::Constant);
        let mut ty = None;
        if self.kind(self.at) == Some(&TokenKind::Colon) {
            self.at += 1;
            ty = self.type_name();
        }
        let mut whole = start..self.range(self.at - 1).end;
        if self.kind(self.at) == Some(&TokenKind::Equals) {
            let first = self.at + 1;
            let end = self.piece_end(first, 0, column);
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
        let column = self.tokens[self.at].pos.column;
        let number = self.index.functions.len();
        let name = match self.kind(self.at) {
            Some(TokenKind::Ident(name)) => {
                let symbol = match &self.owner {
                    Some(Ty::Struct(owner)) => Symbol::Method {
                        owner: owner.clone(),
                        name: name.clone(),
                    },
                    Some(Ty::Real) | None => Symbol::Function(name.clone()),
                };
                self.index.name(&range, symbol, Role::Function);
                name.clone()
            }
            // A method that says what a sign does, like `+(other: C)`.
            // A sign is no name, so it has no color and no place to jump to.
            kind => kind
                .and_then(sign)
                .map_or_else(String::new, |op| op.sign().to_string()),
        };
        self.at += 1;
        let mut function = Function {
            name,
            header: range.clone(),
            range,
            owner: self.owner.clone(),
            result: None,
            written: false,
            locals: Vec::new(),
        };
        if self.kind(self.at) == Some(&TokenKind::LeftParen) {
            self.at += 1;
            loop {
                match (self.kind(self.at), self.kind(self.at + 1)) {
                    (Some(TokenKind::Ident(param)), Some(TokenKind::Colon)) => {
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
        }
        if self.kind(self.at) == Some(&TokenKind::Arrow) {
            self.at += 1;
            function.result = self.type_name();
            function.written = true;
        }
        function.header.end = self.range(self.at - 1).end;
        let body = self.kind(self.at) == Some(&TokenKind::LeftBrace);
        // A function of the C library has no body. It gives a number.
        if !function.written && self.kind(self.at) == Some(&TokenKind::Semicolon) {
            function.result = Some(Ty::Real);
        }
        self.index.functions.push(function);
        if !body {
            return;
        }
        let first = self.at + 1;
        let end = self.piece_end(first, 1, column);
        self.bodies.push((number, first..end));
        // The `}` of a body that has its end is stepped over with it.
        let closed = self.kind(end) == Some(&TokenKind::RightBrace);
        self.at = if closed { end + 1 } else { end };
    }
}

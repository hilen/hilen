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
    // The values and the bodies come after every header, so they know a
    // function or a struct that stands below them in the file. The values
    // come first, in their order: a body needs the type of a constant.
    for (constant, value) in values {
        let found = Body::new(tokens, value, None, index, library).value();
        let ty = &mut index.constants[constant].ty;
        if ty.is_none() {
            *ty = found;
        }
    }
    for (function, body) in bodies {
        Body::new(tokens, body, Some(function), index, library).statements();
    }
}

/// A piece that can only stand outside every function, so a body with no
/// end yet stops in front of it.
fn starts_item(kind: Option<&TokenKind>) -> bool {
    matches!(
        kind,
        None | Some(TokenKind::End | TokenKind::Fn | TokenKind::Struct | TokenKind::Impl)
    )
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

/// The structs, the constants and the headers of the functions.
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
                TokenKind::Struct => self.structure(),
                TokenKind::Impl => self.implementation(),
                TokenKind::Fn => self.function(),
                // Every body is stepped over as a whole, so this `let`
                // stands outside every function.
                TokenKind::Let => self.constant(),
                // Every body is stepped over as a whole, so this `}` ends
                // an `impl` block.
                TokenKind::RightBrace => {
                    self.owner = None;
                    self.at += 1;
                }
                _ => self.at += 1,
            }
        }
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

    fn structure(&mut self) {
        let start = self.range(self.at).start;
        self.keyword();
        self.owner = None;
        let Some(TokenKind::Ident(name)) = self.kind(self.at) else {
            return;
        };
        let range = self.range(self.at);
        self.at += 1;
        let symbol = Symbol::Type(Ty::Struct(name.clone()));
        self.index.name(&range, symbol, Role::Type);
        let mut item = Struct {
            name: name.clone(),
            whole: start..range.end,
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
            let end = self.end_of(first, 0);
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

    fn function(&mut self) {
        let start = self.range(self.at).start;
        self.keyword();
        let range = self.range(self.at);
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
            // A method that says what a sign does, like `fn +(other: C)`.
            // A sign is no name, so it has no color and no place to jump to.
            Some(kind) if self.owner.is_some() => match sign(kind) {
                Some(op) => op.sign().to_string(),
                None => return,
            },
            _ => return,
        };
        self.at += 1;
        let mut function = Function {
            name,
            header: start..range.end,
            range,
            owner: self.owner.clone(),
            result: None,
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
        }
        function.header.end = self.range(self.at - 1).end;
        self.index.functions.push(function);
        // A function of the C library has no body.
        if self.kind(self.at) != Some(&TokenKind::LeftBrace) {
            return;
        }
        let first = self.at + 1;
        let end = self.end_of(first, 1);
        self.bodies.push((number, first..end));
        // The `}` of a body that has its end is stepped over with it.
        let closed = self.kind(end) == Some(&TokenKind::RightBrace);
        self.at = if closed { end + 1 } else { end };
    }
}

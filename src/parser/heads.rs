//! The heads of functions, methods and tests, with the body behind each.

use super::{Parser, unexpected};
use crate::{
    ast::binding::Binding,
    ast::{BinaryOp, Block, Body, Function, Overload, PARAM, Receiver, SECOND},
    error::Error,
    lexer::{Token, TokenKind},
    names::starts_capital,
};

impl Parser<'_> {
    fn async_head(&self, ahead: usize) -> bool {
        matches!(self.peek_at(ahead), TokenKind::Ident(word) if word == "async")
            && (self.peek_at(ahead + 1) == &TokenKind::Fn
                || matches!(self.peek_at(ahead + 1), TokenKind::Ident(name) if !starts_capital(name)))
    }

    /// A method starts `ahead` tokens after the next one: an operator, or a
    /// name with its parameters, a `->` or its body behind it. A field is
    /// a name with a `:` behind it.
    pub(super) fn heads_method(&self, ahead: usize) -> bool {
        if self.async_head(ahead) {
            return true;
        }
        let body = |kind: &TokenKind| {
            matches!(
                kind,
                TokenKind::LeftBrace | TokenKind::Arrow | TokenKind::Equals
            )
        };
        match self.peek_at(ahead) {
            // A function called on the name of the type.
            TokenKind::Static => true,
            TokenKind::Ident(_) => {
                let head = self.behind_declared(ahead + 1);
                let next = self.peek_at(head);
                let typed = self.behind_type(head).is_some_and(|behind| body(&behind));
                next == &TokenKind::LeftParen || body(next) || typed
            }
            TokenKind::EqualEqual
            | TokenKind::Less
            | TokenKind::PlusEquals
            | TokenKind::LeftBracket => true,
            other => operator(other).is_some(),
        }
    }

    /// A test, from the word `test` on: its name and its body. Explicit
    /// code writes it like a function, `test fn adds() -> Void { .. }`.
    pub(super) fn test(&mut self) -> Result<Function, Error> {
        let start = self.start();
        self.advance();
        self.eat(&TokenKind::Fn);
        let (name, pos) = self.name("the name of the test")?;
        if self.eat(&TokenKind::LeftParen) {
            self.expect(&TokenKind::RightParen, "`)`, a test takes no value")?;
        }
        let result = if self.eat(&TokenKind::Arrow) {
            Some(self.type_name("a type")?)
        } else {
            None
        };
        let head = start..self.read_to();
        if self.peek() != &TokenKind::LeftBrace {
            let Token { kind, pos, .. } = self.advance();
            return Err(unexpected("`{` and the body of the test", &kind, pos));
        }
        let body = Body::Code(self.block()?);
        Ok(Function {
            name,
            pos,
            types: Vec::new(),
            params: Vec::new(),
            result,
            body,
            head,
            whole: start..self.read_to(),
            asynchronous: false,
            on_type: None,
            receiver: None,
        })
    }

    /// A function, from its name on. `method` says it is a method of a
    /// struct, where its name can be an operator, like `+ C { .. }`. One that
    /// takes no value needs no `()`, like `main { .. }`. One that takes 1
    /// value can have only the type of it, like `double F64 { .. }`, and the
    /// value is `a`. A body that is 1 value can stand behind a `=` with
    /// no `{ }`, like `double F64 = 2 * a`, and ends with its line.
    pub(super) fn function(&mut self, wanted: &str, method: bool) -> Result<Function, Error> {
        let asynchronous = self.async_head(0);
        if asynchronous {
            self.advance();
            self.eat(&TokenKind::Fn);
        }
        let at = self.at;
        let start = self.start();
        let Token { kind, pos, .. } = self.advance();
        let name = match kind {
            TokenKind::Ident(name) if starts_capital(&name) => {
                return Err(Error::at(
                    pos,
                    format!(
                        "`{name}` starts with a capital letter, the name of a method starts with a small letter"
                    ),
                ));
            }
            TokenKind::Ident(name) => name,
            other => match self.operator_name(&other) {
                Some(written) if method => {
                    self.notes.operator_names.push(at);
                    written.to_string()
                }
                Some(written) => {
                    return Err(Error::at(
                        pos,
                        format!("`{written}` can only be defined as a method of a struct"),
                    ));
                }
                None => return Err(unexpected(wanted, &other, pos)),
            },
        };
        let types = if self.peek() == &TokenKind::Less && self.touches() {
            if BinaryOp::of_operator(&name).is_some() || Overload::of_operator(&name).is_some() {
                return Err(Error::at(
                    self.advance().pos,
                    "an operator has no `< >`, only a method with a name declares type names, like `map<Other>`",
                ));
            }
            self.declared(false)?
        } else {
            Vec::new()
        };
        let mut receiver = None;
        let params = if self.peek() == &TokenKind::LeftParen {
            self.advance();
            // The head of a method can write its `self`, the first in the
            // `( )`, like `fn shift(mut self: Point, a: F64)`.
            let names_self = |at: usize| self.peek_at(at) == &TokenKind::SelfValue;
            if method && (names_self(0) || (self.peek() == &TokenKind::Mut && names_self(1))) {
                let mutable = self.eat(&TokenKind::Mut);
                let pos = self.advance().pos;
                self.expect(&TokenKind::Colon, "`:`")?;
                let ty = self.type_name("a type")?;
                receiver = Some(Receiver { pos, ty, mutable });
                if self.peek() != &TokenKind::RightParen {
                    self.expect(&TokenKind::Comma, "`,` or `)`")?;
                }
            }
            let params = self.bindings(&TokenKind::RightParen, "a parameter name", None)?;
            self.expect(&TokenKind::RightParen, "`,` or `)`")?;
            params
        } else if self.type_at(0) {
            let ty = self.plain_type("a type")?;
            vec![Binding {
                details: None,
                name: PARAM.to_string(),
                pos: ty.pos,
                ty,
                mutable: false,
                lent: false,
                unnamed: true,
            }]
        } else {
            Vec::new()
        };
        let result = if self.eat(&TokenKind::Arrow) {
            Some(self.type_name("a type")?)
        } else {
            None
        };
        self.no_semicolon()?;
        let head = start..self.read_to();
        if self.peek() == &TokenKind::Equals {
            let end = self.advance().pos;
            if self.line_ends() || self.peek() == &TokenKind::End {
                return Err(Error::at(
                    end,
                    "the body behind a `=` stands on the line of the `=`",
                ));
            }
            let value = self.expr()?;
            self.no_semicolon()?;
            let ended =
                self.line_ends() || matches!(self.peek(), TokenKind::RightBrace | TokenKind::End);
            if !ended {
                let Token { kind, pos, .. } = self.advance();
                return Err(unexpected("the end of the line", &kind, pos));
            }
            // The body ends where its value does, which can be lines below.
            let body = Body::Code(Block {
                statements: Vec::new(),
                tail: Some(Box::new(value)),
                end: self.tokens[self.at.saturating_sub(1)].pos,
            });
            return Ok(element_written(Function {
                name,
                pos,
                types,
                params,
                result,
                body,
                head,
                whole: start..self.read_to(),
                asynchronous,
                on_type: None,
                receiver,
            }));
        }
        if self.peek() != &TokenKind::LeftBrace {
            if self.line_ends() || self.peek() == &TokenKind::End {
                return Err(Error::at(
                    pos,
                    format!(
                        "`{name}` needs a body, a C function stands in a block like `import C <math.h> {{ {name} F64 -> F64 }}`"
                    ),
                ));
            }
            let wanted = match (params.is_empty(), &result) {
                (true, None) => "`(`, a type, `->`, `=` or `{`",
                (false, None) => "`->`, `=` or `{`",
                (_, Some(_)) => "`=` or `{`",
            };
            let Token { kind, pos, .. } = self.advance();
            return Err(unexpected(wanted, &kind, pos));
        }
        if self.import_c_body() {
            return Ok(Function {
                name,
                pos,
                types,
                params,
                result,
                body: Body::ImportC,
                head,
                whole: start..self.read_to(),
                asynchronous,
                on_type: None,
                receiver,
            });
        }
        if let Some(body) = self.hidden_body() {
            return Ok(Function {
                name,
                pos,
                types,
                params,
                result,
                body,
                head,
                whole: start..self.read_to(),
                asynchronous,
                on_type: None,
                receiver,
            });
        }
        // Fields behind a name with a small first letter: a struct that
        // was named like a function. A new name of a body reads like a
        // field, but has a `=` behind its type.
        let fields = matches!(self.peek_at(1), TokenKind::Ident(_))
            && self.peek_at(2) == &TokenKind::Colon
            && self.behind_type(3) != Some(TokenKind::Equals)
            && !self.line_assigns(3);
        if fields && !method && params.is_empty() && result.is_none() {
            return Err(Error::at(
                pos,
                format!(
                    "`{name}` holds fields, so it is a struct, and the name of a struct starts with a capital letter"
                ),
            ));
        }
        let body = Body::Code(self.block()?);
        Ok(element_written(Function {
            name,
            pos,
            types,
            params,
            result,
            body,
            head,
            whole: start..self.read_to(),
            asynchronous,
            on_type: None,
            receiver,
        }))
    }

    /// The operator that names a method at a token the parser just read,
    /// with the tokens behind it that belong to it, like the `]` and the
    /// `=` of `[]=`. None for a token that names no operator.
    fn operator_name(&mut self, kind: &TokenKind) -> Option<&'static str> {
        if let Some(op) = operator(kind) {
            return Some(op.written());
        }
        Some(match kind {
            TokenKind::EqualEqual => Overload::Equal.written(),
            TokenKind::Less => Overload::Less.written(),
            TokenKind::PlusEquals => Overload::AddAssign.written(),
            TokenKind::LeftBracket if self.peek() == &TokenKind::RightBracket => {
                self.advance();
                if self.peek() == &TokenKind::Equals && self.touches() {
                    self.advance();
                    Overload::IndexMut.written()
                } else {
                    Overload::Index.written()
                }
            }
            _ => return None,
        })
    }

    /// Steps over a body of `{ import C }` when one starts here.
    pub(super) fn import_c_body(&mut self) -> bool {
        let found = self.peek() == &TokenKind::LeftBrace
            && self.peek_at(1) == &TokenKind::Import
            && matches!(self.peek_at(2), TokenKind::Ident(name) if name == "C")
            && self.peek_at(3) == &TokenKind::RightBrace;
        if found {
            for _ in 0..4 {
                self.advance();
            }
        }
        found
    }

    fn hidden_body(&mut self) -> Option<Body> {
        let changes =
            self.peek_at(1) == &TokenKind::SelfValue && self.peek_at(2) == &TokenKind::Equals;
        let mut at = if changes { 3 } else { 1 };
        if self.peek_at(at) != &TokenKind::DotDot {
            return None;
        }
        let mut takes = Vec::new();
        let mut mutates = Vec::new();
        loop {
            at += 1;
            match self.peek_at(at) {
                TokenKind::Mut => {
                    at += 1;
                    let TokenKind::Ident(name) = self.peek_at(at) else {
                        return None;
                    };
                    mutates.push(name.clone());
                }
                TokenKind::Ident(name) => takes.push(name.clone()),
                TokenKind::SelfValue => takes.push("self".to_string()),
                TokenKind::RightBrace => break,
                _ => return None,
            }
        }
        for _ in 0..=at {
            self.advance();
        }
        Some(Body::Hidden {
            changes,
            takes,
            mutates,
        })
    }
}

/// The operator a token is, when a method can have it as its name.
/// The head of `[]=` writes the type of the element behind its `->`. A
/// body of Hilen gets the new element as its second value, `b`, and gives
/// nothing.
pub(super) fn element_written(mut function: Function) -> Function {
    if function.name == Overload::IndexMut.written()
        && let Some(ty) = function.result.take()
    {
        function.params.push(Binding {
            details: None,
            name: SECOND.to_string(),
            pos: ty.pos,
            ty,
            mutable: false,
            lent: false,
            unnamed: true,
        });
    }
    function
}

pub(super) fn operator(kind: &TokenKind) -> Option<BinaryOp> {
    Some(match kind {
        TokenKind::Plus => BinaryOp::Add,
        TokenKind::Minus => BinaryOp::Subtract,
        TokenKind::Star => BinaryOp::Multiply,
        TokenKind::Slash => BinaryOp::Divide,
        TokenKind::Percent => BinaryOp::Remainder,
        TokenKind::Caret => BinaryOp::Power,
        _ => return None,
    })
}

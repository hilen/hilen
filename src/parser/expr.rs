//! The values of a source: a number, a name, a call, a struct value, and
//! the signs between them in the order of math.

use std::mem::replace;

use super::{Parser, binary, unexpected};
use crate::{
    ast::{ANY, BinaryOp, Expr, ExprKind, FieldInit},
    error::Error,
    lexer::{Token, TokenKind},
    names::starts_capital,
};

impl Parser {
    pub(super) fn expr(&mut self) -> Result<Expr, Error> {
        let mut left = self.product()?;
        loop {
            let op = match self.peek() {
                _ if self.line_ends() => return Ok(left),
                TokenKind::Plus => BinaryOp::Add,
                TokenKind::Minus => BinaryOp::Subtract,
                _ => return Ok(left),
            };
            let pos = self.advance().pos;
            let right = self.product()?;
            left = binary(op, pos, left, right);
        }
    }

    fn product(&mut self) -> Result<Expr, Error> {
        let mut left = self.unary()?;
        loop {
            let op = match self.peek() {
                _ if self.line_ends() => return Ok(left),
                TokenKind::Star => BinaryOp::Multiply,
                TokenKind::Slash => BinaryOp::Divide,
                _ => return Ok(left),
            };
            let pos = self.advance().pos;
            let right = self.unary()?;
            left = binary(op, pos, left, right);
        }
    }

    fn unary(&mut self) -> Result<Expr, Error> {
        if self.peek() != &TokenKind::Minus {
            return self.power();
        }
        self.notes.negations.push(self.at);
        let pos = self.advance().pos;
        let inner = self.unary()?;
        Ok(Expr {
            kind: ExprKind::Negate(Box::new(inner)),
            pos,
        })
    }

    fn power(&mut self) -> Result<Expr, Error> {
        let base = self.postfix()?;
        if self.peek() != &TokenKind::Caret || self.line_ends() {
            return Ok(base);
        }
        let pos = self.advance().pos;
        // The exponent is a unary, so `2^-x` works, `2^3^2` groups from the right,
        // and `-x^2` is the negative of `x^2` like on paper.
        let exponent = self.unary()?;
        Ok(binary(BinaryOp::Power, pos, base, exponent))
    }

    /// An atom with the fields and the method calls behind it, like
    /// `line.from.length()`.
    fn postfix(&mut self) -> Result<Expr, Error> {
        let mut expr = self.atom()?;
        while self.eat(&TokenKind::Dot) {
            let (name, pos) = self.name("a field or a method name")?;
            // A struct name behind a name and a dot is the struct of a
            // library, like `geo.Point { x: 1 y: 2 }`. No field has a
            // capital first letter.
            if let ExprKind::Variable(library) = &expr.kind
                && !self.bare
                && starts_capital(&name)
                && self.peek() == &TokenKind::LeftBrace
            {
                let library = Some(library.clone());
                self.advance();
                let fields = self.inits()?;
                let kind = ExprKind::Literal {
                    library,
                    name,
                    fields,
                };
                expr = Expr { kind, pos };
                continue;
            }
            let base = Box::new(expr);
            let kind = if self.eat(&TokenKind::LeftParen) {
                let args = self.args()?;
                ExprKind::MethodCall { base, name, args }
            } else {
                ExprKind::Field { base, name }
            };
            expr = Expr { kind, pos };
        }
        Ok(expr)
    }

    fn atom(&mut self) -> Result<Expr, Error> {
        let Token { kind, pos, .. } = self.advance();
        let kind = match kind {
            TokenKind::Number(number) => ExprKind::Number(number),
            TokenKind::Imaginary(number) => ExprKind::Imaginary(number),
            TokenKind::SelfValue => ExprKind::SelfValue,
            TokenKind::If => return self.branch(pos),
            TokenKind::Ident(name) => {
                if !self.line_ends() && self.eat(&TokenKind::LeftParen) {
                    let args = self.args()?;
                    ExprKind::Call { name, args }
                } else if !self.bare && starts_capital(&name) && self.eat(&TokenKind::LeftBrace) {
                    let fields = self.inits()?;
                    ExprKind::Literal {
                        library: None,
                        name,
                        fields,
                    }
                } else if !self.bare
                    && starts_capital(&name)
                    && self.peek() == &TokenKind::Less
                    && self.behind_brackets(0) == Some(TokenKind::LeftBrace)
                {
                    // A type in `< >` with a `{` behind it was meant to
                    // say the type of a struct value.
                    return Err(Error::at(
                        self.advance().pos,
                        format!(
                            "a struct value has no `< >`, its values say what `{ANY}` is, like `{name} {{ .. }}`"
                        ),
                    ));
                } else {
                    ExprKind::Variable(name)
                }
            }
            TokenKind::LeftParen => {
                let outer = replace(&mut self.bare, false);
                let line = replace(&mut self.lines, false);
                let inner = self.expr()?;
                self.expect(&TokenKind::RightParen, "`)`")?;
                self.bare = outer;
                self.lines = line;
                return Ok(inner);
            }
            other => return Err(unexpected("a number, a name or `(`", &other, pos)),
        };
        Ok(Expr { kind, pos })
    }

    /// The values of a call, behind its `(`.
    fn args(&mut self) -> Result<Vec<Expr>, Error> {
        let outer = replace(&mut self.bare, false);
        let line = replace(&mut self.lines, false);
        let mut args = Vec::new();
        while self.peek() != &TokenKind::RightParen {
            args.push(self.expr()?);
            if !self.eat(&TokenKind::Comma) {
                break;
            }
        }
        self.expect(&TokenKind::RightParen, "`,` or `)`")?;
        self.bare = outer;
        self.lines = line;
        Ok(args)
    }

    /// The `field: value` pieces of a struct value, after its `{`. They
    /// have no `,` between them, each is known by its `:`.
    fn inits(&mut self) -> Result<Vec<FieldInit>, Error> {
        let line = replace(&mut self.lines, false);
        let mut fields = Vec::new();
        while self.peek() != &TokenKind::RightBrace {
            let wanted = if fields.is_empty() {
                "a field name"
            } else {
                "a field name or `}`"
            };
            let (name, pos) = self.name(wanted)?;
            self.expect(&TokenKind::Colon, "`:`")?;
            let value = self.expr()?;
            fields.push(FieldInit { name, pos, value });
            self.no_comma("the values of a struct have no `,` between them")?;
        }
        self.expect(&TokenKind::RightBrace, "`}`")?;
        self.lines = line;
        Ok(fields)
    }
}

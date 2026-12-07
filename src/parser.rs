use crate::{
    ast::{BinaryOp, Block, Expr, ExprKind, Function, Param, Program, REAL, Type},
    error::{Error, Pos},
    lexer::{Token, TokenKind},
};

pub fn parse(tokens: Vec<Token>) -> Result<Program, Error> {
    let mut parser = Parser { tokens, at: 0 };
    let mut functions = Vec::new();
    while parser.peek() != &TokenKind::End {
        functions.push(parser.function()?);
    }
    Ok(Program { functions })
}

struct Parser {
    tokens: Vec<Token>,
    at: usize,
}

impl Parser {
    fn peek(&self) -> &TokenKind {
        &self.tokens[self.at].kind
    }

    fn advance(&mut self) -> Token {
        let token = self.tokens[self.at].clone();
        // The last token is the end of the file, and the parser never moves past it.
        if self.at + 1 < self.tokens.len() {
            self.at += 1;
        }
        token
    }

    fn eat(&mut self, kind: &TokenKind) -> bool {
        let found = self.peek() == kind;
        if found {
            self.advance();
        }
        found
    }

    fn expect(&mut self, kind: &TokenKind, wanted: &str) -> Result<Pos, Error> {
        let token = self.advance();
        if token.kind == *kind {
            Ok(token.pos)
        } else {
            Err(unexpected(wanted, &token.kind, token.pos))
        }
    }

    fn name(&mut self, wanted: &str) -> Result<(String, Pos), Error> {
        let Token { kind, pos, .. } = self.advance();
        match kind {
            TokenKind::Ident(name) => Ok((name, pos)),
            other => Err(unexpected(wanted, &other, pos)),
        }
    }

    fn real_type(&mut self) -> Result<(), Error> {
        let (name, pos) = self.name("a type")?;
        if name == REAL {
            Ok(())
        } else {
            Err(Error::at(
                pos,
                format!("unknown type `{name}`, the only type is `Real`"),
            ))
        }
    }

    fn function(&mut self) -> Result<Function, Error> {
        self.expect(&TokenKind::Fn, "`fn`")?;
        let (name, pos) = self.name("a function name")?;
        self.expect(&TokenKind::LeftParen, "`(`")?;
        let mut params = Vec::new();
        while self.peek() != &TokenKind::RightParen {
            let (name, pos) = self.name("a parameter name")?;
            self.expect(&TokenKind::Colon, "`:`")?;
            self.real_type()?;
            params.push(Param { name, pos });
            if !self.eat(&TokenKind::Comma) {
                break;
            }
        }
        self.expect(&TokenKind::RightParen, "`,` or `)`")?;
        let result = if self.eat(&TokenKind::Arrow) {
            self.real_type()?;
            Type::Real
        } else {
            Type::Unit
        };
        let body = self.block()?;
        Ok(Function {
            name,
            pos,
            params,
            result,
            body,
        })
    }

    fn block(&mut self) -> Result<Block, Error> {
        self.expect(&TokenKind::LeftBrace, "`{`")?;
        let mut statements = Vec::new();
        let mut tail = None;
        while self.peek() != &TokenKind::RightBrace {
            let expr = self.expr()?;
            if self.eat(&TokenKind::Semicolon) {
                statements.push(expr);
            } else {
                tail = Some(expr);
                break;
            }
        }
        let wanted = if tail.is_some() { "`;` or `}`" } else { "`}`" };
        let end = self.expect(&TokenKind::RightBrace, wanted)?;
        Ok(Block {
            statements,
            tail,
            end,
        })
    }

    fn expr(&mut self) -> Result<Expr, Error> {
        let mut left = self.product()?;
        loop {
            let op = match self.peek() {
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
        let pos = self.advance().pos;
        let inner = self.unary()?;
        Ok(Expr {
            kind: ExprKind::Negate(Box::new(inner)),
            pos,
        })
    }

    fn power(&mut self) -> Result<Expr, Error> {
        let base = self.atom()?;
        if self.peek() != &TokenKind::Caret {
            return Ok(base);
        }
        let pos = self.advance().pos;
        // The exponent is a unary, so `2^-x` works, `2^3^2` groups from the right,
        // and `-x^2` is the negative of `x^2` like on paper.
        let exponent = self.unary()?;
        Ok(binary(BinaryOp::Power, pos, base, exponent))
    }

    fn atom(&mut self) -> Result<Expr, Error> {
        let Token { kind, pos, .. } = self.advance();
        let kind = match kind {
            TokenKind::Number(number) => ExprKind::Number(number),
            TokenKind::Ident(name) => {
                if self.eat(&TokenKind::LeftParen) {
                    let args = self.args()?;
                    ExprKind::Call { name, args }
                } else {
                    ExprKind::Variable(name)
                }
            }
            TokenKind::LeftParen => {
                let inner = self.expr()?;
                self.expect(&TokenKind::RightParen, "`)`")?;
                return Ok(inner);
            }
            other => return Err(unexpected("a number, a name or `(`", &other, pos)),
        };
        Ok(Expr { kind, pos })
    }

    fn args(&mut self) -> Result<Vec<Expr>, Error> {
        let mut args = Vec::new();
        while self.peek() != &TokenKind::RightParen {
            args.push(self.expr()?);
            if !self.eat(&TokenKind::Comma) {
                break;
            }
        }
        self.expect(&TokenKind::RightParen, "`,` or `)`")?;
        Ok(args)
    }
}

fn binary(op: BinaryOp, pos: Pos, left: Expr, right: Expr) -> Expr {
    Expr {
        kind: ExprKind::Binary {
            op,
            left: Box::new(left),
            right: Box::new(right),
        },
        pos,
    }
}

fn unexpected(wanted: &str, found: &TokenKind, pos: Pos) -> Error {
    Error::at(pos, format!("expected {wanted}, found {found}"))
}

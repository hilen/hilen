use crate::{
    ast::{
        BinaryOp, Binding, Block, Expr, ExprKind, FieldInit, Function, Impl, Program, Statement,
        Struct, TypeName,
    },
    error::{Error, Pos},
    lexer::{Token, TokenKind},
};

pub fn parse(tokens: Vec<Token>) -> Result<Program, Error> {
    let mut parser = Parser { tokens, at: 0 };
    let mut program = Program {
        structs: Vec::new(),
        impls: Vec::new(),
        functions: Vec::new(),
    };
    loop {
        match parser.peek() {
            TokenKind::End => return Ok(program),
            TokenKind::Struct => program.structs.push(parser.structure()?),
            TokenKind::Impl => program.impls.push(parser.implementation()?),
            _ => program
                .functions
                .push(parser.function("`fn`, `struct` or `impl`")?),
        }
    }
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

    fn type_name(&mut self, wanted: &str) -> Result<TypeName, Error> {
        let (name, pos) = self.name(wanted)?;
        Ok(TypeName { name, pos })
    }

    /// The `name: Type` pieces of a list, with `,` between them, up to `close`.
    fn bindings(&mut self, close: &TokenKind, wanted: &str) -> Result<Vec<Binding>, Error> {
        let mut bindings = Vec::new();
        while self.peek() != close {
            let (name, pos) = self.name(wanted)?;
            self.expect(&TokenKind::Colon, "`:`")?;
            let ty = self.type_name("a type")?;
            bindings.push(Binding { name, pos, ty });
            if !self.eat(&TokenKind::Comma) {
                break;
            }
        }
        Ok(bindings)
    }

    fn structure(&mut self) -> Result<Struct, Error> {
        self.expect(&TokenKind::Struct, "`struct`")?;
        let (name, pos) = self.name("a struct name")?;
        self.expect(&TokenKind::LeftBrace, "`{`")?;
        let fields = self.bindings(&TokenKind::RightBrace, "a field name")?;
        self.expect(&TokenKind::RightBrace, "`,` or `}`")?;
        Ok(Struct { name, pos, fields })
    }

    fn implementation(&mut self) -> Result<Impl, Error> {
        self.expect(&TokenKind::Impl, "`impl`")?;
        let target = self.type_name("a struct name")?;
        self.expect(&TokenKind::LeftBrace, "`{`")?;
        let mut methods = Vec::new();
        while !self.eat(&TokenKind::RightBrace) {
            methods.push(self.function("`fn` or `}`")?);
        }
        Ok(Impl { target, methods })
    }

    fn function(&mut self, wanted: &str) -> Result<Function, Error> {
        self.expect(&TokenKind::Fn, wanted)?;
        let (name, pos) = self.name("a function name")?;
        self.expect(&TokenKind::LeftParen, "`(`")?;
        let params = self.bindings(&TokenKind::RightParen, "a parameter name")?;
        self.expect(&TokenKind::RightParen, "`,` or `)`")?;
        let result = if self.eat(&TokenKind::Arrow) {
            Some(self.type_name("a type")?)
        } else {
            None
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
            if matches!(self.peek(), TokenKind::Let | TokenKind::Var) {
                statements.push(self.declaration()?);
                continue;
            }
            let expr = self.expr()?;
            if self.peek() == &TokenKind::Equals {
                let pos = self.advance().pos;
                let value = self.expr()?;
                self.expect(&TokenKind::Semicolon, "`;`")?;
                statements.push(Statement::Assign {
                    target: expr,
                    pos,
                    value,
                });
            } else if self.eat(&TokenKind::Semicolon) {
                statements.push(Statement::Expr(expr));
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

    /// A `let` or a `var`, up to its `;`.
    fn declaration(&mut self) -> Result<Statement, Error> {
        let mutable = self.advance().kind == TokenKind::Var;
        let (name, pos) = self.name("a name")?;
        let ty = if self.eat(&TokenKind::Colon) {
            Some(self.type_name("a type")?)
        } else {
            None
        };
        let wanted = if ty.is_some() { "`=`" } else { "`:` or `=`" };
        self.expect(&TokenKind::Equals, wanted)?;
        let value = self.expr()?;
        self.expect(&TokenKind::Semicolon, "`;`")?;
        Ok(Statement::Declare {
            mutable,
            name,
            pos,
            ty,
            value,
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
        let base = self.postfix()?;
        if self.peek() != &TokenKind::Caret {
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
            TokenKind::SelfValue => ExprKind::SelfValue,
            TokenKind::Ident(name) => {
                if self.eat(&TokenKind::LeftParen) {
                    let args = self.args()?;
                    ExprKind::Call { name, args }
                } else if self.eat(&TokenKind::LeftBrace) {
                    let fields = self.inits()?;
                    ExprKind::Literal { name, fields }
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

    /// The `field: value` pieces of a struct value, after its `{`.
    fn inits(&mut self) -> Result<Vec<FieldInit>, Error> {
        let mut fields = Vec::new();
        while self.peek() != &TokenKind::RightBrace {
            let (name, pos) = self.name("a field name")?;
            self.expect(&TokenKind::Colon, "`:`")?;
            let value = self.expr()?;
            fields.push(FieldInit { name, pos, value });
            if !self.eat(&TokenKind::Comma) {
                break;
            }
        }
        self.expect(&TokenKind::RightBrace, "`,` or `}`")?;
        Ok(fields)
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

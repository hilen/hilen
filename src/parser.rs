use std::mem::replace;

use crate::{
    ast::{
        BinaryOp, Binding, Block, Comparison, Condition, Constant, Expr, ExprKind, FieldInit,
        Function, Impl, Program, Statement, Struct, TypeName,
    },
    error::{Error, Pos},
    lexer::{Token, TokenKind},
    names::starts_capital,
};

/// What can stand outside every function.
const ITEM: &str = "a struct, a function, `impl` or `let`";

/// Reads the tokens of 1 text into `program`, after what it holds already.
pub fn parse(tokens: Vec<Token>, program: &mut Program) -> Result<(), Error> {
    let mut parser = Parser {
        tokens,
        at: 0,
        bare: false,
    };
    loop {
        // A name with a capital first letter is a struct, any other name is
        // a function.
        let names_struct = matches!(parser.peek(), TokenKind::Ident(name) if starts_capital(name));
        match parser.peek() {
            TokenKind::End => return Ok(()),
            TokenKind::Impl => program.impls.push(parser.implementation()?),
            TokenKind::Let => {
                parser.advance();
                program.constants.push(parser.named_value()?);
            }
            TokenKind::Var => {
                let pos = parser.advance().pos;
                return Err(Error::at(
                    pos,
                    "a `var` cannot stand outside a function, a value there is a `let`",
                ));
            }
            _ if names_struct => program.structs.push(parser.structure()?),
            _ => program.functions.push(parser.function(ITEM, false)?),
        }
    }
}

struct Parser {
    tokens: Vec<Token>,
    at: usize,
    /// The code is the condition of an `if`. There a `{` behind a name
    /// starts the block of the `if`, not a struct value.
    bare: bool,
}

impl Parser {
    fn peek(&self) -> &TokenKind {
        &self.tokens[self.at].kind
    }

    /// The token `ahead` tokens after the next one, the end of the file
    /// when the text is shorter.
    fn peek_at(&self, ahead: usize) -> &TokenKind {
        let at = (self.at + ahead).min(self.tokens.len() - 1);
        &self.tokens[at].kind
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

    /// A struct, like `Point { x: R, y: R }`.
    fn structure(&mut self) -> Result<Struct, Error> {
        let (name, pos) = self.name("a struct name")?;
        if self.peek() == &TokenKind::LeftParen {
            return Err(Error::at(
                pos,
                format!(
                    "`{name}` starts with a capital letter, so it is a struct, the name of a function starts with a small letter"
                ),
            ));
        }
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
            methods.push(self.function("a method or `}`", true)?);
        }
        Ok(Impl { target, methods })
    }

    /// A function, from its name on. `method` says it stands in an `impl`,
    /// where its name can be a sign, like `+(other: C) { .. }`. One that
    /// takes no value has no `()`, like `main { .. }`.
    fn function(&mut self, wanted: &str, method: bool) -> Result<Function, Error> {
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
            other => match sign(&other) {
                Some(op) if method => op.sign().to_string(),
                Some(op) => {
                    return Err(Error::at(
                        pos,
                        format!("`{}` can only be defined in an `impl`", op.sign()),
                    ));
                }
                None => return Err(unexpected(wanted, &other, pos)),
            },
        };
        let params = if self.peek() == &TokenKind::LeftParen {
            let open = self.advance().pos;
            let params = self.bindings(&TokenKind::RightParen, "a parameter name")?;
            self.expect(&TokenKind::RightParen, "`,` or `)`")?;
            if params.is_empty() {
                return Err(Error::at(
                    open,
                    format!("`{name}` takes no parameters, so it has no `()`"),
                ));
            }
            params
        } else {
            Vec::new()
        };
        let result = if self.eat(&TokenKind::Arrow) {
            Some(self.type_name("a type")?)
        } else {
            None
        };
        if self.eat(&TokenKind::Semicolon) {
            return Ok(Function {
                name,
                pos,
                params,
                result,
                body: None,
            });
        }
        if self.peek() != &TokenKind::LeftBrace {
            let wanted = match (params.is_empty(), &result) {
                (true, None) => "`(`, `->` or `{`",
                (false, None) => "`->`, `{` or `;`",
                (_, Some(_)) => "`{` or `;`",
            };
            let Token { kind, pos, .. } = self.advance();
            return Err(unexpected(wanted, &kind, pos));
        }
        // Fields behind a name with a small first letter: a struct that
        // was named like a function.
        let fields =
            matches!(self.peek_at(1), TokenKind::Ident(_)) && self.peek_at(2) == &TokenKind::Colon;
        if fields && !method && params.is_empty() && result.is_none() {
            return Err(Error::at(
                pos,
                format!(
                    "`{name}` holds fields, so it is a struct, and the name of a struct starts with a capital letter"
                ),
            ));
        }
        let body = Some(self.block()?);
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
        let outer = replace(&mut self.bare, false);
        let mut statements = Vec::new();
        let mut tail = None;
        while self.peek() != &TokenKind::RightBrace {
            if matches!(self.peek(), TokenKind::Let | TokenKind::Var) {
                statements.push(self.declaration()?);
                continue;
            }
            if self.peek() == &TokenKind::If {
                let pos = self.advance().pos;
                let branch = self.branch(pos)?;
                if self.eat(&TokenKind::Semicolon) {
                    statements.push(Statement::Expr(branch));
                } else if self.peek() == &TokenKind::RightBrace {
                    tail = Some(Box::new(branch));
                    break;
                } else {
                    statements.push(Statement::Branch(branch));
                }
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
                tail = Some(Box::new(expr));
                break;
            }
        }
        let wanted = if tail.is_some() { "`;` or `}`" } else { "`}`" };
        let end = self.expect(&TokenKind::RightBrace, wanted)?;
        self.bare = outer;
        Ok(Block {
            statements,
            tail,
            end,
        })
    }

    /// A `let` or a `var`, up to its `;`.
    fn declaration(&mut self) -> Result<Statement, Error> {
        let mutable = self.advance().kind == TokenKind::Var;
        let Constant {
            name,
            pos,
            ty,
            value,
        } = self.named_value()?;
        Ok(Statement::Declare {
            mutable,
            name,
            pos,
            ty,
            value,
        })
    }

    /// The `name: Type = value;` behind a `let` or a `var`.
    fn named_value(&mut self) -> Result<Constant, Error> {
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
        Ok(Constant {
            name,
            pos,
            ty,
            value,
        })
    }

    /// An `if` behind its first word, which stands at `pos`.
    fn branch(&mut self, pos: Pos) -> Result<Expr, Error> {
        let condition = Box::new(self.condition()?);
        let then = self.block()?;
        let otherwise = if self.eat(&TokenKind::Else) {
            Some(self.otherwise()?)
        } else {
            None
        };
        Ok(Expr {
            kind: ExprKind::If {
                condition,
                then,
                otherwise,
            },
            pos,
        })
    }

    /// What stands behind an `else`: a block, or the next `if` of a chain.
    fn otherwise(&mut self) -> Result<Block, Error> {
        if self.peek() != &TokenKind::If {
            return self.block();
        }
        let pos = self.advance().pos;
        let inner = self.branch(pos)?;
        Ok(Block {
            statements: Vec::new(),
            tail: Some(Box::new(inner)),
            end: pos,
        })
    }

    fn condition(&mut self) -> Result<Condition, Error> {
        let outer = replace(&mut self.bare, true);
        let left = self.expr()?;
        let Token { kind, pos, .. } = self.advance();
        let op = match kind {
            TokenKind::EqualEqual => Comparison::Equal,
            TokenKind::NotEqual => Comparison::NotEqual,
            TokenKind::Less => Comparison::Less,
            TokenKind::LessEqual => Comparison::LessEqual,
            TokenKind::Greater => Comparison::Greater,
            TokenKind::GreaterEqual => Comparison::GreaterEqual,
            other => {
                return Err(unexpected("a comparison like `<` or `==`", &other, pos));
            }
        };
        let right = self.expr()?;
        self.bare = outer;
        Ok(Condition { left, op, right })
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
            TokenKind::Imaginary(number) => ExprKind::Imaginary(number),
            TokenKind::SelfValue => ExprKind::SelfValue,
            TokenKind::If => return self.branch(pos),
            TokenKind::Ident(name) => {
                if self.eat(&TokenKind::LeftParen) {
                    let args = self.args()?;
                    ExprKind::Call { name, args }
                } else if !self.bare && starts_capital(&name) && self.eat(&TokenKind::LeftBrace) {
                    let fields = self.inits()?;
                    ExprKind::Literal { name, fields }
                } else {
                    ExprKind::Variable(name)
                }
            }
            TokenKind::LeftParen => {
                let outer = replace(&mut self.bare, false);
                let inner = self.expr()?;
                self.expect(&TokenKind::RightParen, "`)`")?;
                self.bare = outer;
                return Ok(inner);
            }
            other => return Err(unexpected("a number, a name or `(`", &other, pos)),
        };
        Ok(Expr { kind, pos })
    }

    /// The values of a call, behind its `(`.
    fn args(&mut self) -> Result<Vec<Expr>, Error> {
        let outer = replace(&mut self.bare, false);
        let mut args = Vec::new();
        while self.peek() != &TokenKind::RightParen {
            args.push(self.expr()?);
            if !self.eat(&TokenKind::Comma) {
                break;
            }
        }
        self.expect(&TokenKind::RightParen, "`,` or `)`")?;
        self.bare = outer;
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

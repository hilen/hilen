mod types;

use std::mem::replace;

use crate::{
    ast::{
        ANY, BinaryOp, Binding, Block, Comparison, Condition, Constant, Expr, ExprKind, FieldInit,
        Function, Impl, PARAM, Program, Statement, Struct, TypeName,
    },
    error::{Error, Pos},
    lexer::{Token, TokenKind},
    names::starts_capital,
};

/// What can stand outside every function.
const ITEM: &str = "a struct, a function or a constant";
/// The error for a `;` in any other place than behind the last value of a
/// block.
const SEMICOLON: &str =
    "a `;` stands only behind the last value of a block, which the block then does not give";

/// What only the parser knows of some tokens, by their place in the list.
/// The formatter sets its spaces by it.
#[derive(Default)]
pub struct Notes {
    /// Each `-` that stands in front of a value, like the one of `-x`.
    pub negations: Vec<usize>,
    /// Each sign that is the name of a method, like the `+` of
    /// `+ C { .. }`.
    pub sign_names: Vec<usize>,
    /// Each `<` and `>` around the type of a template struct, like the 2
    /// of `Pair<R>`. A `>=` among them is that `>` with a `=` typed right
    /// behind it.
    pub type_brackets: Vec<usize>,
}

/// Reads the tokens of 1 text into `program`, after what it holds already.
pub fn parse(tokens: Vec<Token>, program: &mut Program) -> Result<Notes, Error> {
    let mut parser = Parser {
        tokens,
        at: 0,
        bare: false,
        lines: true,
        notes: Notes::default(),
    };
    loop {
        // A name with a capital first letter is a struct, any other name is
        // a function.
        let names_struct = matches!(parser.peek(), TokenKind::Ident(name) if starts_capital(name));
        match parser.peek() {
            TokenKind::End => break,
            // A name with a value is a constant. No word marks it, it
            // stands in capitals.
            _ if names_struct
                && matches!(parser.peek_at(1), TokenKind::Equals | TokenKind::Colon) =>
            {
                program.constants.push(parser.named_value()?);
            }
            // The block of a struct holds its fields or its methods.
            _ if names_struct && parser.heads_methods() => {
                program.impls.push(parser.methods()?);
            }
            _ if names_struct => program.structs.push(parser.structure()?),
            _ => program.functions.push(parser.function(ITEM, false)?),
        }
    }
    Ok(parser.notes)
}

struct Parser {
    tokens: Vec<Token>,
    at: usize,
    /// The code is the condition of an `if`. There a `{` behind a name
    /// starts the block of the `if`, not a struct value.
    bare: bool,
    /// A line break ends a value here: in the statements of a block, in
    /// the value of a constant and in a body behind a `=`. There a sign or a
    /// `(` at the start of a new line goes on with nothing, it starts the
    /// next statement or the next method. Inside a `( )` and in a struct
    /// value a line break ends nothing.
    lines: bool,
    notes: Notes,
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

    /// The `name: Type` pieces of a list, up to `close`. `owner` is the
    /// struct whose fields they are, None for the parameters of a function.
    /// The parameters have a `,` between them. The fields have none, each
    /// is known by its `:`.
    fn bindings(
        &mut self,
        close: &TokenKind,
        wanted: &str,
        owner: Option<&str>,
    ) -> Result<Vec<Binding>, Error> {
        let mut bindings = Vec::new();
        while self.peek() != close {
            if let Some(owner) = owner
                && self.heads_method(0)
            {
                let pos = self.advance().pos;
                return Err(Error::at(
                    pos,
                    format!(
                        "a method of `{owner}` stands in a block of its own, `{owner} {{ .. }}` with no fields"
                    ),
                ));
            }
            let (name, pos) = self.name(wanted)?;
            self.expect(&TokenKind::Colon, "`:`")?;
            let ty = self.type_name("a type")?;
            bindings.push(Binding { name, pos, ty });
            if owner.is_some() {
                self.no_comma("the fields of a struct have no `,` between them")?;
            } else if !self.eat(&TokenKind::Comma) {
                break;
            }
        }
        Ok(bindings)
    }

    /// Refuses a `,` where a list has none between its pieces.
    fn no_comma(&mut self, problem: &str) -> Result<(), Error> {
        if self.peek() == &TokenKind::Comma {
            return Err(Error::at(self.advance().pos, problem));
        }
        Ok(())
    }

    /// Refuses a `;` behind a piece that has no value to drop.
    fn no_semicolon(&mut self) -> Result<(), Error> {
        if self.peek() == &TokenKind::Semicolon {
            return Err(Error::at(self.advance().pos, SEMICOLON));
        }
        Ok(())
    }

    /// The next token starts a new line where a line break ends a value.
    fn line_ends(&self) -> bool {
        self.lines
            && self.at > 0
            && self.tokens[self.at - 1].pos.line < self.tokens[self.at].pos.line
    }

    /// The token `ahead` tokens after the next one is a type, a name with
    /// a capital first letter.
    fn type_at(&self, ahead: usize) -> bool {
        matches!(self.peek_at(ahead), TokenKind::Ident(name) if starts_capital(name))
    }

    /// A method starts `ahead` tokens after the next one: a sign, or a
    /// name with its parameters, a `->` or its body behind it. A field is
    /// a name with a `:` behind it.
    fn heads_method(&self, ahead: usize) -> bool {
        let body = |kind: &TokenKind| {
            matches!(
                kind,
                TokenKind::LeftBrace | TokenKind::Arrow | TokenKind::Equals
            )
        };
        match self.peek_at(ahead) {
            TokenKind::Ident(_) => {
                let next = self.peek_at(ahead + 1);
                let typed = self
                    .behind_type(ahead + 1)
                    .is_some_and(|behind| body(&behind));
                next == &TokenKind::LeftParen || body(next) || typed
            }
            other => sign(other).is_some(),
        }
    }

    /// The block behind the name of a struct holds its methods.
    fn heads_methods(&self) -> bool {
        self.peek_at(1) == &TokenKind::LeftBrace && self.heads_method(2)
    }

    /// A struct, like `Point { x: R y: R }`.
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
        if self.peek() == &TokenKind::Less {
            return Err(Error::at(
                self.advance().pos,
                format!(
                    "`{name}` has no `< >` here: a field of the type `{ANY}` makes a struct a template, and its methods are for every `{name}`"
                ),
            ));
        }
        self.expect(&TokenKind::LeftBrace, "`{`")?;
        let fields = self.bindings(&TokenKind::RightBrace, "a field name", Some(&name))?;
        self.expect(&TokenKind::RightBrace, "`}`")?;
        Ok(Struct { name, pos, fields })
    }

    /// The methods of a struct, like `Point { length { .. } }`. No word
    /// marks the block: it holds functions where a struct holds fields.
    fn methods(&mut self) -> Result<Impl, Error> {
        let (name, pos) = self.name("a struct name")?;
        let target = TypeName {
            name,
            pos,
            of: None,
        };
        self.expect(&TokenKind::LeftBrace, "`{`")?;
        let mut methods = Vec::new();
        while !self.eat(&TokenKind::RightBrace) {
            if matches!(self.peek(), TokenKind::Ident(_)) && self.peek_at(1) == &TokenKind::Colon {
                let pos = self.advance().pos;
                return Err(Error::at(
                    pos,
                    format!(
                        "a field of `{0}` stands in a block of its own, `{0} {{ .. }}` with no methods",
                        target.name
                    ),
                ));
            }
            methods.push(self.function("a method or `}`", true)?);
        }
        Ok(Impl { target, methods })
    }

    /// A function, from its name on. `method` says it is a method of a
    /// struct, where its name can be a sign, like `+ C { .. }`. One that
    /// takes no value has no `()`, like `main { .. }`. One that takes 1
    /// value has only the type of it, like `double R { .. }`, and the
    /// value is `a`. A body that is 1 value can stand behind a `=` with
    /// no `{ }`, like `double R = 2 * a`, and ends with its line. A head
    /// with nothing behind it on its line has no body: a function of the
    /// C library.
    fn function(&mut self, wanted: &str, method: bool) -> Result<Function, Error> {
        let at = self.at;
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
                Some(op) if method => {
                    self.notes.sign_names.push(at);
                    op.sign().to_string()
                }
                Some(op) => {
                    return Err(Error::at(
                        pos,
                        format!(
                            "`{}` can only be defined as a method of a struct",
                            op.sign()
                        ),
                    ));
                }
                None => return Err(unexpected(wanted, &other, pos)),
            },
        };
        let params = if self.peek() == &TokenKind::LeftParen {
            let open = self.advance().pos;
            let params = self.bindings(&TokenKind::RightParen, "a parameter name", None)?;
            self.expect(&TokenKind::RightParen, "`,` or `)`")?;
            match params.as_slice() {
                [] => {
                    return Err(Error::at(
                        open,
                        format!("`{name}` takes no parameters, so it has no `()`"),
                    ));
                }
                [only] => {
                    return Err(Error::at(
                        only.pos,
                        format!(
                            "`{name}` takes 1 parameter, so it has only the type and no `()`, like `{name} {}`, and the parameter is `{PARAM}`",
                            only.ty.name
                        ),
                    ));
                }
                _ => params,
            }
        } else if self.type_at(0) {
            let ty = self.type_name("a type")?;
            vec![Binding {
                name: PARAM.to_string(),
                pos: ty.pos,
                ty,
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
            let body = Some(Block {
                statements: Vec::new(),
                tail: Some(Box::new(value)),
                end,
            });
            return Ok(Function {
                name,
                pos,
                params,
                result,
                body,
            });
        }
        if self.peek() != &TokenKind::LeftBrace {
            if self.line_ends() || self.peek() == &TokenKind::End {
                return Ok(Function {
                    name,
                    pos,
                    params,
                    result,
                    body: None,
                });
            }
            let wanted = match (params.is_empty(), &result) {
                (true, None) => "`(`, a type, `->`, `=` or `{`",
                (false, None) => "`->`, `=` or `{`",
                (_, Some(_)) => "`=` or `{`",
            };
            let Token { kind, pos, .. } = self.advance();
            return Err(unexpected(wanted, &kind, pos));
        }
        // Fields behind a name with a small first letter: a struct that
        // was named like a function. A new name of a body reads like a
        // field, but has a `=` behind its type.
        let fields = matches!(self.peek_at(1), TokenKind::Ident(_))
            && self.peek_at(2) == &TokenKind::Colon
            && self.behind_type(3) != Some(TokenKind::Equals);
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
        let line = replace(&mut self.lines, true);
        let mut statements = Vec::new();
        let mut tail = None;
        while self.peek() != &TokenKind::RightBrace {
            // A name with a `:` behind it is new here, with its type
            // written.
            if matches!(self.peek(), TokenKind::Ident(_)) && self.peek_at(1) == &TokenKind::Colon {
                statements.push(self.declaration()?);
                continue;
            }
            let expr = if self.peek() == &TokenKind::If {
                let pos = self.advance().pos;
                self.branch(pos)?
            } else {
                self.expr()?
            };
            if self.peek() == &TokenKind::Equals {
                let pos = self.advance().pos;
                let value = self.expr()?;
                self.no_semicolon()?;
                statements.push(Statement::Assign {
                    target: expr,
                    pos,
                    value,
                });
                continue;
            }
            // `total += 2` and `total++` make the new value from the old
            // one. Like a `=` they are statements and give no value.
            if matches!(self.peek(), TokenKind::PlusEquals | TokenKind::PlusPlus) {
                let Token { kind, pos, .. } = self.advance();
                let value = if kind == TokenKind::PlusPlus {
                    Expr {
                        kind: ExprKind::Number(1.0),
                        pos,
                    }
                } else {
                    self.expr()?
                };
                self.no_semicolon()?;
                statements.push(Statement::Update {
                    target: expr,
                    pos,
                    value,
                });
                continue;
            }
            // The value the block ends with is what it gives. A `;`
            // behind that value drops it. A value with more code behind
            // it is taken by nothing.
            match (self.peek(), self.peek_at(1)) {
                (TokenKind::RightBrace, _) => tail = Some(Box::new(expr)),
                (TokenKind::Semicolon, TokenKind::RightBrace) => {
                    let pos = self.advance().pos;
                    statements.push(Statement::Drop { value: expr, pos });
                }
                (TokenKind::Semicolon, _) => self.no_semicolon()?,
                _ => statements.push(Statement::Expr(expr)),
            }
        }
        let end = self.expect(&TokenKind::RightBrace, "`}`")?;
        self.bare = outer;
        self.lines = line;
        Ok(Block {
            statements,
            tail,
            end,
        })
    }

    /// A new name of a function with its type written, like
    /// `total: R = 0`. Its value ends with its line.
    fn declaration(&mut self) -> Result<Statement, Error> {
        let (name, pos) = self.name("a name")?;
        self.expect(&TokenKind::Colon, "`:`")?;
        let ty = self.type_name("a type")?;
        self.expect(&TokenKind::Equals, "`=`")?;
        let value = self.expr()?;
        self.no_semicolon()?;
        Ok(Statement::Declare {
            name,
            pos,
            ty,
            value,
        })
    }

    /// A constant, like `TAU = 2 * PI` or `HALF: R = 0.5`. Its value
    /// ends with its line.
    fn named_value(&mut self) -> Result<Constant, Error> {
        let (name, pos) = self.name("a name")?;
        let ty = if self.eat(&TokenKind::Colon) {
            Some(self.type_name("a type")?)
        } else {
            None
        };
        self.expect(&TokenKind::Equals, "`=`")?;
        let value = self.expr()?;
        self.no_semicolon()?;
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
                    ExprKind::Literal { name, fields }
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

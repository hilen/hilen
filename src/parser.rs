mod cases;
mod expr;
mod flow;
mod import;
mod methods;
mod types;

use std::{collections::HashSet, mem::replace};

use crate::{
    ast::{
        BinaryOp, Binding, Block, Body, Constant, Expr, ExprKind, Function, PARAM, Program,
        Receiver, Statement, Struct, TEST,
    },
    error::{Error, Pos},
    lexer::{Token, TokenKind},
    names::starts_capital,
};

/// What can stand outside every function.
const ITEM: &str = "a struct, a function, a constant or `import`";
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
    /// Each `(` that starts the value of an arm, like the one of
    /// `V4 (a + b) * 2`. A `(` right at the case holds the names of its
    /// values, so the space in front of this one stays.
    pub arm_parens: Vec<usize>,
    /// Each `[` of an index, like the one of `xs[0]`. It stands right at
    /// its value, where any other `[` starts a new value.
    pub index_brackets: Vec<usize>,
    /// Each `[` and `(` that starts the head of a function made in place,
    /// like the 2 of `fn[step](a: R)`. They stand right at the token in
    /// front of them.
    pub lambda_heads: Vec<usize>,
}

/// Reads the tokens of 1 text into `program`, after what it holds already.
/// `text` is the text the tokens were read from.
pub fn parse(text: &str, tokens: Vec<Token>, program: &mut Program) -> Result<Notes, Error> {
    let mut parser = Parser {
        text,
        tokens,
        at: 0,
        bare: false,
        lines: true,
        spaced: false,
        notes: Notes::default(),
        lent: HashSet::new(),
    };
    loop {
        // A name with a capital first letter is a struct, any other name is
        // a function.
        let names_struct = matches!(parser.peek(), TokenKind::Ident(name) if starts_capital(name));
        match parser.peek() {
            TokenKind::End => break,
            TokenKind::Import => parser.import(program)?,
            // The words of explicit code say what an item is.
            TokenKind::Fn => {
                parser.advance();
                program.functions.push(parser.function(ITEM, false)?);
            }
            TokenKind::Struct => {
                parser.advance();
                program.structs.push(parser.structure()?);
            }
            TokenKind::Enum => {
                parser.advance();
                program.structs.push(parser.enumeration()?);
            }
            TokenKind::Impl => {
                parser.advance();
                program.impls.push(parser.methods()?);
            }
            TokenKind::Const => {
                parser.advance();
                program.constants.push(parser.named_value()?);
            }
            // A test has a small name behind the word. A function `test`
            // has a type, a `(`, a `->`, a `=` or its body there.
            TokenKind::Ident(word)
                if word == TEST
                    && (parser.peek_at(1) == &TokenKind::Fn
                        || matches!(parser.peek_at(1), TokenKind::Ident(name) if !starts_capital(name))) =>
            {
                program.tests.push(parser.test()?);
            }
            // A child struct has a `{` behind its parent, where a constant
            // with a type has its `=`.
            _ if names_struct && parser.heads_child() => program.structs.push(parser.structure()?),
            // A name with a value is a constant. No word marks it, it
            // stands in capitals.
            _ if names_struct
                && matches!(parser.peek_at(1), TokenKind::Equals | TokenKind::Colon) =>
            {
                program.constants.push(parser.named_value()?);
            }
            // A block that starts with a capital name holds the cases of an
            // enum. A field and a method start with a small letter, and a
            // field has a `:` behind it.
            _ if names_struct && parser.heads_enum() => {
                program.structs.push(parser.enumeration()?);
            }
            // The block of a struct holds its fields or its methods. The
            // struct of a library can have the library in front of it.
            _ if (names_struct && parser.heads_methods()) || parser.heads_library_methods() => {
                program.impls.push(parser.methods()?);
            }
            _ if names_struct => program.structs.push(parser.structure()?),
            _ => program.functions.push(parser.function(ITEM, false)?),
        }
    }
    program.lent.extend(parser.lent);
    Ok(parser.notes)
}

struct Parser<'a> {
    text: &'a str,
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
    /// The code is a value of a case, like the `3 -4` of `Rect(3 -4)`.
    /// The values there have no `,` between them, so a `-` with a space in
    /// front of it and none behind it starts the next value.
    spaced: bool,
    notes: Notes,
    /// The places of the values written with `&` in front.
    lent: HashSet<Pos>,
}

impl Parser<'_> {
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

    /// The byte of the text the next token starts at.
    fn start(&self) -> usize {
        self.tokens[self.at].range.start
    }

    /// The byte of the text behind the token that was read last.
    fn read_to(&self) -> usize {
        self.tokens[self.at.saturating_sub(1)].range.end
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
            // A parameter that the function changes has `mut` in front.
            let mutable = owner.is_none() && self.eat(&TokenKind::Mut);
            let (name, pos) = self.name(wanted)?;
            self.expect(&TokenKind::Colon, "`:`")?;
            let lent = owner.is_none() && self.eat(&TokenKind::Ampersand);
            let ty = self.type_name("a type")?;
            bindings.push(Binding {
                name,
                pos,
                ty,
                mutable,
                lent,
            });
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
            && self.tokens[self.at - 1].last_line < self.tokens[self.at].pos.line
    }

    /// A type starts `ahead` tokens after the next one: a name with a
    /// capital first letter, one with a library in front of it, like
    /// `geo.Point`, or an array or a dictionary type, like `[R]`.
    fn type_at(&self, ahead: usize) -> bool {
        self.capital_at(ahead)
            || self.library_at(ahead)
            || self.peek_at(ahead) == &TokenKind::LeftBracket
    }

    /// The token `ahead` tokens after the next one is a name with a
    /// capital first letter.
    fn capital_at(&self, ahead: usize) -> bool {
        matches!(self.peek_at(ahead), TokenKind::Ident(name) if starts_capital(name))
    }

    /// A type with a library in front of it starts `ahead` tokens after
    /// the next one, like `geo.Point`.
    pub(super) fn library_at(&self, ahead: usize) -> bool {
        matches!(self.peek_at(ahead), TokenKind::Ident(name) if !starts_capital(name))
            && self.peek_at(ahead + 1) == &TokenKind::Dot
            && self.capital_at(ahead + 2)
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
            // A function called on the name of the type.
            TokenKind::Static => true,
            TokenKind::Ident(_) => {
                let head = self.behind_declared(ahead + 1);
                let next = self.peek_at(head);
                let typed = self.behind_type(head).is_some_and(|behind| body(&behind));
                next == &TokenKind::LeftParen || body(next) || typed
            }
            other => sign(other).is_some(),
        }
    }

    /// The block behind the name of a struct holds its methods. A block
    /// of methods has no `< >`, but one written there still marks it.
    fn heads_methods(&self) -> bool {
        let open = self.behind_declared(1);
        self.peek_at(open) == &TokenKind::LeftBrace && self.heads_method(open + 1)
    }

    /// The block behind the name of a struct, and behind the `< >` of its
    /// type names, holds the cases of an enum.
    fn heads_enum(&self) -> bool {
        let open = self.behind_declared(1);
        self.peek_at(open) == &TokenKind::LeftBrace
            && self.capital_at(open + 1)
            && self.peek_at(open + 2) != &TokenKind::Colon
    }

    /// A struct with a parent starts here, like `Dog: Animal { .. }`.
    fn heads_child(&self) -> bool {
        let colon = self.behind_declared(1);
        self.peek_at(colon) == &TokenKind::Colon
            && self.behind_type(colon + 1) == Some(TokenKind::LeftBrace)
    }

    /// A block of methods starts here for a struct with its library in
    /// front of it, like `geo.Point { length { .. } }`.
    fn heads_library_methods(&self) -> bool {
        self.library_at(0) && self.peek_at(3) == &TokenKind::LeftBrace && self.heads_method(4)
    }

    /// A struct, like `Point { x: R y: R }`.
    fn structure(&mut self) -> Result<Struct, Error> {
        let start = self.start();
        let (name, pos) = self.name("a struct name")?;
        if self.peek() == &TokenKind::LeftParen {
            return Err(Error::at(
                pos,
                format!(
                    "`{name}` starts with a capital letter, so it is a struct, the name of a function starts with a small letter"
                ),
            ));
        }
        let types = self.declared()?;
        let parent = if self.eat(&TokenKind::Colon) {
            Some(self.plain_type("a parent struct")?)
        } else {
            None
        };
        self.expect(&TokenKind::LeftBrace, "`{`")?;
        if parent.is_some() && self.capital_at(0) {
            return Err(Error::at(
                self.advance().pos,
                format!("`{name}` has a parent, so it is a struct and holds fields, no cases"),
            ));
        }
        let fields = self.bindings(&TokenKind::RightBrace, "a field name", Some(&name))?;
        self.expect(&TokenKind::RightBrace, "`}`")?;
        Ok(Struct {
            name,
            pos,
            types,
            parent,
            fields,
            cases: Vec::new(),
            whole: start..self.read_to(),
        })
    }

    /// A test, from the word `test` on: its name and its body. Explicit
    /// code writes it like a function, `test fn adds() -> Void { .. }`.
    fn test(&mut self) -> Result<Function, Error> {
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
            on_type: None,
            receiver: None,
        })
    }

    /// A function, from its name on. `method` says it is a method of a
    /// struct, where its name can be a sign, like `+ C { .. }`. One that
    /// takes no value needs no `()`, like `main { .. }`. One that takes 1
    /// value can have only the type of it, like `double R { .. }`, and the
    /// value is `a`. A body that is 1 value can stand behind a `=` with
    /// no `{ }`, like `double R = 2 * a`, and ends with its line.
    fn function(&mut self, wanted: &str, method: bool) -> Result<Function, Error> {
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
        let types = if self.peek() == &TokenKind::Less && self.touches() {
            if BinaryOp::of_sign(&name).is_some() {
                return Err(Error::at(
                    self.advance().pos,
                    "a sign has no `< >`, only a method with a name declares type names, like `map<Other>`",
                ));
            }
            self.declared()?
        } else {
            Vec::new()
        };
        let mut receiver = None;
        let params = if self.peek() == &TokenKind::LeftParen {
            self.advance();
            // The head of a method can write its `self`, the first in the
            // `( )`, like `fn shift(mut self: Point, a: R)`.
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
                name: PARAM.to_string(),
                pos: ty.pos,
                ty,
                mutable: false,
                lent: false,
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
            let body = Body::Code(Block {
                statements: Vec::new(),
                tail: Some(Box::new(value)),
                end,
            });
            return Ok(Function {
                name,
                pos,
                types,
                params,
                result,
                body,
                head,
                whole: start..self.read_to(),
                on_type: None,
                receiver,
            });
        }
        if self.peek() != &TokenKind::LeftBrace {
            if self.line_ends() || self.peek() == &TokenKind::End {
                return Err(Error::at(
                    pos,
                    format!(
                        "`{name}` needs a body, a C function stands in a block like `import C {{ {name} R -> R }}`"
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
        if let Some(changes) = self.hidden_body() {
            return Ok(Function {
                name,
                pos,
                types,
                params,
                result,
                body: Body::Hidden { changes },
                head,
                whole: start..self.read_to(),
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
        Ok(Function {
            name,
            pos,
            types,
            params,
            result,
            body,
            head,
            whole: start..self.read_to(),
            on_type: None,
            receiver,
        })
    }

    /// A `=` stands on the line of the token `ahead` tokens after the
    /// next one. A new name with a function type has it behind the type,
    /// like `f: R -> R = 2 * a`, where a field has none.
    fn line_assigns(&self, ahead: usize) -> bool {
        let start = (self.at + ahead).min(self.tokens.len() - 1);
        let line = self.tokens[start].pos.line;
        self.tokens[start..]
            .iter()
            .take_while(|token| token.pos.line == line)
            .any(|token| token.kind == TokenKind::Equals)
    }

    /// Steps over a body of `{ .. }` or of `{ self = .. }` when one starts
    /// here, and says if it is the one with `self`. Such a body stands in
    /// the header of a library, in the place of code the library file
    /// holds.
    fn hidden_body(&mut self) -> Option<bool> {
        let dots = |at: usize| {
            self.peek_at(at) == &TokenKind::DotDot && self.peek_at(at + 1) == &TokenKind::RightBrace
        };
        let assigns =
            self.peek_at(1) == &TokenKind::SelfValue && self.peek_at(2) == &TokenKind::Equals;
        let (changes, length) = if dots(1) {
            (false, 3)
        } else if assigns && dots(3) {
            (true, 5)
        } else {
            return None;
        };
        for _ in 0..length {
            self.advance();
        }
        Some(changes)
    }

    fn block(&mut self) -> Result<Block, Error> {
        self.expect(&TokenKind::LeftBrace, "`{`")?;
        let outer = replace(&mut self.bare, false);
        let line = replace(&mut self.lines, true);
        let spaced = replace(&mut self.spaced, false);
        let mut statements = Vec::new();
        let mut tail = None;
        while self.peek() != &TokenKind::RightBrace {
            // A name with a `:` behind it is new here, with its type
            // written, and so is a name behind `let`.
            let fresh = self.eat(&TokenKind::Let);
            if fresh
                || (matches!(self.peek(), TokenKind::Ident(_))
                    && self.peek_at(1) == &TokenKind::Colon)
            {
                statements.push(self.declaration(fresh)?);
                continue;
            }
            if let Some(statement) = self.flow()? {
                statements.push(statement);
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
                if self.eat(&TokenKind::Else) {
                    let otherwise = self.block()?;
                    self.no_semicolon()?;
                    statements.push(Statement::Guard {
                        target: expr,
                        ty: None,
                        pos,
                        value,
                        otherwise,
                        fresh: false,
                    });
                    continue;
                }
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
                        kind: ExprKind::Whole(1),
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
        self.spaced = spaced;
        Ok(Block {
            statements,
            tail,
            end,
        })
    }

    /// A new name of a function with its type written, like
    /// `total: R = 0`, or behind `let`, which `fresh` says, like
    /// `let total = 0` or `let total: R = 0`. Its value ends with its
    /// line, or with the block of an `else` behind it, which makes it a
    /// guard.
    fn declaration(&mut self, fresh: bool) -> Result<Statement, Error> {
        let (name, pos) = self.name("a name")?;
        let ty = if fresh && self.peek() != &TokenKind::Colon {
            None
        } else {
            self.expect(&TokenKind::Colon, "`:`")?;
            Some(self.type_name("a type")?)
        };
        let equals = self.expect(&TokenKind::Equals, "`=`")?;
        let value = self.expr()?;
        if self.eat(&TokenKind::Else) {
            let otherwise = self.block()?;
            self.no_semicolon()?;
            return Ok(Statement::Guard {
                target: Expr {
                    kind: ExprKind::Variable(name),
                    pos,
                },
                ty,
                pos: equals,
                value,
                otherwise,
                fresh,
            });
        }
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
        let start = self.start();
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
            whole: start..self.read_to(),
        })
    }
}

/// The sign a token is, when a method can have it as its name.
fn sign(kind: &TokenKind) -> Option<BinaryOp> {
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

//! Enums: the block of an enum with its cases, a case as a value, and a
//! match, which runs the arm of the case a value is.

pub(super) mod nested;

use std::mem::replace;

use nested::{Pattern, Row, expand};

use super::{Parser, unexpected};
use crate::{
    ast::{ANY_CASE, Bind, Block, Case, Expr, ExprKind, Struct, TypeName},
    error::{Error, Pos},
    lexer::{Token, TokenKind},
    names::starts_capital,
};

impl Parser<'_> {
    /// An enum, like `Ip { V4 V6 }`. Its block holds only its cases, its
    /// methods stand in a block of their own, like the ones of a struct.
    pub(super) fn enumeration(&mut self) -> Result<Struct, Error> {
        let start = self.start();
        let (name, pos) = self.name("an enum name")?;
        let types = self.declared(true)?;
        self.expect(&TokenKind::LeftBrace, "`{`")?;
        let mut cases = Vec::new();
        while !self.eat(&TokenKind::RightBrace) {
            if self.capital_at(0) {
                cases.push(self.case_definition()?);
                continue;
            }
            let method = self.heads_method(0);
            let at = self.advance().pos;
            if method {
                return Err(Error::at(
                    at,
                    format!(
                        "a method of `{name}` stands in a block of its own, `{name} {{ .. }}` with no cases"
                    ),
                ));
            }
            return Err(Error::at(
                at,
                "an enum holds cases, each starts with a capital letter, like `V4`",
            ));
        }
        Ok(Struct {
            name,
            pos,
            types,
            parent: None,
            fields: Vec::new(),
            cases,
            whole: start..self.read_to(),
            last_line: self.read_to_line(),
        })
    }

    /// A case of an enum, with the types of its values in `()` and no `,`
    /// between them, like `Rect(F64 F64)`.
    fn case_definition(&mut self) -> Result<Case, Error> {
        let (name, pos) = self.name("a case")?;
        // A body behind the name: a method that was named like a case.
        if matches!(
            self.peek(),
            TokenKind::LeftBrace | TokenKind::Equals | TokenKind::Arrow
        ) {
            return Err(Error::at(
                pos,
                format!(
                    "`{name}` starts with a capital letter, the name of a method starts with a small letter"
                ),
            ));
        }
        let mut data = Vec::new();
        if self.peek() == &TokenKind::LeftParen && !self.line_ends() {
            let open = self.advance().pos;
            while self.peek() != &TokenKind::RightParen {
                data.push(self.type_name("a type")?);
                self.no_comma("the types of a case have no `,` between them")?;
            }
            self.expect(&TokenKind::RightParen, "`)`")?;
            if data.is_empty() {
                return Err(no_values(&name, open));
            }
        }
        Ok(Case { name, pos, data })
    }

    /// A case as a value, behind its name: its values in `()` when it has
    /// them. `ty` is the enum in front of it, like the `Ip` of `Ip.V4`.
    pub(super) fn case(
        &mut self,
        ty: Option<TypeName>,
        name: String,
        pos: Pos,
    ) -> Result<Expr, Error> {
        let args = if !self.line_ends() && self.peek() == &TokenKind::LeftParen {
            let open = self.advance().pos;
            let args = self.case_args()?;
            if args.is_empty() {
                return Err(no_values(&name, open));
            }
            Some(args)
        } else {
            None
        };
        Ok(Expr {
            kind: ExprKind::Case { ty, name, args },
            pos,
        })
    }

    /// The values of a case, behind its `(`. They have no `,` between
    /// them.
    fn case_args(&mut self) -> Result<Vec<Expr>, Error> {
        let outer = replace(&mut self.bare, false);
        let line = replace(&mut self.lines, false);
        let spaced = replace(&mut self.spaced, true);
        let mut args = Vec::new();
        while self.peek() != &TokenKind::RightParen {
            args.push(self.expr()?);
            self.no_comma("the values of a case have no `,` between them")?;
        }
        self.expect(&TokenKind::RightParen, "`)`")?;
        self.bare = outer;
        self.lines = line;
        self.spaced = spaced;
        Ok(args)
    }

    /// The next token is a `-` that starts the next value of a case: it
    /// has a space in front of it and none behind it, like the one of
    /// `Rect(3 -4)`.
    pub(super) fn next_value(&self) -> bool {
        let tokens = &self.tokens;
        let at = self.at;
        self.spaced
            && self.peek() == &TokenKind::Minus
            && at > 0
            && at + 1 < tokens.len()
            && tokens[at - 1].range.end < tokens[at].range.start
            && tokens[at].range.end == tokens[at + 1].range.start
    }

    /// A case of an enum starts `ahead` tokens after the next one, where a
    /// block of methods stands: a capital name with no body behind it, or
    /// with the types of its values in `()`.
    pub(super) fn heads_case(&self, ahead: usize) -> bool {
        if !self.capital_at(ahead) {
            return false;
        }
        match self.peek_at(ahead + 1) {
            TokenKind::LeftBrace | TokenKind::Equals | TokenKind::Arrow => false,
            // The parameters of a method have a `:` behind their names.
            TokenKind::LeftParen => self.peek_at(ahead + 3) != &TokenKind::Colon,
            _ => true,
        }
    }

    /// The arms of a match start `ahead` tokens after the next one: a case
    /// or a `_`. A case with its enum in front of it can have a library in
    /// front of that, like `geo.Shape.Circle(r)`.
    pub(super) fn arms_at(&self, ahead: usize) -> bool {
        self.capital_at(ahead)
            || matches!(self.peek_at(ahead), TokenKind::Ident(arm) if arm == ANY_CASE)
            || (self.library_at(ahead) && self.peek_at(ahead + 3) == &TokenKind::Dot)
    }

    /// The case of the next arm has its enum in front of it, like
    /// `Shape.Circle(r)`, `Option<F64>.Some(x)` or `geo.Shape.Circle(r)`.
    fn owner_at(&self) -> bool {
        (self.capital_at(0) && matches!(self.peek_at(1), TokenKind::Dot | TokenKind::Less))
            || (self.library_at(0) && self.peek_at(3) == &TokenKind::Dot)
    }

    /// The next token stands right at the one before it, with no space.
    pub(super) fn touches(&self) -> bool {
        self.at > 0 && self.tokens[self.at - 1].range.end == self.tokens[self.at].range.start
    }

    /// The arms of a match behind its value, in `{ }`.
    pub(super) fn matching(&mut self, value: Expr) -> Result<Expr, Error> {
        let open = self.expect(&TokenKind::LeftBrace, "`{`")?;
        let outer = replace(&mut self.bare, false);
        let line = replace(&mut self.lines, true);
        let spaced = replace(&mut self.spaced, false);
        let mut arms = Vec::new();
        while self.peek() != &TokenKind::RightBrace {
            arms.push(self.arm()?);
        }
        self.expect(&TokenKind::RightBrace, "`}`")?;
        self.bare = outer;
        self.lines = line;
        self.spaced = spaced;
        let pos = value.pos;
        Ok(Expr {
            kind: ExprKind::Match {
                value: Box::new(value),
                arms: expand(arms, self.text)?,
                open,
            },
            pos,
        })
    }

    /// 1 arm: a case with a name for each of its values in `()` right
    /// behind it, or `_`, then a `=>` or none, and on the same line a value
    /// or a block. The case can have its enum in front of it.
    fn pattern(&mut self) -> Result<Pattern, Error> {
        let owner = if self.owner_at() {
            Some(self.arm_enum()?)
        } else {
            None
        };
        let Token { kind, pos, .. } = self.advance();
        let case = match kind {
            TokenKind::Ident(name) if name == ANY_CASE && owner.is_none() => None,
            TokenKind::Ident(name) if starts_capital(&name) => Some(name),
            other => {
                let wanted = if owner.is_some() {
                    "a case of the enum"
                } else {
                    "a case like `Circle(r)`, `_` or `}`"
                };
                return Err(unexpected(wanted, &other, pos));
            }
        };
        let mut binds = Vec::new();
        if let Some(name) = &case
            && self.peek() == &TokenKind::LeftParen
            && self.touches()
        {
            let open = self.advance().pos;
            loop {
                if self.capital_at(0) || self.owner_at() {
                    binds.push(self.pattern()?);
                    continue;
                }
                let Token { kind, pos, .. } = self.advance();
                match kind {
                    TokenKind::RightParen => break,
                    TokenKind::Ident(bind) if bind == ANY_CASE => {
                        binds.push(Pattern::Name(Bind {
                            name: None,
                            pos,
                            ty: None,
                        }));
                    }
                    // A name can have its type behind it, like `r: F64`.
                    TokenKind::Ident(bind) => {
                        let ty = if self.eat(&TokenKind::Colon) {
                            Some(self.plain_type("a type")?)
                        } else {
                            None
                        };
                        binds.push(Pattern::Name(Bind {
                            name: Some(bind),
                            pos,
                            ty,
                        }));
                    }
                    TokenKind::Comma => {
                        return Err(Error::at(
                            pos,
                            "the names of a case have no `,` between them",
                        ));
                    }
                    other => return Err(unexpected("a name or `)`", &other, pos)),
                }
            }
            if binds.is_empty() {
                return Err(no_values(name, open));
            }
        }
        Ok(Pattern::Head {
            case,
            owner,
            pos,
            binds,
        })
    }

    fn arm(&mut self) -> Result<Row, Error> {
        let pattern = self.pattern()?;
        let pos = pattern.pos();
        self.eat(&TokenKind::FatArrow);
        if self.line_ends() || matches!(self.peek(), TokenKind::End | TokenKind::RightBrace) {
            return Err(Error::at(
                pos,
                "an arm has its value on the line of its case, like `V4 4` or `V4 { .. }`",
            ));
        }
        let body = if self.peek() == &TokenKind::LeftBrace {
            self.block()?
        } else {
            if self.peek() == &TokenKind::LeftParen {
                self.notes.arm_parens.push(self.at);
            }
            let value = self.expr()?;
            Block {
                statements: Vec::new(),
                tail: Some(Box::new(value)),
                end: pos,
            }
        };
        Ok(Row::new(pattern, body))
    }

    /// The enum in front of the case of an arm, with the library in front
    /// of it and its types in `< >`, up to the `.` behind it. A type name
    /// reads a case behind its enum as a type, so it is not read here.
    fn arm_enum(&mut self) -> Result<TypeName, Error> {
        let library = if self.library_at(0) {
            let (library, _) = self.name("a library")?;
            self.advance();
            Some(library)
        } else {
            None
        };
        let (name, pos) = self.name("an enum")?;
        let args = if self.peek() == &TokenKind::Less {
            self.written_types()?
        } else {
            Vec::new()
        };
        self.expect(&TokenKind::Dot, "`.` and a case")?;
        Ok(TypeName {
            library,
            name,
            pos,
            args,
            list: None,
        })
    }
}

/// The error for a `()` with nothing in it behind a case.
fn no_values(name: &str, open: Pos) -> Error {
    Error::at(
        open,
        format!("`{name}` holds no value here, so it has no `()`"),
    )
}

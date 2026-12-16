//! The enums of a body: a case as a value, like `Ip.V4` or `Circle(2)`,
//! and the arms of a match, like `ip { V4 4 V6 6 }`.

use std::mem::replace;

use super::Body;
use crate::{
    ast::ANY_CASE,
    lexer::TokenKind,
    lsp::{
        index::{Dot, EmptyMatch, Local, LocalKind, Role, Symbol, Ty},
        known::Told,
    },
    names::starts_capital,
};

impl Body<'_> {
    /// The arms of a match start at `at`: a case or a `_`.
    pub(super) fn arms_at(&self, at: usize) -> bool {
        matches!(self.kind(at), Some(TokenKind::Ident(name)) if starts_capital(name) || name == ANY_CASE)
    }

    /// The `{` at this token holds the arms of a match on the value in
    /// front of it: it stands on the line of the value, outside the
    /// condition of an `if`, with a case or a `_` behind it.
    pub(super) fn matches_here(&self) -> bool {
        let line = |at: usize| self.tokens.get(at).map(|token| token.pos.line);
        let last = |at: usize| self.tokens.get(at).map(|token| token.last_line);
        !self.condition
            && self.at > 0
            && last(self.at - 1) == line(self.at)
            && self.arms_at(self.at + 1)
    }

    /// The `{` at this token stands like the one of a match, with its `}`
    /// right behind it: a match whose arms are not written yet.
    pub(super) fn empty_match_here(&self) -> bool {
        let line = |at: usize| self.tokens.get(at).map(|token| token.pos.line);
        let last = |at: usize| self.tokens.get(at).map(|token| token.last_line);
        !self.condition
            && self.at > 0
            && last(self.at - 1) == line(self.at)
            && self.kind(self.at + 1) == Some(&TokenKind::RightBrace)
    }

    /// Notes the empty match at this token, whose value starts at the
    /// token `start`.
    pub(super) fn empty_match(&mut self, start: usize, value: Option<&Ty>) {
        let Some(value) = value else {
            return;
        };
        let line = |at: usize| self.tokens.get(at).map(|token| token.pos.line);
        let last = |at: usize| self.tokens.get(at).map(|token| token.last_line);
        let gives = start > 0 && last(start - 1) == line(start);
        self.index.empty_matches.push(EmptyMatch {
            open: self.range(self.at).start,
            value: value.clone(),
            gives,
        });
    }

    /// The name in front of a dot is an enum here, with a case behind the
    /// dot, like the `Ip` of `Ip.V4`. A constant comes first, like the
    /// compiler takes it.
    pub(super) fn names_enum(&self, name: &str) -> bool {
        let known = self.known();
        starts_capital(name) && known.is_enum(name) && known.constant(name).is_none()
    }

    /// The enum a case with no enum in front of it belongs to: the enum of
    /// the method the body is in, else the first enum with a case of the
    /// name. The compiler takes the type of the place of the value, which
    /// the tokens do not tell.
    pub(super) fn case_owner(&self, name: &str) -> Option<String> {
        if !starts_capital(name) {
            return None;
        }
        let known = self.known();
        if let Some(owner) = self.owner_name()
            && known.case(&owner, name).is_some()
        {
            return Some(owner);
        }
        known.case_owner(name).map(str::to_string)
    }

    /// The next token is a `-` that starts the next value of a case: it
    /// has a space in front of it and none behind it, like the one of
    /// `Rect(3 -4)`.
    pub(super) fn next_value(&self) -> bool {
        let at = self.at;
        let range = |at: usize| self.tokens.get(at).map(|token| token.range.clone());
        let (Some(before), Some(minus), Some(after)) =
            (range(at.wrapping_sub(1)), range(at), range(at + 1))
        else {
            return false;
        };
        self.spaced
            && self.kind(at) == Some(&TokenKind::Minus)
            && before.end < minus.start
            && minus.end == after.start
    }

    /// A case with its enum in front of it, from the enum on, like
    /// `Ip.V4`. `library` is the library written in front of the enum.
    pub(super) fn qualified(&mut self, name: &str, library: Option<&str>) -> Option<Ty> {
        let range = self.range(self.at);
        let symbol = in_library(library, Symbol::Type(Ty::Struct(name.to_string())));
        self.index.name(&range, symbol, Role::Type);
        let dot = Dot::Enum {
            library: library.map(str::to_string),
            name: name.to_string(),
        };
        self.index.dots.push((self.range(self.at + 1).start, dot));
        self.at += 2;
        let Some(TokenKind::Ident(case)) = self.kind(self.at) else {
            return None;
        };
        self.case_value(case, Some(name), library)
    }

    /// A case as a value, from its name on, with its values in `()` when
    /// it has them. `owner` is the enum written in front of it, and
    /// `library` the library in front of that.
    pub(super) fn case_value(
        &mut self,
        name: &str,
        owner: Option<&str>,
        library: Option<&str>,
    ) -> Option<Ty> {
        let range = self.range(self.at);
        let owner = match owner {
            Some(owner) => Some(owner.to_string()),
            None => self.case_owner(name),
        };
        self.at += 1;
        let values = if self.kind(self.at) == Some(&TokenKind::LeftParen) {
            self.at += 1;
            self.case_args()
        } else {
            Vec::new()
        };
        let Some(owner) = owner else {
            // The case keeps its color with no enum known for it.
            self.index.marks.push((range, Role::Case));
            return None;
        };
        let symbol = Symbol::Case {
            owner: owner.clone(),
            name: name.to_string(),
        };
        self.index
            .name(&range, in_library(library, symbol), Role::Case);
        let known = match library {
            Some(library) => self.known().within(library),
            None => self.known(),
        };
        Some(known.case_type(&owner, name, &values))
    }

    /// The values of a case, after its `(`. They have no `,` between them.
    /// Gives the type of each value, as far as the tokens tell it.
    fn case_args(&mut self) -> Vec<Option<Ty>> {
        let outer = replace(&mut self.condition, false);
        let spaced = replace(&mut self.spaced, true);
        let mut types = Vec::new();
        loop {
            match self.kind(self.at) {
                Some(TokenKind::RightParen) => {
                    self.at += 1;
                    break;
                }
                // A case with no `)` yet ends with its line of code.
                None | Some(TokenKind::Semicolon | TokenKind::RightBrace) => break,
                _ => {
                    let before = self.at;
                    let ty = self.expr();
                    if self.at == before {
                        self.at += 1;
                    } else {
                        types.push(ty);
                    }
                }
            }
        }
        self.condition = outer;
        self.spaced = spaced;
        types
    }

    /// The arms of a match, from its `{` on. `value` is the type of the
    /// value in front of the `{`. Gives the type of the value of the first
    /// arm whose type the tokens tell.
    pub(super) fn arms(&mut self, value: Option<&Ty>) -> Option<Ty> {
        let owner = value.and_then(Ty::owner).map(str::to_string);
        // The types of a template enum the value tells.
        let told = match value {
            Some(ty @ Ty::Of(..)) => self.known().told_of(ty),
            _ => Told::default(),
        };
        let outer = replace(&mut self.condition, false);
        let spaced = replace(&mut self.spaced, false);
        self.at += 1;
        let mut gives = None;
        loop {
            match self.kind(self.at) {
                Some(TokenKind::RightBrace) => {
                    self.at += 1;
                    break;
                }
                None => break,
                Some(TokenKind::Ident(name)) if name == ANY_CASE => self.at += 1,
                Some(TokenKind::Ident(name)) if starts_capital(name) || self.library_arm() => {
                    self.arm(owner.as_deref(), &told);
                }
                // A piece that starts no arm, like one that is still typed.
                _ => {
                    self.at += 1;
                    continue;
                }
            }
            if self.kind(self.at) == Some(&TokenKind::FatArrow) {
                self.at += 1;
            }
            let ty = if self.kind(self.at) == Some(&TokenKind::LeftBrace) {
                self.block()
            } else {
                self.expr()
            };
            if gives.is_none() {
                gives = ty;
            }
        }
        self.condition = outer;
        self.spaced = spaced;
        gives
    }

    /// The arm at this token has a library in front of its enum, like
    /// `geo.Shape.Circle(r)`.
    fn library_arm(&self) -> bool {
        matches!(self.kind(self.at), Some(TokenKind::Ident(name)) if !starts_capital(name))
            && self.kind(self.at + 1) == Some(&TokenKind::Dot)
            && matches!(self.kind(self.at + 2), Some(TokenKind::Ident(name)) if starts_capital(name))
            && self.kind(self.at + 3) == Some(&TokenKind::Dot)
    }

    /// The enum in front of the case of an arm, with the library in front
    /// of it and its types in `< >`, up to the `.` behind it, like the
    /// `Option<F64>` of `Option<F64>.Some(x)`. Gives its name, None when the
    /// case has no enum in front of it.
    fn arm_enum(&mut self) -> Option<String> {
        let library = match self.kind(self.at) {
            Some(TokenKind::Ident(library)) if self.library_arm() => {
                self.mark(Role::Library);
                self.at += 1;
                Some(library.as_str())
            }
            _ => None,
        };
        let Some(TokenKind::Ident(name)) = self.kind(self.at) else {
            return None;
        };
        if library.is_none()
            && !matches!(
                self.kind(self.at + 1),
                Some(TokenKind::Dot | TokenKind::Less)
            )
        {
            return None;
        }
        let range = self.range(self.at);
        let symbol = in_library(library, Symbol::Type(Ty::Struct(name.clone())));
        self.index.name(&range, symbol, Role::Type);
        self.at += 1;
        if self.kind(self.at) == Some(&TokenKind::Less) {
            self.at += 1;
            while let Some(found) = self.index.written_type(self.tokens, self.at, self.end) {
                self.at = found.next;
                if self.kind(self.at) != Some(&TokenKind::Comma) {
                    break;
                }
                self.at += 1;
            }
            if self.kind(self.at) == Some(&TokenKind::Greater) {
                self.at += 1;
            }
        }
        if self.kind(self.at) == Some(&TokenKind::Dot) {
            self.at += 1;
        }
        Some(name.clone())
    }

    /// The case of an arm, from its enum or its name on, with the names of
    /// its values in `()` right behind it, each with its type or none. Each
    /// name is a local of the type of its value. `owner` is the enum of the
    /// value of the match, and `told` the types of its type names.
    fn arm(&mut self, owner: Option<&str>, told: &Told) {
        let written = self.arm_enum();
        let owner = owner.or(written.as_deref());
        let Some(TokenKind::Ident(name)) = self.kind(self.at) else {
            return;
        };
        let range = self.range(self.at);
        self.at += 1;
        let known = self.known();
        let data = owner
            .and_then(|owner| known.case(owner, name))
            .map(|(_, case)| case.data.clone());
        match (owner, &data) {
            (Some(owner), Some(_)) => {
                let symbol = Symbol::Case {
                    owner: owner.to_string(),
                    name: name.to_string(),
                };
                self.index.name(&range, symbol, Role::Case);
            }
            _ => self.index.marks.push((range, Role::Case)),
        }
        // A `(` with a space in front of it starts the value of the arm.
        let touches = self.tokens[self.at - 1].range.end
            == self
                .tokens
                .get(self.at)
                .map_or(0, |token| token.range.start);
        if self.kind(self.at) != Some(&TokenKind::LeftParen) || !touches {
            return;
        }
        self.at += 1;
        let mut place = 0;
        while let Some(TokenKind::Ident(bind)) = self.kind(self.at) {
            let named = self.at;
            let written = data
                .as_ref()
                .and_then(|data| data.get(place))
                .cloned()
                .flatten();
            let mut ty = written.and_then(|written| self.known().filled(&written, told));
            self.at += 1;
            if self.kind(self.at) == Some(&TokenKind::Colon) {
                match self.index.written_type(self.tokens, self.at + 1, self.end) {
                    Some(found) => {
                        ty = ty.or(Some(found.ty));
                        self.at = found.next;
                    }
                    None => self.at += 1,
                }
            }
            if bind != ANY_CASE {
                self.bind(named, bind, ty);
            }
            place += 1;
        }
        if self.kind(self.at) == Some(&TokenKind::RightParen) {
            self.at += 1;
        }
    }

    /// A name an arm gives to a value of its case, at the token `at`.
    fn bind(&mut self, at: usize, name: &str, ty: Option<Ty>) {
        let range = self.range(at);
        // The value of a constant has no function to keep a local in.
        let Some(function) = self.function else {
            self.index.marks.push((range, Role::Variable));
            return;
        };
        let symbol = Symbol::Local {
            function,
            name: name.to_string(),
        };
        self.index.name(&range, symbol, Role::Variable);
        self.index.functions[function].locals.push(Local {
            name: name.to_string(),
            range,
            ty,
            kind: LocalKind::Variable,
        });
    }

    /// The statements of a `{ }` of an arm, from its `{` on. Gives the type
    /// of the value it ends with.
    fn block(&mut self) -> Option<Ty> {
        let depth = self.tails.len();
        self.at += 1;
        self.tails.push(None);
        while self.at < self.end {
            if self.kind(self.at) == Some(&TokenKind::RightBrace) && self.tails.len() == depth + 1 {
                self.at += 1;
                return self.tails.pop().flatten();
            }
            self.step();
        }
        // A block with no `}` yet ends with the body.
        self.tails.truncate(depth);
        None
    }
}

/// A symbol with the library in front of it, when one is written.
pub(super) fn in_library(library: Option<&str>, symbol: Symbol) -> Symbol {
    match library {
        Some(library) => Symbol::Of {
            library: library.to_string(),
            symbol: Box::new(symbol),
        },
        None => symbol,
    }
}

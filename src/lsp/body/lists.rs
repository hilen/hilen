//! Arrays and dictionaries in a body: a value like `[3 1 4]` or
//! `[V4: 32]`, its long form like `Array.new(3, 1, 4)`, an element by
//! `[ ]`, and the built in methods.

use std::mem::replace;

use super::Body;
use crate::{
    ast::{ARRAY, DICTIONARY, EMPTY, NEW},
    lexer::TokenKind,
    lsp::index::{Role, Ty},
};

impl Body<'_> {
    /// The `[` at this token stands right at the value before it, so it
    /// is an index, like the one of `xs[0]`.
    pub(super) fn indexes(&self) -> bool {
        self.at > 0
            && self.kind(self.at) == Some(&TokenKind::LeftBracket)
            && self.tokens[self.at - 1].range.end == self.tokens[self.at].range.start
    }

    /// An array or a dictionary value, from its `[` on. Its type comes
    /// from its first element, or its first key and value.
    pub(super) fn list_value(&mut self) -> Option<Ty> {
        self.at += 1;
        let condition = replace(&mut self.condition, false);
        let spaced = replace(&mut self.spaced, true);
        let mut types = Vec::new();
        let mut dict = false;
        loop {
            match self.kind(self.at) {
                Some(TokenKind::RightBracket) => {
                    self.at += 1;
                    break;
                }
                None | Some(TokenKind::Semicolon | TokenKind::RightBrace) => break,
                Some(TokenKind::Colon) => {
                    dict = true;
                    self.at += 1;
                }
                Some(_) => {
                    let before = self.at;
                    types.push(self.expr());
                    if self.at == before {
                        self.at += 1;
                    }
                }
            }
        }
        self.condition = condition;
        self.spaced = spaced;
        let mut types = types.into_iter();
        let first = types.next().flatten()?;
        if dict {
            let value = types.next().flatten()?;
            return Some(Ty::Dict(Box::new(first), Box::new(value)));
        }
        Some(Ty::Array(Box::new(first)))
    }

    /// `Array.new(`, `Array.empty(`, `Dictionary.new(` or
    /// `Dictionary.empty(` starts at this token.
    pub(super) fn long_list(&self) -> bool {
        let named = matches!(self.kind(self.at), Some(TokenKind::Ident(name)) if name == ARRAY || name == DICTIONARY);
        let made = matches!(self.kind(self.at + 2), Some(TokenKind::Ident(word)) if word == NEW || word == EMPTY);
        named
            && self.kind(self.at + 1) == Some(&TokenKind::Dot)
            && made
            && self.kind(self.at + 3) == Some(&TokenKind::LeftParen)
    }

    /// The list `long_list` found, from its first name on. Its type comes
    /// from its first value, or its first key and value.
    pub(super) fn long_list_value(&mut self) -> Option<Ty> {
        let dict = matches!(self.kind(self.at), Some(TokenKind::Ident(name)) if name == DICTIONARY);
        self.index.marks.push((self.range(self.at), Role::Type));
        self.index
            .marks
            .push((self.range(self.at + 2), Role::Function));
        self.at += 4;
        let condition = replace(&mut self.condition, false);
        let spaced = replace(&mut self.spaced, false);
        let mut types = Vec::new();
        loop {
            match self.kind(self.at) {
                Some(TokenKind::RightParen) => {
                    self.at += 1;
                    break;
                }
                None | Some(TokenKind::Semicolon | TokenKind::RightBrace) => break,
                Some(TokenKind::Colon | TokenKind::Comma) => self.at += 1,
                Some(_) => {
                    let before = self.at;
                    types.push(self.expr());
                    if self.at == before {
                        self.at += 1;
                    }
                }
            }
        }
        self.condition = condition;
        self.spaced = spaced;
        let mut types = types.into_iter();
        let first = types.next().flatten()?;
        if dict {
            let value = types.next().flatten()?;
            return Some(Ty::Dict(Box::new(first), Box::new(value)));
        }
        Some(Ty::Array(Box::new(first)))
    }

    /// An element of a value by `[ ]`, from the `[` on. `ty` is the type
    /// of the value.
    pub(super) fn element(&mut self, ty: Option<&Ty>) -> Option<Ty> {
        self.at += 1;
        let condition = replace(&mut self.condition, false);
        let spaced = replace(&mut self.spaced, false);
        self.expr();
        self.condition = condition;
        self.spaced = spaced;
        if self.kind(self.at) == Some(&TokenKind::RightBracket) {
            self.at += 1;
        }
        match ty? {
            Ty::Array(element) => Some((**element).clone()),
            Ty::Dict(_, value) => Some((**value).clone()),
            _ => None,
        }
    }
}

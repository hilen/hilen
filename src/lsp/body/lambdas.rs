//! A function made in place with its head written, the way explicit code
//! writes one: `fn[step](a: F64, b: F64) -> F64 { return a + b + step }`.

use super::Body;
use crate::{
    lexer::TokenKind,
    lsp::index::{Local, LocalKind, Role, Symbol},
};

impl Body<'_> {
    /// The function from its word `fn` on: the names it copies, its values,
    /// what it gives, and its body.
    pub(super) fn lambda(&mut self) {
        self.mark(Role::Keyword);
        if self.kind(self.at) == Some(&TokenKind::LeftBracket) {
            self.at += 1;
            while self.at < self.end {
                match self.kind(self.at) {
                    Some(TokenKind::RightBracket) => {
                        self.at += 1;
                        break;
                    }
                    Some(TokenKind::Comma) => self.at += 1,
                    _ => {
                        let before = self.at;
                        self.expr();
                        if self.at == before {
                            break;
                        }
                    }
                }
            }
        }
        if self.kind(self.at) == Some(&TokenKind::LeftParen) {
            self.at += 1;
            while self.at < self.end {
                match (self.kind(self.at), self.kind(self.at + 1)) {
                    (Some(TokenKind::Mut), _) => self.mark(Role::Keyword),
                    (Some(TokenKind::Ident(name)), Some(TokenKind::Colon)) => {
                        let name = name.clone();
                        self.param(&name);
                    }
                    (Some(TokenKind::Comma), _) => self.at += 1,
                    (Some(TokenKind::RightParen), _) => {
                        self.at += 1;
                        break;
                    }
                    _ => break,
                }
            }
        }
        if self.kind(self.at) == Some(&TokenKind::Arrow) {
            self.at += 1;
            if let Some(written) = self.index.written_type(self.tokens, self.at, self.end) {
                self.at = written.next;
            }
        }
        if self.kind(self.at) != Some(&TokenKind::LeftBrace) {
            return;
        }
        // The body reads like a block of the code around it.
        let depth = self.tails.len();
        self.step();
        while self.at < self.end && self.tails.len() > depth {
            self.step();
        }
    }

    /// A value of the function, from its name on, with its type.
    fn param(&mut self, name: &str) {
        let range = self.range(self.at);
        self.at += 2;
        let ty = self
            .index
            .written_type(self.tokens, self.at, self.end)
            .map(|written| {
                self.at = written.next;
                written.ty
            });
        let Some(function) = self.function else {
            self.index.marks.push((range, Role::Parameter));
            return;
        };
        let symbol = Symbol::Local {
            function,
            name: name.to_string(),
        };
        self.index.name(&range, symbol, Role::Parameter);
        self.index.functions[function].locals.push(Local {
            name: name.to_string(),
            range,
            ty,
            kind: LocalKind::Parameter,
        });
    }
}

//! The words of a body that pick what runs or give a `Bool`: the 2 loops,
//! `break` and `continue`, the comparisons, `and`, `or` and `not`.

use super::Body;
use crate::{
    lexer::TokenKind,
    lsp::index::{Local, LocalKind, Role, Symbol, Ty},
};

impl Body<'_> {
    /// A word that starts a loop or leaves one, at this token.
    pub(super) fn flow(&mut self) {
        match self.kind(self.at) {
            Some(TokenKind::While) => {
                self.mark(Role::Control);
                self.loop_head();
            }
            Some(TokenKind::For) => {
                self.mark(Role::Control);
                let counter = match self.kind(self.at) {
                    Some(TokenKind::Ident(name)) => {
                        self.at += 1;
                        Some((name, self.at - 1))
                    }
                    _ => None,
                };
                // `for x in xs`: the name is an element of the array.
                if self.kind(self.at) == Some(&TokenKind::In) {
                    self.mark(Role::Control);
                    self.loop_head();
                    let element = match self.expr() {
                        Some(Ty::Array(element)) => Some(*element),
                        _ => None,
                    };
                    if let Some((name, at)) = counter {
                        self.counter(name, at, element);
                    }
                    return;
                }
                if let Some((name, at)) = counter {
                    self.counter(name, at, Some(Ty::Real));
                }
                if self.kind(self.at) == Some(&TokenKind::Equals) {
                    self.at += 1;
                }
                self.loop_head();
            }
            Some(TokenKind::Break | TokenKind::Continue) => {
                self.mark(Role::Control);
                self.set_tail(None);
            }
            _ => self.at += 1,
        }
    }

    /// What stands between the word of a loop and its `{` is no value of
    /// the block, like the condition of an `if`, and the `{` opens the
    /// block of a loop.
    fn loop_head(&mut self) {
        self.kept.push(None);
        self.condition = true;
        self.looping = true;
    }

    /// The name a `for` gives, at the token `at`: its counter, a number, or
    /// an element of its array.
    fn counter(&mut self, name: &str, at: usize, ty: Option<Ty>) {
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

    /// A value with `or` and `and` between its pieces. Each of the words
    /// gives a `Bool`. The outer None says that no value starts here.
    pub(super) fn logic(&mut self) -> Option<Option<Ty>> {
        let mut left = self.negation()?;
        while matches!(self.kind(self.at), Some(TokenKind::And | TokenKind::Or)) {
            self.mark(Role::Keyword);
            self.negation();
            left = Some(Ty::Bool);
        }
        Some(left)
    }

    /// `not` in front of a value, or a sum with the comparisons behind
    /// it, like `0 <= x < 1`.
    fn negation(&mut self) -> Option<Option<Ty>> {
        if self.kind(self.at) == Some(&TokenKind::Not) {
            self.mark(Role::Keyword);
            self.negation();
            return Some(Some(Ty::Bool));
        }
        let mut left = self.sum()?;
        while matches!(
            self.kind(self.at),
            Some(
                TokenKind::EqualEqual
                    | TokenKind::NotEqual
                    | TokenKind::Less
                    | TokenKind::LessEqual
                    | TokenKind::Greater
                    | TokenKind::GreaterEqual
            )
        ) {
            self.at += 1;
            self.sum();
            left = Some(Ty::Bool);
        }
        Some(left)
    }
}

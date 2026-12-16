//! The words of a body that pick what runs or give a `Bool`: the 2 loops,
//! `break` and `continue`, the comparisons, `and`, `or` and `not`.

use super::Body;
use crate::{
    lexer::TokenKind,
    lsp::index::{Local, LocalKind, Role, Symbol, Ty},
    number::Whole,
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
                // Explicit code writes the type of the name, like `for i: I64`.
                let mut written = None;
                if self.kind(self.at) == Some(&TokenKind::Colon)
                    && let Some(found) = self.index.written_type(self.tokens, self.at + 1, self.end)
                {
                    self.at = found.next;
                    written = Some(found.ty);
                }
                // `for x in xs`: the name is an element of the array.
                if self.kind(self.at) == Some(&TokenKind::In) {
                    self.mark(Role::Control);
                    self.loop_head();
                    // A heap stays in its array, the name is a `Weak` to it.
                    let element = match self.expr() {
                        Some(Ty::Array(element)) => Some(element.held_where_it_is()),
                        _ => None,
                    };
                    if let Some((name, at)) = counter {
                        self.counter(name, at, written.or(element));
                    }
                    return;
                }
                if self.kind(self.at) == Some(&TokenKind::Equals) {
                    self.at += 1;
                }
                if let Some((name, at)) = counter {
                    // The counter has the type of the ends of its range.
                    // A written number tells it, any other end is taken
                    // for an `I64`.
                    let end = self.tokens.get(self.at).filter(|_| self.at < self.end);
                    let place = end.map(|token| (token.pos.line, token.pos.column));
                    let settled = place.and_then(|place| self.index.numbers.get(&place).cloned());
                    let ty = match end.map(|token| &token.kind) {
                        _ if written.is_some() => written.unwrap_or(Ty::Whole(Whole::I64)),
                        Some(TokenKind::Number(_)) => settled.unwrap_or(Ty::Open(true)),
                        Some(TokenKind::Whole(_)) => settled.unwrap_or(Ty::Open(false)),
                        _ => Ty::Whole(Whole::I64),
                    };
                    self.counter(name, at, Some(ty));
                }
                self.loop_head();
            }
            Some(TokenKind::Break | TokenKind::Continue) => {
                self.mark(Role::Control);
                self.set_tail(None);
            }
            Some(TokenKind::Return) => {
                // The value of a `return` stands on the line of the word.
                let line = self.tokens[self.at].pos.line;
                self.mark(Role::Control);
                if self.at < self.end && self.tokens[self.at].pos.line == line {
                    self.expr();
                }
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

    /// A value with `or`, `and` and `xor` between its pieces. Between 2
    /// whole numbers a word works bit by bit and gives a number of their
    /// type, else it gives a `Bool`. The outer None says that no value
    /// starts here.
    pub(super) fn logic(&mut self) -> Option<Option<Ty>> {
        let mut left = self.negation()?;
        while matches!(
            self.kind(self.at),
            Some(TokenKind::And | TokenKind::Or | TokenKind::Xor)
        ) {
            self.mark(Role::Keyword);
            let right = self.negation().flatten();
            left = Some(match (left, right) {
                (Some(Ty::Open(false)), Some(other @ (Ty::Whole(_) | Ty::Open(false))))
                | (Some(other @ Ty::Whole(_)), Some(Ty::Whole(_) | Ty::Open(false))) => other,
                _ => Ty::Bool,
            });
        }
        Some(left)
    }

    /// `not` in front of a value, or a sum with the comparisons behind
    /// it, like `0 <= x < 1`.
    fn negation(&mut self) -> Option<Option<Ty>> {
        if self.kind(self.at) == Some(&TokenKind::Not) {
            self.mark(Role::Keyword);
            // A whole number with its bits turned around stays one.
            let ty = match self.negation().flatten() {
                Some(whole @ (Ty::Whole(_) | Ty::Open(false))) => whole,
                _ => Ty::Bool,
            };
            return Some(Some(ty));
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

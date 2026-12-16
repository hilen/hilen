//! The code that picks what runs: an `if`, the 2 loops, and the words
//! that leave a loop or go on with its next step.

use std::mem::replace;

use super::Parser;
use crate::{
    ast::{Block, Expr, ExprKind, Statement},
    error::{Error, Pos},
    lexer::TokenKind,
};

impl Parser<'_> {
    /// An `if` behind its first word, which stands at `pos`.
    pub(super) fn branch(&mut self, pos: Pos) -> Result<Expr, Error> {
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

    /// A value in front of the `{` of a block, like the condition of an
    /// `if`. There a `{` behind a name starts the block, not a struct value.
    pub(super) fn condition(&mut self) -> Result<Expr, Error> {
        let outer = replace(&mut self.bare, true);
        let value = self.expr();
        self.bare = outer;
        value
    }

    /// A statement that a word starts: a loop, `break` or `continue`. None
    /// when no such word stands here.
    pub(super) fn flow(&mut self) -> Result<Option<Statement>, Error> {
        let statement = match self.peek() {
            TokenKind::While => {
                self.advance();
                let condition = self.condition()?;
                let body = self.block()?;
                Statement::While { condition, body }
            }
            TokenKind::For => {
                self.advance();
                let (name, pos) = self.name("the name of the counter")?;
                let ty = if self.eat(&TokenKind::Colon) {
                    Some(self.plain_type("a type")?)
                } else {
                    None
                };
                let in_loop = self.eat(&TokenKind::In);
                if !in_loop {
                    self.expect(&TokenKind::Equals, "`=` or `in`")?;
                }
                let from = self.condition()?;
                if in_loop && !matches!(self.peek(), TokenKind::DotDot | TokenKind::DotDotEqual) {
                    let body = self.block()?;
                    self.no_semicolon()?;
                    return Ok(Some(Statement::Each {
                        name,
                        pos,
                        ty,
                        list: from,
                        body,
                    }));
                }
                let inclusive = self.eat(&TokenKind::DotDotEqual);
                if !inclusive {
                    self.expect(&TokenKind::DotDot, "`..` or `..=`")?;
                }
                let to = self.condition()?;
                let body = self.block()?;
                Statement::For {
                    name,
                    pos,
                    ty,
                    from,
                    to,
                    inclusive,
                    body,
                }
            }
            TokenKind::Return => {
                let pos = self.advance().pos;
                // The value stands on the line of the word.
                let alone = self.line_ends()
                    || matches!(self.peek(), TokenKind::RightBrace | TokenKind::End);
                let value = if alone { None } else { Some(self.expr()?) };
                Statement::Return { value, pos }
            }
            TokenKind::Break => Statement::Break(self.advance().pos),
            TokenKind::Continue => Statement::Continue(self.advance().pos),
            _ => return Ok(None),
        };
        self.no_semicolon()?;
        Ok(Some(statement))
    }
}

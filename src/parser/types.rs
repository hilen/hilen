//! The types of a source: a name, and behind the name of a template struct
//! the type of its `T` in `< >`.

use super::{Parser, unexpected};
use crate::{
    ast::TypeName,
    error::Error,
    lexer::{Token, TokenKind},
};

impl Parser {
    /// A type: a name, and behind the name of a template struct the type
    /// of its `T` in `< >`, like `Pair<R>`.
    pub(super) fn type_name(&mut self, wanted: &str) -> Result<TypeName, Error> {
        let library = if self.library_at(0) {
            let (library, _) = self.name(wanted)?;
            self.expect(&TokenKind::Dot, "`.`")?;
            Some(library)
        } else {
            None
        };
        let (name, pos) = self.name(wanted)?;
        let mut of = None;
        if self.peek() == &TokenKind::Less {
            self.notes.type_brackets.push(self.at);
            self.advance();
            of = Some(Box::new(self.type_name("a type")?));
            self.close_type()?;
        }
        Ok(TypeName {
            library,
            name,
            pos,
            of,
        })
    }

    /// The `>` that ends the type in `< >`. A `>=` here is that `>` with a
    /// `=` typed right behind it, like in `p: Pair<R>= q`, and the `=`
    /// stays as the next token.
    fn close_type(&mut self) -> Result<(), Error> {
        match self.peek() {
            TokenKind::Greater => {
                self.notes.type_brackets.push(self.at);
                self.advance();
                Ok(())
            }
            TokenKind::GreaterEqual => {
                self.notes.type_brackets.push(self.at);
                let token = &mut self.tokens[self.at];
                token.kind = TokenKind::Equals;
                token.pos.column += 1;
                token.range.start += 1;
                Ok(())
            }
            _ => {
                let Token { kind, pos, .. } = self.advance();
                Err(unexpected("`>`", &kind, pos))
            }
        }
    }

    /// The token behind the type that starts `ahead` tokens after the next
    /// one: behind its name, or behind the `>` of its `< >`. A `>=` that
    /// ends the type has the `=` in it. None when no type starts there.
    pub(super) fn behind_type(&self, ahead: usize) -> Option<TokenKind> {
        if !self.type_at(ahead) {
            return None;
        }
        // A library in front of the name is 2 more tokens, it and its dot.
        let name = if self.library_at(ahead) {
            ahead + 2
        } else {
            ahead
        };
        self.behind_brackets(name + 1)
    }

    /// The token behind the `< >` of a type that can start `ahead` tokens
    /// after the next one. With no `<` there it is that token itself. None
    /// for a `<` that no `>` ends.
    pub(super) fn behind_brackets(&self, ahead: usize) -> Option<TokenKind> {
        let mut at = ahead;
        let mut open = 0_usize;
        loop {
            match self.peek_at(at) {
                TokenKind::Less => open += 1,
                TokenKind::Greater if open > 0 => open -= 1,
                TokenKind::GreaterEqual if open == 1 => return Some(TokenKind::Equals),
                TokenKind::Ident(_) if open > 0 => {}
                other if open == 0 => return Some(other.clone()),
                _ => return None,
            }
            at += 1;
        }
    }
}

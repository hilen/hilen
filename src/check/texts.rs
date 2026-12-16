//! Texts: a text with values in braces and the calls of the methods of
//! `std/text.hl`.

use super::{body::Scope, template::Callee};
use crate::{
    ast::{self, TEXT},
    error::{Error, Pos},
    number::Whole,
    typed::{Expr, ExprKind, Piece, Type},
};

pub(super) const BYTE: Type = Type::Whole(Whole {
    bits: 8,
    signed: false,
});

impl<'a> Scope<'a> {
    /// A text with values in braces, like `"total {sum}"`.
    pub(super) fn format(&mut self, pieces: &'a [ast::Piece]) -> Result<Expr, Error> {
        let mut typed = Vec::with_capacity(pieces.len());
        for piece in pieces {
            match piece {
                ast::Piece::Letters(letters) if letters.is_empty() => {}
                ast::Piece::Letters(letters) => typed.push(Piece::Letters(letters.clone())),
                ast::Piece::Value(value) => {
                    self.read_branch(value);
                    let found = self.value(value)?;
                    typed.push(Piece::Value(self.printable(found, value.pos)?));
                }
            }
        }
        Ok(Expr {
            kind: ExprKind::Format(typed),
            ty: Type::Text,
        })
    }

    /// A method of `std/text.hl` called with no `()`, like `line.trim`.
    pub(super) fn text_member(&mut self, base: Expr, name: &str, pos: Pos) -> Result<Expr, Error> {
        let callee = self.text_callee(name, pos)?;
        if self.tables.takes(callee) != 0 {
            return Err(Error::at(
                pos,
                format!("`{name}` takes a value, so it is called with `()`"),
            ));
        }
        self.read(callee, Some(base), pos)
    }

    /// A method of `std/text.hl` called with `()`, like `line.split(",")`.
    pub(super) fn text_method(
        &mut self,
        base: Expr,
        name: &str,
        args: &'a [ast::Expr],
        pos: Pos,
    ) -> Result<Expr, Error> {
        let callee = self.text_callee(name, pos)?;
        if self.tables.takes(callee) == 0 && !args.is_empty() {
            return Err(Error::at(pos, format!("`{name}` takes no value")));
        }
        self.invoke(callee, Some(base), args, pos)
    }

    fn text_callee(&self, name: &str, pos: Pos) -> Result<Callee, Error> {
        self.tables
            .text_method(name)
            .ok_or_else(|| Error::at(pos, format!("a `{TEXT}` has no method `{name}`")))
    }
}

//! A block of methods behind the name of a struct, with its `static`
//! functions.

use super::Parser;
use crate::{
    ast::{Impl, TypeName},
    error::Error,
    lexer::TokenKind,
};

impl Parser<'_> {
    /// The methods of a struct, like `Point { length { .. } }`. No word
    /// marks the block: it holds functions where a struct holds fields.
    pub(super) fn methods(&mut self) -> Result<Impl, Error> {
        let library = if self.library_at(0) {
            let (library, _) = self.name("a library name")?;
            self.expect(&TokenKind::Dot, "`.`")?;
            Some(library)
        } else {
            None
        };
        let (name, pos) = self.name("a struct name")?;
        if self.peek() == &TokenKind::Less {
            return Err(Error::at(
                self.advance().pos,
                format!(
                    "a block of methods has no `< >`, its methods take the type names of `{name}` from where `{name}` is defined"
                ),
            ));
        }
        let target = TypeName {
            library,
            name,
            pos,
            args: Vec::new(),
            list: None,
        };
        self.expect(&TokenKind::LeftBrace, "`{`")?;
        let mut methods = Vec::new();
        let mut statics = Vec::new();
        while !self.eat(&TokenKind::RightBrace) {
            if self.heads_case(0) {
                let pos = self.advance().pos;
                return Err(Error::at(
                    pos,
                    format!(
                        "a case of `{0}` stands in the block of its cases, `{0} {{ .. }}` with no methods",
                        target.name
                    ),
                ));
            }
            if matches!(self.peek(), TokenKind::Ident(_)) && self.peek_at(1) == &TokenKind::Colon {
                let pos = self.advance().pos;
                return Err(Error::at(
                    pos,
                    format!(
                        "a field of `{0}` stands in a block of its own, `{0} {{ .. }}` with no methods",
                        target.name
                    ),
                ));
            }
            // A function called on the name of the type.
            if self.eat(&TokenKind::Static) {
                let mut function = self.function("a function", false)?;
                function.on_type = Some(target.name.clone());
                statics.push(function);
                continue;
            }
            methods.push(self.function("a method or `}`", true)?);
        }
        Ok(Impl {
            target,
            methods,
            statics,
        })
    }
}

//! A block of methods behind the name of a struct, with its `static`
//! functions.

use super::Parser;
use crate::{
    ast::{ARRAY, DICTIONARY, Impl, TypeName},
    error::Error,
    lexer::TokenKind,
};

impl Parser<'_> {
    /// The methods of a struct, like `Point { length { .. } }`. In implicit
    /// code no word marks the block: it holds functions where a struct
    /// holds fields. Explicit code writes `impl` in front of it, and the
    /// type names of a template behind its name, like `impl Pair<T>`.
    pub(super) fn methods(&mut self) -> Result<Impl, Error> {
        let library = if self.library_at(0) {
            let (library, _) = self.name("a library name")?;
            self.expect(&TokenKind::Dot, "`.`")?;
            Some(library)
        } else {
            None
        };
        let (name, pos) = self.name("a struct name")?;
        let args = if library.is_none() && (name == ARRAY || name == DICTIONARY) {
            self.element_types()?
        } else {
            self.declared(false)?
                .into_iter()
                .map(|named| TypeName {
                    library: None,
                    name: named.name,
                    pos: named.pos,
                    args: Vec::new(),
                    list: None,
                })
                .collect()
        };
        let target = TypeName {
            library,
            name,
            pos,
            args,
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
            if !methods.is_empty() || !statics.is_empty() {
                self.notes.function_heads.push(self.at);
            }
            // A function called on the name of the type.
            if self.eat(&TokenKind::Static) {
                self.eat(&TokenKind::Fn);
                let mut function = self.function("a function", false)?;
                function.on_type = Some(target.name.clone());
                statics.push(function);
                continue;
            }
            self.eat(&TokenKind::Fn);
            methods.push(self.function("a method or `}`", true)?);
        }
        Ok(Impl {
            target,
            methods,
            statics,
        })
    }

    /// The types in `< >` behind `Array` or `Dictionary`, for a block of the
    /// methods of 1 such type, like `Array<Text> { .. }`.
    fn element_types(&mut self) -> Result<Vec<TypeName>, Error> {
        let mut types = Vec::new();
        if self.peek() != &TokenKind::Less {
            return Ok(types);
        }
        self.notes.type_brackets.push(self.at);
        self.advance();
        loop {
            types.push(self.type_name("a type")?);
            if !self.eat(&TokenKind::Comma) {
                break;
            }
        }
        self.close_type()?;
        Ok(types)
    }
}

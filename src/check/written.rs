//! The method `text` of a struct, which `print` and a text with values in
//! braces write the struct with. One that takes a value, gives no `Text`
//! or changes its struct is a plain method, and the struct is written by
//! its fields.

use super::{
    Tables,
    template::{Callee, Owner, Want},
};
use crate::{
    ast::{CLONE, DROP, TEXT_METHOD},
    error::Error,
    typed::Type,
};

impl Tables<'_> {
    /// Makes the copies of `text`, `drop` and `copy` for each copy of a
    /// template struct whose template has them. No call asks for them, the
    /// compiler calls them. True when a copy was made.
    pub(super) fn grant_texts(&mut self) -> Result<bool, Error> {
        let mut grew = false;
        for index in 0..self.structs.len() {
            let Some((template, of)) = self.copied[index] else {
                continue;
            };
            if !self.settled(of) {
                continue;
            }
            for name in [TEXT_METHOD, DROP, CLONE] {
                let key = (Owner::Template(template), name);
                let Some(&method) = self.method_templates.get(&key) else {
                    continue;
                };
                // A `text` that takes a value is a plain method. A `drop`
                // or a `copy` that takes one is refused in `note_drops`.
                if name == TEXT_METHOD && !self.templates[method].params.is_empty() {
                    continue;
                }
                let asked = self.templates[method].source.pos;
                grew |= self.grant(Want::Function {
                    template: method,
                    of,
                    knowns: 0,
                    asked,
                })?;
            }
        }
        Ok(grew)
    }

    /// Notes at each struct its method `text`, when it writes the struct.
    pub(super) fn note_texts(&mut self) {
        for index in 0..self.structs.len() {
            let function = match self.method(index, TEXT_METHOD) {
                Some(Callee::Function(function)) => Some(function),
                Some(Callee::Template(template)) => {
                    self.copied[index].and_then(|(_, of)| self.copy_made(template, of))
                }
                None => None,
            };
            let writes = |at: &usize| {
                let signature = &self.signatures[*at];
                signature.params.is_empty()
                    && signature.result == Type::Text
                    && signature.changes.is_none()
            };
            let text = function.filter(writes);
            self.structs[index].text = text;
        }
    }

    /// Notes the method `drop` and the method `copy` of each struct. Each
    /// takes no value and gives none.
    pub(super) fn note_drops(&mut self) -> Result<(), Error> {
        for index in 0..self.structs.len() {
            for name in [DROP, CLONE] {
                let function = match self.method(index, name) {
                    Some(Callee::Function(function)) => function,
                    Some(Callee::Template(template)) => {
                        let made =
                            self.copied[index].and_then(|(_, of)| self.copy_made(template, of));
                        // A copy whose type is not known is never built.
                        let Some(function) = made else {
                            continue;
                        };
                        function
                    }
                    None => continue,
                };
                let signature = &self.signatures[function];
                if !signature.params.is_empty() || signature.result != Type::Unit {
                    return Err(Error::at(
                        self.sources[function].pos,
                        format!("`{name}` takes no value and gives none, the compiler calls it"),
                    ));
                }
                let item = &mut self.structs[index];
                if name == DROP {
                    item.drop = Some(function);
                } else {
                    item.copy = Some(function);
                }
            }
        }
        Ok(())
    }
}

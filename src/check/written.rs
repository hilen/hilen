//! The method `text` of a struct, which `print` and a text with values in
//! braces write the struct with. One that takes a value, gives no `Text`
//! or changes its struct is a plain method, and the struct is written by
//! its fields.

use super::{
    Tables,
    template::{Callee, Owner, Want},
};
use crate::{error::Error, typed::Type};

/// The name of the method that writes a struct.
const TEXT: &str = "text";

impl Tables<'_> {
    /// Makes the copy of `text` for each copy of a template struct whose
    /// template has the method. No call asks for it, `print` calls it.
    /// True when a copy was made.
    pub(super) fn grant_texts(&mut self) -> Result<bool, Error> {
        let mut grew = false;
        for index in 0..self.structs.len() {
            let Some((template, of)) = self.copied[index] else {
                continue;
            };
            let key = (Owner::Template(template), TEXT);
            let Some(&method) = self.method_templates.get(&key) else {
                continue;
            };
            if !self.settled(of) || !self.templates[method].params.is_empty() {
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
        Ok(grew)
    }

    /// Notes at each struct its method `text`, when it writes the struct.
    pub(super) fn note_texts(&mut self) {
        for index in 0..self.structs.len() {
            let function = match self.method(index, TEXT) {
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
}

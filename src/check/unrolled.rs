//! A `for` over an array the checker knows, like `info.fields`: the
//! checker writes the body once for each element.

use super::{body::Scope, builder::Made};
use crate::{
    ast::{self, Block, ExprKind as Source},
    error::{Error, Pos},
    meta::Known,
    typed::{Statement as Step, Type},
};

impl<'a> Scope<'a> {
    /// A `for` over an array the checker knows: the body once for each
    /// element, with the name bound to that element.
    /// `typed` says the loop writes the type of its name.
    pub(super) fn unrolled(
        &mut self,
        name: &'a str,
        (pos, typed): (Pos, bool),
        items: Vec<Known>,
        list: Type,
        body: &'a Block,
    ) -> Result<Step, Error> {
        self.can_declare(name, pos)?;
        if self.find(name).is_some() {
            return Err(Error::at(
                pos,
                format!("`{name}` is already defined in this function"),
            ));
        }
        let Type::Array(at) = list else {
            return Ok(Step::Unrolled(Vec::new()));
        };
        let element = self.tables.element(at);
        let mut bodies = Vec::with_capacity(items.len());
        for item in items {
            let outer = self.visible.len();
            if !typed {
                self.note_name(pos, element);
            }
            self.declare_known(name, item.clone(), element);
            let body = self
                .looped(body)
                .map_err(|error| self.on_field(error, &item))?;
            self.visible.truncate(outer);
            bodies.push(body);
        }
        Ok(Step::Unrolled(bodies))
    }

    /// A mistake in the body of a loop over fields names the field the
    /// loop was on, unless a loop inside it named one already.
    fn on_field(&self, error: Error, item: &Known) -> Error {
        let Known::Field { owner, case, index } = *item else {
            return error;
        };
        let message = error.message();
        if message.contains(", for the field `") {
            return error;
        }
        let field = &self.tables.slots(Made { owner, case })[index].0;
        let message = format!("{message}, for the field `{field}`");
        match error.pos() {
            Some(pos) => Error::at(pos, message),
            None => Error::new(message),
        }
    }

    /// Refuses a new value for a name the checker knows.
    pub(super) fn changes_known(&self, target: &ast::Expr) -> Result<(), Error> {
        if let Source::Variable(name) = &target.kind
            && let Some(local) = self.find(name)
            && self.locals[local].known.is_some()
        {
            return Err(Error::at(
                target.pos,
                format!(
                    "`{name}` holds a value known while the program is built, so it cannot change"
                ),
            ));
        }
        Ok(())
    }
}

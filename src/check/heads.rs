//! The heads of functions: what each takes and gives, with the type names
//! it can use.

use super::{
    EPRINT, PRINT, REFUSE, Signature, Tables,
    functions::free_name,
    not_small,
    random::of_chance,
    template::{CopyOf, Generics, Grows, Pattern, Template, Told},
    texts::file_op,
};
use crate::{
    ast::{self, ANY, Body, EXPECT, TypeName},
    builtins::{SystemOp, TimeOp},
    error::Error,
    names::is_small_case,
    typed::{TextOp, Type},
};

impl<'a> Tables<'a> {
    /// What the head of a function says, with a type name where the head
    /// has one. `owner` is the type of a method, and `outer` the type names
    /// of its struct.
    pub(super) fn template(
        &self,
        function: &'a ast::Function,
        owner: Option<Pattern>,
        outer: Generics<'a>,
    ) -> Result<Template<'a>, Error> {
        let name = function.name.as_str();
        let built_in = file_op(name).is_some()
            || of_chance(name)
            || TimeOp::named(name).is_some()
            || SystemOp::named(name).is_some()
            || name == TextOp::Letter.name();
        if [PRINT, EPRINT, EXPECT, REFUSE].contains(&name) || (owner.is_none() && built_in) {
            return Err(Error::at(
                function.pos,
                format!("`{}` is built in and cannot be defined", function.name),
            ));
        }
        let foreign = matches!(function.body, Body::Foreign(_));
        let mut generics = Generics {
            grows: Grows::Head,
            ..outer
        };
        self.declare(&function.types, &mut generics)?;
        let mut pattern = |ty: &TypeName| {
            if foreign {
                self.foreign_pattern(ty, &mut generics)
            } else {
                self.pattern(ty, &mut generics)
            }
        };
        let mut params = Vec::with_capacity(function.params.len());
        for (at, param) in function.params.iter().enumerate() {
            if !is_small_case(&param.name) {
                return Err(not_small("parameter", &param.name, param.pos));
            }
            // A head with only a type gives its parameter the name `a`
            // itself, and that one stands at its type.
            if param.pos != param.ty.pos {
                free_name(&param.name, param.pos)?;
            }
            let before = &function.params[..at];
            if before.iter().any(|known| known.name == param.name) {
                return Err(Error::at(
                    param.pos,
                    format!("parameter `{}` is used twice", param.name),
                ));
            }
            params.push(pattern(&param.ty)?);
        }
        let written = match &function.result {
            Some(ty) => Some(pattern(ty)?),
            None => None,
        };
        // A call writes the type of a `T` in `< >` when no head around
        // declares type names.
        if !generics.declared {
            generics.given = generics.find(ANY).into_iter().collect();
        }
        let found = Template {
            source: function,
            generics: generics.fixed(),
            owner,
            params,
            written,
        };
        Ok(found)
    }

    /// The head of a function with every type of it. `copy` says which
    /// copy of a template it is, None for a function that is no template.
    pub(super) fn signature(
        &mut self,
        found: &Template<'a>,
        copy: Option<CopyOf>,
    ) -> Result<Signature<'a>, Error> {
        let source = found.source;
        let told = copy.map_or_else(Told::default, |copy| {
            self.told(&found.generics.names, copy.of)
        });
        let pos = copy.map_or(source.pos, |copy| copy.asked);
        let owner = match &found.owner {
            Some(owner) => Some(self.make(owner, &told, pos)?),
            None => None,
        };
        let mut params = Vec::with_capacity(found.params.len());
        for pattern in &found.params {
            params.push(self.make(pattern, &told, pos)?);
        }
        let written = match &found.written {
            Some(written) => Some(self.make(written, &told, pos)?),
            None => None,
        };
        let (unread, changes) = match source.body {
            Body::Code(_) => (Type::Unknown, None),
            // A head with no body writes what it gives, so one with
            // nothing written gives no value.
            Body::Foreign(_) => (Type::Unit, None),
            Body::Hidden { changes } => (Type::Unit, changes.then_some(source.pos)),
        };
        Ok(Signature {
            name: &source.name,
            owner,
            changes,
            params,
            result: written.unwrap_or(unread),
            written,
            copy,
            test: false,
            known: None,
        })
    }
}

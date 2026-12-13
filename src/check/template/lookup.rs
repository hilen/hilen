//! How a call finds what it calls: a function by its name, a method by
//! its type and its name, and the templates of an operator.

use super::{
    super::{Operator, Tables, names::Seen},
    Callee, Owner, Told,
};
use crate::{ast::Overload, error::Unit, typed::Type};

impl<'a> Tables<'a> {
    /// What the bare name of a function that is no method means for the
    /// code of `viewer`.
    pub(in crate::check) fn function(&self, viewer: Unit, name: &str) -> Seen<Callee> {
        self.functions.seen(self.world, viewer, name)
    }

    /// The method with this name of the struct at `owner` of the list,
    /// its own or one it takes from a parent.
    pub(in crate::check) fn method(&self, owner: usize, name: &str) -> Option<Callee> {
        self.method_of(owner, name).map(|(found, _)| found)
    }

    /// The method with this name that the struct at `owner` defines.
    pub(in crate::check) fn own_method(&self, owner: usize, name: &str) -> Option<Callee> {
        if let Some(&function) = self.methods.get(&(Owner::Struct(owner), name)) {
            return Some(Callee::Function(function));
        }
        let key = match self.copied[owner] {
            Some((template, _)) => Owner::Template(template),
            None => Owner::Struct(owner),
        };
        self.method_templates
            .get(&(key, name))
            .map(|template| Callee::Template(*template))
    }

    /// The method with this name of `std/text.math`.
    pub(in crate::check) fn text_method(&self, name: &str) -> Option<Callee> {
        self.methods
            .get(&(Owner::Type(Type::Text), name))
            .map(|function| Callee::Function(*function))
    }

    /// How many values a call gives it.
    pub(in crate::check) fn takes(&self, callee: Callee) -> usize {
        match callee {
            Callee::Function(function) => self.signatures[function].params.len(),
            Callee::Template(template) => self.templates[template].params.len(),
        }
    }

    pub(in crate::check) fn name_of(&self, callee: Callee) -> &'a str {
        match callee {
            Callee::Function(function) => self.signatures[function].name,
            Callee::Template(template) => &self.templates[template].source.name,
        }
    }

    /// The type `left` has a method of the operator `op`, for any type
    /// behind it.
    pub(in crate::check) fn has_overload(&self, op: Overload, left: Type) -> bool {
        let own = self.operators.keys().any(|(owner, operator)| {
            *owner == left && matches!(operator, Operator::Overload(known, _) if *known == op)
        });
        own || self.operator_templates.iter().any(|at| {
            let found = &self.templates[*at];
            let mut told = Told::new(&found.generics.names);
            found.source.name == op.written()
                && found
                    .owner
                    .as_ref()
                    .is_some_and(|owner| self.fits(owner, left, &mut told))
        })
    }

    /// The templates that say what the operator `written` does with a value
    /// of the type `left` in front of it and one of `right` behind it, or
    /// with the index `right` of `[ ]` and `[ ]=`. `right` is None for the
    /// minus in front of a value.
    pub(in crate::check) fn operators_for(
        &self,
        written: &str,
        left: Type,
        right: Option<Type>,
    ) -> Vec<usize> {
        let fits = |at: &usize| {
            let found = &self.templates[*at];
            let mut told = Told::new(&found.generics.names);
            found.source.name == written
                && !found.params.is_empty() == right.is_some()
                && found
                    .owner
                    .as_ref()
                    .is_some_and(|owner| self.fits(owner, left, &mut told))
                && found
                    .params
                    .iter()
                    .zip(right)
                    .all(|(pattern, right)| self.fits(pattern, right, &mut told))
        };
        self.operator_templates
            .iter()
            .copied()
            .filter(fits)
            .collect()
    }
}

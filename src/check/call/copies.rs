//! The copy of a template a call means: the types of its type names, from
//! the `< >` of the call, from its values and from its place.

use super::super::{
    body::{Expected, Scope},
    known::constant,
    template::{Pattern, Told, Want},
};
use crate::{
    ast::TypeName,
    error::{Error, Pos},
    typed::{Expr, Type},
};

impl<'a> Scope<'a> {
    /// The copy of a template that a call means. `values` are the values
    /// of the call, and `places` where each of them stands. None while the
    /// copy is not made yet, which asks for it, and while a type of a type
    /// name is not known.
    pub(in crate::check) fn copy_of(
        &mut self,
        template: usize,
        receiver: Option<&Expr>,
        values: &[Expr],
        places: &[Pos],
        (expected, explicit): (Option<Expected>, Option<Vec<Option<Type>>>),
        pos: Pos,
    ) -> Result<Option<usize>, Error> {
        let tables = self.tables;
        let found = &tables.templates[template];
        let mut pairs: Vec<(&Pattern, Type)> = Vec::with_capacity(values.len() + 1);
        if let (Some(owner), Some(receiver)) = (&found.owner, receiver) {
            pairs.push((owner, receiver.ty));
        }
        pairs.extend(found.params.iter().zip(values.iter().map(|value| value.ty)));
        // Explicit code writes the types of the template at the call, when
        // they are its own and not the ones of the struct of a method.
        let written = explicit
            .as_ref()
            .is_some_and(|types| types.iter().all(Option::is_some));
        let mut told = self.told_for(template, explicit, pos)?;
        self.settle_for(&pairs, &told);
        // The method was found by the type of this value, so the value
        // fits. This only takes its types from it.
        if let (Some(owner), Some(receiver)) = (&found.owner, receiver)
            && !tables.fits(owner, self.now(receiver.ty), &mut told)
        {
            return Ok(None);
        }
        for ((pattern, value), place) in found.params.iter().zip(values).zip(places) {
            let ty = self.now(value.ty);
            if !tables.fits(pattern, ty, &mut told) {
                if let Some(wanted) = self.filled(pattern, &told, *place) {
                    self.wish(value, wanted);
                }
                let problem = self.misfit(pattern, &told, ty, "this call");
                return Err(Error::at(*place, problem));
            }
        }
        // A type name that only what the function gives has takes its type
        // from the place of the call.
        if !told.all()
            && let (Some(written), Some(expected)) = (&found.written, expected)
        {
            let pattern = match written {
                _ if !expected.wrapped => Some(written),
                Pattern::Of(made, args) if tables.is_option(*made) || tables.is_result(*made) => {
                    args.first()
                }
                _ => None,
            };
            if let Some(pattern) = pattern {
                tables.fits(pattern, self.now(expected.ty), &mut told);
            }
        }
        // A template for values of reflection alone has no type name, and
        // its key is `Type::Unit`.
        let Some(of) = tables.key(&told) else {
            let missing = told.missing().unwrap_or(0);
            let waits = found.told_by_values(missing)
                || self.trying()
                || expected.is_some_and(|expected| !tables.settled(expected.ty));
            if waits {
                return Ok(None);
            }
            return Err(self.untold(template, &told, missing, pos));
        };
        let own = found.owner.as_ref().is_none_or(|owner| !owner.any());
        let given = &found.generics.given;
        if !written && own && !given.is_empty() {
            let types = given.iter().filter_map(|&at| told.get(at)).collect();
            self.note_types(pos, types);
        }
        let Some(knowns) = self.knowns_of(template, of, values, places)? else {
            return Ok(None);
        };
        let made = tables.function_copies.get(&(template, of, knowns)).copied();
        if made.is_none() {
            // A copy that the body of a copy asks for is told at the use
            // that started it all.
            let asked = self.signature.copy.map_or(pos, |copy| copy.asked);
            self.wants.push(Want::Function {
                template,
                of,
                knowns,
                asked,
            });
        }
        Ok(made)
    }

    /// The set of the values of reflection a call passes, by its place in
    /// the list of sets. None while a value is not known yet.
    fn knowns_of(
        &mut self,
        template: usize,
        of: Type,
        values: &[Expr],
        places: &[Pos],
    ) -> Result<Option<usize>, Error> {
        let tables = self.tables;
        let found = &tables.templates[template];
        let told = tables.told(&found.generics.names, of);
        let mut knowns = Vec::new();
        for ((pattern, value), place) in found.params.iter().zip(values).zip(places) {
            let Some(ty) = self.filled(pattern, &told, *place) else {
                return Ok(None);
            };
            let Some(meta) = tables.meta_in(ty) else {
                continue;
            };
            match constant(value) {
                Some(known) => knowns.push(known),
                None if self.trying() || !tables.settled(value.ty) => return Ok(None),
                None => {
                    return Err(Error::at(
                        *place,
                        format!(
                            "`{}` takes a `{}` here, which has to be known while the program is built",
                            found.source.name,
                            meta.name()
                        ),
                    ));
                }
            }
        }
        if knowns.is_empty() {
            return Ok(Some(0));
        }
        Ok(Some(tables.known_set(knowns)))
    }

    /// The types written in the `< >` of a call, None for a `_`.
    pub(in crate::check) fn explicit_types(
        &mut self,
        types: &'a [Option<TypeName>],
    ) -> Result<Vec<Option<Type>>, Error> {
        let mut found = Vec::with_capacity(types.len());
        for ty in types {
            found.push(match ty {
                Some(ty) => Some(self.written(ty)?),
                None => None,
            });
        }
        Ok(found)
    }

    /// The types a call of the template at `template` starts with: the
    /// ones it writes in `< >`, each for a declared type name in its order.
    pub(in crate::check) fn told_for(
        &self,
        template: usize,
        explicit: Option<Vec<Option<Type>>>,
        pos: Pos,
    ) -> Result<Told<'a>, Error> {
        let found = &self.tables.templates[template];
        let mut told = Told::new(&found.generics.names);
        let Some(explicit) = explicit else {
            return Ok(told);
        };
        let given = &found.generics.given;
        let name = &found.source.name;
        if given.is_empty() {
            return Err(Error::at(
                pos,
                format!("`{name}` declares no type names, so no `< >` stands behind it"),
            ));
        }
        if explicit.len() != given.len() {
            let names: Vec<String> = given
                .iter()
                .map(|at| format!("`{}`", told.name(*at)))
                .collect();
            let what = if given.len() == 1 { "name" } else { "names" };
            return Err(Error::at(
                pos,
                format!(
                    "`{name}` has {} type {what}, {}, but this `< >` gives {}",
                    given.len(),
                    names.join(" and "),
                    explicit.len()
                ),
            ));
        }
        // A type that is not known yet, like a type name of a template
        // read with no types, tells nothing, like a `_`.
        for (at, ty) in given.iter().zip(explicit) {
            if let Some(ty) = ty
                && self.tables.settled(ty)
            {
                told.set(*at, ty);
            }
        }
        Ok(told)
    }

    /// The error for a call that tells no type for the type name at
    /// `missing` of the template at `template`.
    fn untold(&self, template: usize, told: &Told, missing: usize, pos: Pos) -> Error {
        let found = &self.tables.templates[template];
        let name = &found.source.name;
        let written: Vec<&str> = found
            .generics
            .given
            .iter()
            .map(|at| if *at == missing { "Point" } else { "_" })
            .collect();
        let call = if written.contains(&"Point") {
            format!(
                ", or write it in the call, like `{name}<{}>(..)`",
                written.join(", ")
            )
        } else {
            String::new()
        };
        Error::at(
            pos,
            format!(
                "nothing here says what `{}` of `{name}` is. Give the place a type, like `p: Point = {name}(..)`{call}",
                told.name(missing)
            ),
        )
    }
}

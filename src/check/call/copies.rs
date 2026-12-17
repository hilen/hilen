//! The copy of a template a call means: the types of its type names, from
//! the `< >` of the call, from its values and from its place.

use super::super::{
    body::{Expected, Scope},
    known::constant,
    template::{Pattern, Told, Want},
    typing::{self, CallForm, CallRule, CopyRule, Specialization},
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
        let owner_count = usize::from(found.owner.is_some() && receiver.is_some());
        pairs.truncate(owner_count + places.len());
        for (_, ty) in &mut pairs {
            *ty = self.now(*ty);
        }
        let result = found.written.as_ref().zip(expected).and_then(|(written, context)| {
            let pattern = match written {
                _ if !context.wrapped => written,
                Pattern::Of(made, args) if tables.is_option(*made) || tables.is_result(*made) => {
                    args.first()?
                }
                _ => return None,
            };
            Some((pattern, self.now(context.ty)))
        });
        if let Some(failed) = tables.fit_signature(&pairs, result, &mut told) {
            let Some(index) = failed.checked_sub(owner_count) else {
                return Ok(None);
            };
            let (pattern, ty) = pairs[failed];
            let place = places[index];
            if let Some(wanted) = self.filled(pattern, &told, place) {
                self.wish(&values[index], wanted);
            }
            let problem = self.misfit(pattern, &told, ty, "this call");
            return Err(Error::at(place, problem));
        }
        let key = tables.key(&told);
        let missing = told.missing().unwrap_or(0);
        let given = &found.generics.given;
        let rule = Specialization {
            complete: key.is_some(),
            from_values: key.is_none() && found.told_by_values(missing),
            trying: self.trying(),
            pending: key.is_none() && expected.is_some_and(|context| !tables.settled(context.ty)),
            written,
            own: found.owner.as_ref().is_none_or(|owner| !owner.any()),
            given: !given.is_empty(),
        }.decide();
        match rule {
            CopyRule::Wait => return Ok(None),
            CopyRule::Missing => return Err(self.untold(template, &told, missing, pos)),
            CopyRule::Infer => {
                let types = given.iter().filter_map(|&at| told.get(at)).collect();
                self.note_types(pos, types);
            }
            CopyRule::Specialize => {}
        }
        let of = key.unwrap();
        let Some(knowns) = self.knowns_of(template, of, values, places)? else {
            return Ok(None);
        };
        let made = tables.function_copies.find(template, of, knowns);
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
        let rule = typing::call(CallForm::TypeArguments, given.len(), explicit.len(), false);
        if rule == CallRule::NoTypeParameters {
            return Err(Error::at(
                pos,
                format!("`{name}` declares no type names, so no `< >` stands behind it"),
            ));
        }
        if rule == CallRule::WrongCount {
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

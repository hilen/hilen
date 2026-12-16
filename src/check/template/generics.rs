//! The type names a head or a body can use. A head with no `< >` has `T`
//! when it names it. A head with `< >` has the names it declares there, and
//! a method also has the ones of its struct, in front of its own.

use super::{
    super::{Tables, names::Seen},
    Pattern, holds_nothing, no_any,
};
use crate::{
    ast::{self, ANY, BOOL, TEXT, TypeName},
    error::Error,
    meta::{BUILDER, Meta},
    number,
};

/// What a type a head writes can add to the type names.
#[derive(Clone, Copy, Default, PartialEq, Eq)]
pub(in crate::check) enum Grows {
    /// The head of a function: a `T`, and a type for each type of a
    /// template struct it writes with no `< >`.
    Head,
    /// A field of a struct, or a body, which name only the types known.
    #[default]
    Never,
}

/// The type names a head or a body can use, by their places.
#[derive(Clone, Default)]
pub(in crate::check) struct Generics<'a> {
    /// Each type name, None for a type of a template struct that a head
    /// writes with no `< >`.
    pub(in crate::check) names: Vec<Option<&'a str>>,
    /// The names whose types a call can write in `< >`, by their places
    /// in `names`: the declared ones of the function, or its `T`.
    pub(in crate::check) given: Vec<usize>,
    /// A head declares type names, so `T` has no meaning of its own.
    pub(in crate::check) declared: bool,
    pub(in crate::check) grows: Grows,
    pub(in crate::check) bindings: Vec<Pattern>,
    pub(in crate::check) expanding: Vec<usize>,
}

impl<'a> Generics<'a> {
    /// The names of a template struct, which every method of it has.
    pub(in crate::check) fn of_struct(names: &[&'a str], declared: bool) -> Self {
        Self {
            names: names.iter().copied().map(Some).collect(),
            given: Vec::new(),
            declared,
            ..Self::default()
        }
    }

    /// The place of the type name `name`.
    pub(in crate::check) fn find(&self, name: &str) -> Option<usize> {
        self.names.iter().position(|known| *known == Some(name))
    }

    /// The names as the code of a body sees them: it adds none.
    pub(in crate::check) fn fixed(&self) -> Self {
        Self {
            grows: Grows::Never,
            ..self.clone()
        }
    }

    /// `T` as a type of this head or body: the one it has, or a new one in
    /// a head with no declared names.
    pub(in crate::check) fn any(&mut self, ty: &TypeName) -> Result<Pattern, Error> {
        if let Some(at) = self.find(ANY) {
            return Ok(Pattern::Param(at));
        }
        if self.declared {
            return Err(Error::at(
                ty.pos,
                format!(
                    "`{ANY}` is not declared here, the `< >` of the head names every type it uses, like `<{ANY}>`"
                ),
            ));
        }
        if self.grows == Grows::Never {
            let why = if self.names.is_empty() {
                "this code is in none"
            } else {
                "it does not stand in the head"
            };
            return Err(no_any(ty, why));
        }
        self.names.push(Some(ANY));
        Ok(Pattern::Param(self.names.len() - 1))
    }

    /// The types of a template struct with `count` type names that a type
    /// writes with no `< >`, like the `Table` of `size Table -> I64`.
    pub(in crate::check) fn bare(
        &mut self,
        ty: &TypeName,
        count: usize,
    ) -> Result<Vec<Pattern>, Error> {
        if count == 1 && !self.declared {
            return Ok(vec![self.any(ty)?]);
        }
        if self.grows == Grows::Head {
            let first = self.names.len();
            self.names.extend((0..count).map(|_| None));
            return Ok((first..first + count).map(Pattern::Param).collect());
        }
        let types = vec!["F64"; count].join(", ");
        let what = if count == 1 { "its type" } else { "its types" };
        Err(Error::at(
            ty.pos,
            format!(
                "`{0}` is written with {what} in `< >` here, like `{0}<{types}>`",
                ty.name
            ),
        ))
    }
}

impl<'a> Tables<'a> {
    /// Refuses a declared type name that is a constant too: in a body the
    /// name would mean both.
    pub(in crate::check) fn no_constant_names(&self) -> Result<(), Error> {
        let functions = self.templates.iter().map(|found| &found.source.types);
        let structs = self
            .struct_templates
            .iter()
            .map(|found| &found.source.types);
        for named in functions.chain(structs).flatten() {
            let unit = named.pos.origin.unit();
            if !matches!(
                self.constant_names.seen(self.world, unit, &named.name),
                Seen::None
            ) {
                return Err(Error::at(
                    named.pos,
                    format!(
                        "`{}` is a constant already, a type name needs a name of its own",
                        named.name
                    ),
                ));
            }
        }
        Ok(())
    }

    /// Adds the type names a head declares in `< >` to `generics`. Each one
    /// starts with a capital letter, is not a type that is there already,
    /// and is declared once.
    pub(in crate::check) fn declare(
        &self,
        declared: &'a [ast::Named],
        generics: &mut Generics<'a>,
    ) -> Result<(), Error> {
        for named in declared {
            let name = named.name.as_str();
            if !name.starts_with(|first: char| first.is_ascii_uppercase()) {
                return Err(Error::at(
                    named.pos,
                    format!("the type name `{name}` starts with a capital letter, like a struct"),
                ));
            }
            if generics.find(name).is_some() {
                return Err(Error::at(
                    named.pos,
                    format!("the type name `{name}` is declared twice"),
                ));
            }
            let built_in = number::named(name).is_some()
                || [BOOL, TEXT, BUILDER].contains(&name)
                || Meta::named(name).is_some();
            if built_in || self.named_at(None, name, named.pos)?.is_some() {
                return Err(Error::at(
                    named.pos,
                    format!("`{name}` is a type already, a type name needs a name of its own"),
                ));
            }
            generics.names.push(Some(name));
            generics.given.push(generics.names.len() - 1);
            generics.declared = true;
        }
        Ok(())
    }

    pub(super) fn type_arguments(
        &self,
        template: usize,
        ty: &TypeName,
        generics: &mut Generics<'a>,
    ) -> Result<Vec<Pattern>, Error> {
        let found = &self.struct_templates[template];
        let count = found.names.len();
        let required = found
            .source
            .types
            .iter()
            .position(|param| param.default.is_some())
            .unwrap_or(count);
        let mut args = if !ty.args.is_empty() || required == 0 {
            if !(required..=count).contains(&ty.args.len()) {
                return Err(self.wrong_types(template, ty.args.len(), ty.pos));
            }
            let mut args = Vec::with_capacity(count);
            for arg in &ty.args {
                args.push(self.pattern(arg, generics)?);
            }
            args
        } else if holds_nothing(found.source) {
            vec![Pattern::Unit]
        } else {
            generics.bare(ty, count)?
        };
        while args.len() < count {
            let at = args.len();
            let default = found.source.types[at]
                .default
                .as_ref()
                .ok_or_else(|| self.wrong_types(template, at, ty.pos))?;
            if generics.expanding.contains(&template) {
                return Err(Error::at(
                    default.pos,
                    "a default type cannot depend on itself",
                ));
            }
            let mut outer = Generics::of_struct(&found.names[..at], true);
            outer.bindings.clone_from(&args);
            outer.expanding.clone_from(&generics.expanding);
            outer.expanding.push(template);
            args.push(self.pattern(default, &mut outer)?);
        }
        if self.is_result(template) && matches!(args.get(1), Some(Pattern::Unit)) {
            return Err(Error::at(ty.pos, "a Result error cannot be Void"));
        }
        Ok(args)
    }
}

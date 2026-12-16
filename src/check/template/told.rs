//! The types of the type names of a template: as far as a call or a struct
//! value has told them, and as the key of a copy. A template with 1 type
//! name has that type as its key, so a copy of `Pair<F64>` is keyed by `F64`.
//! One with more has a `Type::Args` that holds the list.

use super::{super::Tables, CopyOf, Pattern};
use crate::typed::Type;

/// The types of the type names of a template, each None while nothing has
/// told it, with the names a message writes for them.
#[derive(Clone, Default)]
pub(in crate::check) struct Told<'a> {
    names: Vec<Option<&'a str>>,
    types: Vec<Option<Type>>,
}

impl<'a> Told<'a> {
    /// No type known yet of a template with these type names.
    pub(in crate::check) fn new(names: &[Option<&'a str>]) -> Self {
        Self {
            names: names.to_vec(),
            types: vec![None; names.len()],
        }
    }

    /// The type of the type name at `at`, when it is known.
    pub(in crate::check) fn get(&self, at: usize) -> Option<Type> {
        self.types.get(at).copied().flatten()
    }

    /// Tells the type of the type name at `at`.
    pub(in crate::check) fn set(&mut self, at: usize, ty: Type) {
        if let Some(slot) = self.types.get_mut(at) {
            *slot = Some(ty);
        }
    }

    /// The type name at `at` as a message writes it. A type of a template
    /// struct that a head writes with no `< >` has no name of its own.
    pub(in crate::check) fn name(&self, at: usize) -> &'a str {
        self.names.get(at).copied().flatten().unwrap_or("_")
    }

    /// Every type is known.
    pub(in crate::check) fn all(&self) -> bool {
        self.types.iter().all(Option::is_some)
    }

    /// Every type name that stands in the pattern has its type.
    pub(in crate::check) fn fills(&self, pattern: &Pattern) -> bool {
        self.untold_in(pattern).is_none()
    }

    /// The first type name that stands in the pattern and has no type.
    pub(in crate::check) fn untold_in(&self, pattern: &Pattern) -> Option<usize> {
        (0..self.types.len()).find(|at| self.types[*at].is_none() && pattern.holds(*at))
    }

    /// The first type name whose type is not known.
    pub(in crate::check) fn missing(&self) -> Option<usize> {
        self.types.iter().position(Option::is_none)
    }

    pub(in crate::check) fn count(&self) -> usize {
        self.types.len()
    }

    /// The types with `Type::Unknown` for each one not known.
    pub(in crate::check) fn types(&self) -> Vec<Type> {
        self.types
            .iter()
            .map(|ty| ty.unwrap_or(Type::Unknown))
            .collect()
    }
}

impl<'a> Tables<'a> {
    /// The types the key `of` of a copy gives to the type names `names`.
    /// The try of a template has `Type::Unknown` for each of them.
    pub(in crate::check) fn told(&self, names: &[Option<&'a str>], of: Type) -> Told<'a> {
        let types = match of {
            Type::Args(at) => self.args_at(at),
            _ if names.len() == 1 => vec![of],
            _ => vec![of; names.len()],
        };
        Told {
            names: names.to_vec(),
            types: types.into_iter().map(Some).collect(),
        }
    }

    pub(in crate::check) fn method_key(&self, copy: CopyOf) -> Option<Type> {
        let template = &self.templates[copy.template];
        let Some(owner) = &template.owner else {
            return Some(copy.of);
        };
        let told = self.told_of(Some(copy));
        let types: Vec<_> = (0..told.count())
            .filter(|&at| !owner.holds(at))
            .filter_map(|at| told.get(at))
            .collect();
        match types.as_slice() {
            [] => None,
            [only] => Some(*only),
            _ => Some(self.args_of(types)),
        }
    }

    /// The key of the copy for the types that `told` holds. None while
    /// one of them is not known. A template with no type name, one for
    /// values of reflection alone, has the key `Type::Unit`.
    pub(in crate::check) fn key(&self, told: &Told) -> Option<Type> {
        if !told.all() {
            return None;
        }
        Some(match told.types().as_slice() {
            [] => Type::Unit,
            [only] => *only,
            many => self.args_of(many.to_vec()),
        })
    }

    /// The key of a copy with these types, for a template with more than 1
    /// type name.
    fn args_of(&self, types: Vec<Type>) -> Type {
        let mut args = self.args.borrow_mut();
        let at = match args.iter().position(|known| *known == types) {
            Some(at) => at,
            None => {
                args.push(types);
                args.len() - 1
            }
        };
        Type::Args(at)
    }

    /// The types of the key `Type::Args(at)`.
    pub(in crate::check) fn args_at(&self, at: usize) -> Vec<Type> {
        self.args.borrow()[at].clone()
    }

    /// No type known yet of the template struct at `template`.
    pub(in crate::check) fn struct_told(&self, template: usize) -> Told<'a> {
        Told::new(&self.struct_templates[template].names())
    }
}

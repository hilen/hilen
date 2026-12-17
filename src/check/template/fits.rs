//! Whether a value fits a type a head writes, and how a message names
//! such a type.

use super::{super::Tables, Pattern, Told, holds_nothing};
use crate::{
    ast::{BOOL, HEAP, TEXT, WEAK, function_type},
    meta::BUILDER,
    number,
    typed::Type,
};

#[cfg(any(test, bootstrap))]
use crate::library::task_type;
#[cfg(not(bootstrap))]
pub(super) mod native;

impl Tables<'_> {
    /// A value of the type `ty` can stand where the pattern is written.
    /// `told` holds the types of the call as far as the values before told
    /// them, and a type name in the pattern that has no type yet takes the
    /// one here.
    pub(in crate::check) fn fits(&self, pattern: &Pattern, ty: Type, told: &mut Told) -> bool {
        #[cfg(bootstrap)]
        return self.reference_fits(pattern, ty, told);
        #[cfg(not(bootstrap))]
        {
            #[cfg(test)]
            let mut reference = told.clone();
            let accepted = native::matches(self, pattern, ty, told);
            #[cfg(test)]
            {
                assert_eq!(accepted, self.reference_fits(pattern, ty, &mut reference));
                for at in 0..told.count() {
                    assert!(told.get(at) == reference.get(at), "different binding at {at}");
                }
            }
            accepted
        }
    }

    #[cfg(any(test, bootstrap))]
    fn reference_fits(&self, pattern: &Pattern, ty: Type, told: &mut Told) -> bool {
        if !self.settled(ty) {
            return true;
        }
        match pattern {
            Pattern::Number(number) => ty == *number,
            Pattern::Bool => ty == Type::Bool,
            Pattern::Text => ty == Type::Text,
            Pattern::Unit => ty == Type::Unit,
            Pattern::Struct(index) => ty == Type::Struct(*index),
            Pattern::Handle(index) => ty == Type::Handle(*index),
            Pattern::Meta(meta) => ty == Type::Meta(*meta),
            // A type name is a value, so a bare `Result` is no
            // `Result<T>`: its `Ok` holds nothing a `Ok(x)` could name.
            Pattern::Param(_) if ty == Type::Unit => false,
            Pattern::Param(at) => match told.get(*at) {
                Some(known) => known == ty,
                None => {
                    told.set(*at, ty);
                    true
                }
            },
            Pattern::Of(template, args) => {
                let Type::Struct(index) = ty else {
                    return false;
                };
                let Some((made, of)) = self.copied[index] else {
                    return false;
                };
                if made != *template {
                    return false;
                }
                if of == Type::Unit
                    && task_type(&self.structs[index].name)
                    && let [Pattern::Param(at)] = args.as_slice()
                {
                    told.set(*at, Type::Unit);
                    return true;
                }
                let names = self.struct_templates[made].names();
                let types = self.told(&names, of).types();
                args.iter()
                    .zip(types)
                    .all(|(arg, ty)| self.reference_fits(arg, ty, told))
            }
            Pattern::Array(inner) => match ty {
                Type::Array(at) => self.reference_fits(inner, self.element(at), told),
                _ => false,
            },
            Pattern::Heap(inner) => match ty {
                Type::Heap(at) => self.reference_fits(inner, self.heap_value(at), told),
                _ => false,
            },
            Pattern::Weak(inner) => match ty {
                Type::Weak(at) => self.reference_fits(inner, self.heap_value(at), told),
                _ => false,
            },
            Pattern::Builder(inner, case) => {
                let Type::Struct(index) = ty else {
                    return false;
                };
                let Some(made) = self.built.get(&index) else {
                    return false;
                };
                let named = made
                    .case
                    .map(|at| self.structs[made.owner].cases[at].name.as_str());
                named == case.as_deref() && self.reference_fits(inner, Type::Struct(made.owner), told)
            }
            Pattern::Dict(key, value) => match ty {
                Type::Dict(at) => {
                    let (key_type, value_type) = self.entry(at);
                    self.reference_fits(key, key_type, told) && self.reference_fits(value, value_type, told)
                }
                _ => false,
            },
            Pattern::Function(takes, gives) => {
                let Type::Function(at) = ty else {
                    return false;
                };
                let (taken, given) = self.callable(at);
                takes.len() == taken.len()
                    && takes
                        .iter()
                        .zip(taken)
                        .all(|(pattern, ty)| self.reference_fits(pattern, ty, told))
                    && self.reference_fits(gives, given, told)
            }
        }
    }

    pub(in crate::check) fn fit_signature(
        &self,
        pairs: &[(&Pattern, Type)],
        result: Option<(&Pattern, Type)>,
        told: &mut Told,
    ) -> Option<usize> {
        #[cfg(bootstrap)]
        return self.reference_signature(pairs, result, told);
        #[cfg(not(bootstrap))]
        {
            #[cfg(test)]
            let mut reference = told.clone();
            let failed = native::signature(self, pairs, result, told);
            #[cfg(test)]
            {
                assert_eq!(failed, self.reference_signature(pairs, result, &mut reference));
                for at in 0..told.count() {
                    assert!(told.get(at) == reference.get(at), "different call binding at {at}");
                }
            }
            failed
        }
    }

    #[cfg(any(test, bootstrap))]
    fn reference_signature(
        &self,
        pairs: &[(&Pattern, Type)],
        result: Option<(&Pattern, Type)>,
        told: &mut Told,
    ) -> Option<usize> {
        for (index, &(pattern, ty)) in pairs.iter().enumerate() {
            if !self.reference_fits(pattern, ty, told) {
                return Some(index);
            }
        }
        if !told.all() && let Some((pattern, ty)) = result {
            self.reference_fits(pattern, ty, told);
        }
        None
    }

    /// A pattern as a message names a value of it, like ``a `Pair<F64>` ``.
    /// `told` holds the types of the call, as far as they are known.
    pub(in crate::check) fn wanted(&self, pattern: &Pattern, told: &Told) -> String {
        match pattern {
            Pattern::Number(number) => number::a(&self.type_name(*number)),
            Pattern::Param(at) if told.get(*at).is_some_and(Type::is_number) => {
                number::a(&self.shown(pattern, told))
            }
            // What the function gives is told by the function itself.
            Pattern::Function(takes, gives)
                if told.untold_in(gives).is_some()
                    && takes.iter().all(|taken| told.untold_in(taken).is_none()) =>
            {
                let wanted: Vec<String> =
                    takes.iter().map(|taken| self.wanted(taken, told)).collect();
                format!("a function that takes {}", wanted.join(" and "))
            }
            other => format!("a `{}`", self.shown(other, told)),
        }
    }

    fn shown(&self, pattern: &Pattern, told: &Told) -> String {
        match pattern {
            Pattern::Number(number) => self.type_name(*number),
            Pattern::Bool => BOOL.to_string(),
            Pattern::Text => TEXT.to_string(),
            Pattern::Unit => "no value".to_string(),
            Pattern::Param(at) => told
                .get(*at)
                .map_or_else(|| told.name(*at).to_string(), |ty| self.type_name(ty)),
            Pattern::Struct(index) => self.labels[*index].clone(),
            Pattern::Handle(index) => self.handles[*index].name.clone(),
            Pattern::Meta(meta) => meta.name().to_string(),
            Pattern::Of(template, args) => {
                let source = self.struct_templates[*template].source;
                let name = &source.name;
                let open =
                    |arg: &Pattern| matches!(arg, Pattern::Param(at) if told.get(*at).is_none());
                match args.as_slice() {
                    [Pattern::Unit, Pattern::Text] if self.is_result(*template) => name.clone(),
                    [ok, Pattern::Text] if self.is_result(*template) => {
                        format!("{name}<{}>", self.shown(ok, told))
                    }
                    [Pattern::Unit] => name.clone(),
                    _ if args.iter().all(open) && !holds_nothing(source) => name.clone(),
                    [only] if self.is_option(*template) => format!("{}?", self.shown(only, told)),
                    _ => {
                        let shown: Vec<String> =
                            args.iter().map(|arg| self.shown(arg, told)).collect();
                        format!("{name}<{}>", shown.join(", "))
                    }
                }
            }
            Pattern::Array(inner) => format!("[{}]", self.shown(inner, told)),
            Pattern::Heap(inner) => format!("{HEAP}<{}>", self.shown(inner, told)),
            Pattern::Weak(inner) => format!("{WEAK}<{}>", self.shown(inner, told)),
            Pattern::Builder(inner, case) => {
                let case = case
                    .as_ref()
                    .map_or_else(String::new, |case| format!(".{case}"));
                format!("{BUILDER}<{}{case}>", self.shown(inner, told))
            }
            Pattern::Dict(key, value) => {
                format!("[{}: {}]", self.shown(key, told), self.shown(value, told))
            }
            Pattern::Function(takes, gives) => {
                let taken: Vec<String> = takes.iter().map(|ty| self.shown(ty, told)).collect();
                let one =
                    matches!(takes.as_slice(), [only] if !matches!(only, Pattern::Function(..)));
                function_type(&taken, one, &self.shown(gives, told))
            }
        }
    }
}

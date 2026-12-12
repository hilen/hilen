//! The types a body writes, and the types of the heads of templates as a
//! body fills them in.

use super::{
    body::Scope,
    template::{Generics, Pattern, Told, Want},
};
use crate::{
    ast::TypeName,
    error::{Error, Pos},
    typed::Type,
};

impl<'a> Scope<'a> {
    /// The type the source names at `ty`. It is not known while a struct of
    /// a template in it is not made yet: this asks for the struct then.
    pub(super) fn written(&mut self, ty: &TypeName) -> Result<Type, Error> {
        let mut generics = self.generics();
        let pattern = self.tables.pattern(ty, &mut generics)?;
        let told = self.tables.told_of(self.signature.copy);
        let found = self
            .filled(&pattern, &told, ty.pos)
            .unwrap_or(Type::Unknown);
        self.tables.keys_fit(found, ty.pos)?;
        Ok(found)
    }

    /// The type names the code of the function can use: the ones of its
    /// template, none for a function that is no copy of one.
    pub(super) fn generics(&self) -> Generics<'a> {
        self.signature.copy.map_or_else(Generics::default, |copy| {
            self.tables.templates[copy.template].generics.fixed()
        })
    }

    /// The type a pattern is with the types `told` gives its type names.
    /// None while a type name has no type yet, and while a struct of a
    /// template in it is not made yet.
    pub(super) fn filled(&mut self, pattern: &Pattern, told: &Told, pos: Pos) -> Option<Type> {
        match pattern {
            Pattern::Number(number) => Some(*number),
            Pattern::Bool => Some(Type::Bool),
            Pattern::Text => Some(Type::Text),
            Pattern::Unit => Some(Type::Unit),
            Pattern::Struct(index) => Some(Type::Struct(*index)),
            Pattern::Handle(index) => Some(Type::Handle(*index)),
            Pattern::Meta(meta) => Some(Type::Meta(*meta)),
            Pattern::Param(at) => told.get(*at),
            Pattern::Of(template, args) => {
                let template = *template;
                let mut inner = self.tables.struct_told(template);
                for (at, arg) in args.iter().enumerate() {
                    let ty = self.filled(arg, told, pos)?;
                    inner.set(at, ty);
                }
                let of = self.tables.key(&inner)?;
                let made = self.tables.struct_copies.get(&(template, of)).copied();
                if made.is_none() {
                    self.wants.push(Want::Struct { template, of, pos });
                }
                made.map(Type::Struct)
            }
            // A part that waits for a copy is not known yet. The type
            // stands without it, so a function written for it is read.
            Pattern::Function(takes, gives) => {
                let mut part = |ty: &Pattern| self.filled(ty, told, pos).unwrap_or(Type::Unknown);
                let taken = takes.iter().map(&mut part).collect();
                let gives = part(gives);
                Some(self.tables.function_of(taken, gives))
            }
            Pattern::Array(inner) => {
                let inner = self.filled(inner, told, pos)?;
                Some(self.tables.array_of(inner))
            }
            Pattern::Heap(inner) => {
                let inner = self.filled(inner, told, pos)?;
                Some(self.tables.heap_of(inner))
            }
            Pattern::Weak(inner) => {
                let inner = self.filled(inner, told, pos)?;
                Some(self.tables.weak_of(inner))
            }
            Pattern::Builder(inner, case) => {
                let Type::Struct(owner) = self.filled(inner, told, pos)? else {
                    return None;
                };
                let made = self.tables.made_of(owner, case.as_deref(), pos).ok()?;
                let found = self.tables.builders.get(&made).copied();
                if found.is_none() {
                    self.wants.push(Want::Builder { made, pos });
                }
                found.map(Type::Struct)
            }
            Pattern::Dict(key, value) => {
                let key = self.filled(key, told, pos)?;
                let value = self.filled(value, told, pos)?;
                Some(self.tables.dict_of(key, value))
            }
        }
    }

    /// The error text for a value that does not fit a type with a type
    /// name in it. `told` holds the types the values before gave, and
    /// `around` names what they stand in, like `this call`.
    pub(super) fn misfit(
        &self,
        pattern: &Pattern,
        told: &Told,
        found: Type,
        around: &str,
    ) -> String {
        let known = match pattern {
            Pattern::Param(at) => told.get(*at).map(|known| (*at, known)),
            _ => None,
        };
        match known {
            Some((at, known)) => format!(
                "`{}` is {} in {around}, but this is {}",
                told.name(at),
                self.a(known),
                self.a(found)
            ),
            None => format!(
                "{} is needed here, but this is {}",
                self.tables.wanted(pattern, told),
                self.a(found)
            ),
        }
    }
}

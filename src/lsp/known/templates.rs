//! The types of templates as far as the tokens tell them: what each type
//! name of 1 use is, and what a field, a call or a value is with them.

use super::Known;
use crate::{
    ast::{ANY, BinaryOp, HEAP, VOID, WEAK},
    library::shared_type,
    lsp::index::{Function, Ty},
};

/// The types of the type names of 1 use of a template, by their names, as
/// far as the tokens tell them.
#[derive(Clone, Debug, Default)]
pub struct Told(Vec<(String, Ty)>);

impl Told {
    /// Each name with the type at its place.
    pub fn of(names: &[String], types: &[Ty]) -> Self {
        Self(names.iter().cloned().zip(types.iter().cloned()).collect())
    }

    pub fn get(&self, name: &str) -> Option<&Ty> {
        self.0
            .iter()
            .find(|(known, _)| known == name)
            .map(|(_, ty)| ty)
    }

    pub fn set(&mut self, name: &str, ty: Ty) {
        match self.0.iter_mut().find(|(known, _)| known == name) {
            Some((_, known)) => *known = ty,
            None => self.0.push((name.to_string(), ty)),
        }
    }
}

impl Known<'_> {
    /// The type of a value of a case of the enum `owner`. The values of a
    /// case of a template enum tell its types. `values` are the types of
    /// the values in its `()`.
    pub fn case_type(self, owner: &str, name: &str, values: &[Option<Ty>]) -> Ty {
        let bare = Ty::Struct(owner.to_string());
        let Some((_, case)) = self.case(owner, name).filter(|_| self.template(owner)) else {
            return bare;
        };
        let mut told = Told::default();
        for (pattern, value) in case.data.iter().zip(values) {
            if let (Some(pattern), Some(value)) = (pattern, value)
                && !self.fits(pattern, value, &mut told)
            {
                break;
            }
        }
        self.defaults(owner, &mut told);
        self.with_told(owner, &told)
    }

    /// The struct is a template: it declares type names in `< >`, or a
    /// field or a case of it names `T` or holds a template struct with no
    /// `< >`.
    pub fn template(self, name: &str) -> bool {
        self.template_within(name, &mut Vec::new())
    }

    /// `seen` are the structs looked into already. A struct can hold
    /// itself, and a second look into one finds nothing the first did not.
    fn template_within(self, name: &str, seen: &mut Vec<String>) -> bool {
        if seen.iter().any(|known| known == name) {
            return false;
        }
        // The value of a heap has no field, the compiler knows its `T`.
        if name == HEAP || name == WEAK || shared_type(name) {
            return true;
        }
        seen.push(name.to_string());
        let Some((_, item)) = self.structure(name) else {
            return false;
        };
        if !item.types.is_empty() {
            return true;
        }
        let fields = item.fields.iter().map(|field| field.ty.as_ref());
        let cases = item
            .cases
            .iter()
            .flat_map(|case| case.data.iter().map(Option::as_ref));
        fields
            .chain(cases)
            .flatten()
            .any(|ty| self.names_any(ty, seen))
    }

    /// A type name stands in the type: by its name, or as a template
    /// struct with no `< >`.
    fn names_any(self, ty: &Ty, seen: &mut Vec<String>) -> bool {
        match ty {
            Ty::Param(_) => true,
            Ty::Real | Ty::Float32 | Ty::Whole(_) | Ty::Open(_) | Ty::Bool | Ty::Text => false,
            Ty::Of(_, args) => args.iter().any(|arg| self.names_any(arg, seen)),
            Ty::Array(of) => self.names_any(of, seen),
            Ty::Dict(key, value) => self.names_any(key, seen) || self.names_any(value, seen),
            Ty::Function(takes, gives) => {
                takes.iter().any(|ty| self.names_any(ty, seen)) || self.names_any(gives, seen)
            }
            Ty::Struct(name) => self.template_within(name, seen),
        }
    }

    fn defaults(self, name: &str, told: &mut Told) {
        let Some((_, item)) = self.structure(name) else {
            return;
        };
        for (param, default) in item.types.iter().zip(&item.defaults) {
            if told.get(param).is_none()
                && let Some(pattern) = default
                && let Some(ty) = self.filled(pattern, told)
            {
                told.set(param, ty);
            }
        }
    }

    /// The type names of a template struct in their order: the ones it
    /// declares, else `T`. None for a struct that is no template.
    pub fn type_names(self, name: &str) -> Vec<String> {
        match self.structure(name) {
            Some((_, item)) if !item.types.is_empty() => item.types.clone(),
            Some(_) if self.template(name) => vec![ANY.to_string()],
            _ => Vec::new(),
        }
    }

    /// The template struct `name` with the types `told` gives its type
    /// names. With one of them not told it stays with no `< >`.
    fn with_told(self, name: &str, told: &Told) -> Ty {
        let names = self.type_names(name);
        let args: Option<Vec<Ty>> = names.iter().map(|known| told.get(known).cloned()).collect();
        match args {
            Some(args) if !args.is_empty() => Ty::Of(name.to_string(), args),
            _ => Ty::Struct(name.to_string()),
        }
    }

    /// The types a value of the type `ty` gives the type names of its
    /// struct, like `Key` as `Text` for a `Table<Text, F64>`.
    pub fn told_of(self, ty: &Ty) -> Told {
        match ty {
            Ty::Of(name, args) => {
                let mut told = Told::of(&self.type_names(name), args);
                self.defaults(name, &mut told);
                told
            }
            Ty::Struct(name) => {
                let names = self.type_names(name);
                let open: Vec<Ty> = names.iter().map(|known| Ty::Param(known.clone())).collect();
                Told::of(&names, &open)
            }
            Ty::Real
            | Ty::Float32
            | Ty::Whole(_)
            | Ty::Open(_)
            | Ty::Bool
            | Ty::Text
            | Ty::Param(_)
            | Ty::Array(_)
            | Ty::Dict(..)
            | Ty::Function(..) => Told::default(),
        }
    }

    /// A value of the type `ty` can stand where `pattern` is written.
    /// `told` holds the types of the call as far as the values before
    /// told them, and a type name in the pattern with no type yet takes
    /// the one here.
    pub fn fits(self, pattern: &Ty, ty: &Ty, told: &mut Told) -> bool {
        match (pattern, ty) {
            (Ty::Param(name), _) => match told.get(name) {
                Some(known) => known == ty,
                None => {
                    told.set(name, ty.clone());
                    true
                }
            },
            (Ty::Real, Ty::Real)
            | (Ty::Float32, Ty::Float32)
            | (Ty::Bool, Ty::Bool)
            | (Ty::Text, Ty::Text) => true,
            (Ty::Whole(wanted), Ty::Whole(found)) => wanted == found,
            // A written number is of the number type its place names.
            (Ty::Real | Ty::Float32 | Ty::Whole(_), Ty::Open(_)) => true,
            // A template struct with no `< >` is the one of its own type
            // names.
            (Ty::Struct(name), Ty::Of(other, args)) => {
                let names = self.type_names(name);
                name == other
                    && !names.is_empty()
                    && names
                        .iter()
                        .zip(args)
                        .all(|(known, arg)| self.fits(&Ty::Param(known.clone()), arg, told))
            }
            (Ty::Struct(name), Ty::Struct(other)) => {
                if name == other {
                    for known in self.type_names(name) {
                        if told.get(&known).is_none() {
                            told.set(&known, Ty::Param(known.clone()));
                        }
                    }
                }
                name == other
            }
            (Ty::Of(name, patterns), Ty::Of(other, args)) => {
                name == other
                    && patterns.len() == args.len()
                    && patterns
                        .iter()
                        .zip(args)
                        .all(|(pattern, arg)| self.fits(pattern, arg, told))
            }
            // The tokens did not tell the types of this value.
            (Ty::Of(name, _), Ty::Struct(other)) => name == other,
            (Ty::Array(inner), Ty::Array(element)) => self.fits(inner, element, told),
            (Ty::Dict(key, value), Ty::Dict(key_type, value_type)) => {
                self.fits(key, key_type, told) && self.fits(value, value_type, told)
            }
            (Ty::Function(takes, gives), Ty::Function(taken, given)) => {
                takes.len() == taken.len()
                    && takes
                        .iter()
                        .zip(taken)
                        .all(|(pattern, ty)| self.fits(pattern, ty, told))
                    && self.fits(gives, given, told)
            }
            _ => false,
        }
    }

    /// The type with the type `told` gives in the place of each type name.
    /// A template struct with a type not told stays with no `< >`, and a
    /// bare type name not told is not known.
    pub fn filled(self, ty: &Ty, told: &Told) -> Option<Ty> {
        match ty {
            Ty::Real | Ty::Float32 | Ty::Whole(_) | Ty::Open(_) => Some(ty.clone()),
            Ty::Bool => Some(Ty::Bool),
            Ty::Text => Some(Ty::Text),
            Ty::Param(name) => told.get(name).cloned(),
            Ty::Of(name, args) => {
                let filled: Option<Vec<Ty>> =
                    args.iter().map(|arg| self.filled(arg, told)).collect();
                Some(match filled {
                    Some(args) => Ty::Of(name.clone(), args),
                    None => Ty::Struct(name.clone()),
                })
            }
            Ty::Struct(name) => Some(self.with_told(name, told)),
            Ty::Array(inner) => Some(Ty::Array(Box::new(self.filled(inner, told)?))),
            Ty::Dict(key, value) => Some(Ty::Dict(
                Box::new(self.filled(key, told)?),
                Box::new(self.filled(value, told)?),
            )),
            Ty::Function(takes, gives) => {
                let taken: Option<Vec<Ty>> = takes.iter().map(|ty| self.filled(ty, told)).collect();
                Some(Ty::Function(taken?, Box::new(self.filled(gives, told)?)))
            }
        }
    }

    /// The type of a field of a value of the type `receiver`. The type
    /// names of the field have the types of the value.
    pub fn field_type(self, field: &Ty, receiver: &Ty) -> Option<Ty> {
        self.filled(field, &self.told_of(receiver))
    }

    /// What a function gives for the types of 1 call. `receiver` is the
    /// type a method is called on, `args` the types of the values, and
    /// `written` the types the call writes in `< >`, None for a `_`.
    pub fn gives(
        self,
        function: &Function,
        receiver: Option<&Ty>,
        args: &[Option<Ty>],
        written: &[Option<Ty>],
    ) -> Option<Ty> {
        let mut told = Told::default();
        let names: &[String] = if function.types.is_empty() {
            &[ANY.to_string()]
        } else {
            &function.types
        };
        for (name, ty) in names.iter().zip(written) {
            if let Some(ty) = ty {
                told.set(name, ty.clone());
            }
        }
        let mut fit = true;
        if let (Some(owner), Some(receiver)) = (&function.owner, receiver) {
            fit = self.fits(owner, receiver, &mut told);
        }
        for (param, arg) in function.params().zip(args) {
            if let (true, Some(param), Some(arg)) = (fit, param, arg) {
                fit = self.fits(param, arg, &mut told);
            }
        }
        // A value of another type is a mistake the compiler tells. What
        // the values in front of it said still stands.
        let result = match &function.result {
            Some(ty) => self.filled(ty, &told)?,
            None if function.asynchronous => Ty::Struct(VOID.to_string()),
            None => return None,
        };
        Some(if function.asynchronous {
            Ty::one("Future", result)
        } else {
            result
        })
    }

    /// The type of a struct value. The values of a template struct tell
    /// its types. `values` are the fields the value names, each with the
    /// type of its value.
    pub fn valued(self, name: &str, values: &[(String, Option<Ty>)]) -> Ty {
        let bare = Ty::Struct(name.to_string());
        let Some((_, item)) = self.structure(name).filter(|_| self.template(name)) else {
            return bare;
        };
        let mut told = Told::default();
        for (field, value) in values {
            let pattern = item.fields.iter().find(|known| known.name == *field);
            let pattern = pattern.and_then(|known| known.ty.as_ref());
            if let (Some(pattern), Some(value)) = (pattern, value)
                && !self.fits(pattern, value, &mut told)
            {
                break;
            }
        }
        self.with_told(name, &told)
    }

    /// What an operator gives with a value of `left` in front of it and one of
    /// `right` behind it. `right` is None for the minus in front of a
    /// value.
    pub fn operator(self, left: &Ty, op: BinaryOp, right: Option<&Ty>) -> Option<Ty> {
        let result = |function: &Function| {
            let mut told = Told::default();
            let owner = function.owner.as_ref()?;
            if function.name != op.written() || !self.fits(owner, left, &mut told) {
                return None;
            }
            let mut params = function.params();
            let fits = match (right, params.next()) {
                (None, None) => true,
                (Some(right), Some(Some(param))) => {
                    params.next().is_none() && self.fits(param, right, &mut told)
                }
                _ => false,
            };
            let gives = function.result.as_ref();
            fits.then(|| gives.and_then(|ty| self.filled(ty, &told)))
        };
        self.functions()
            .find_map(|(_, function)| result(function))
            .flatten()
    }
}

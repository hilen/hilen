//! Templates. A struct or a function that names `T` works for every type.
//! Each type it is used with gives 1 copy of it: a struct or a function
//! with that type in the place of `T`. A copy is checked and compiled like
//! any other code, so a template costs nothing when the program runs.

use super::{Signature, Tables, builder::Made, names::Seen};
use crate::{
    ast::{self, ANY, BOOL, BinaryOp, List, OPTION, REAL, RESULT, TEXT, TypeName, function_type},
    error::{Error, Pos, Unit},
    meta::{BUILDER, Meta},
    number,
    typed::{Case, Field, Struct, Type},
};

/// How many template structs can stand inside each other in 1 type, like
/// the 2 of `Pair<Pair<R>>`. A template that uses itself with a bigger type
/// each time would never end, this stops it.
const DEEPEST: usize = 8;

/// A type as a head writes it, where `T` stands for the type each use has.
#[derive(Clone, PartialEq, Eq)]
pub(super) enum Pattern {
    /// A number type, like `R` or `U8`.
    Number(Type),
    Bool,
    Text,
    /// No value, the `T` of a bare `Result`.
    Unit,
    /// `T`.
    Any,
    /// A struct that is no template, by its place in the list of structs.
    Struct(usize),
    Handle(usize),
    /// A template struct, by its place in the list of them, with the type
    /// of its `T`: `Pair<R>`, or `Pair<T>`, which a bare `Pair` means too.
    Of(usize, Box<Pattern>),
    /// An array of the type, like `[T]`.
    Array(Box<Pattern>),
    /// A dictionary from the first type to the second one.
    Dict(Box<Pattern>, Box<Pattern>),
    /// A function that takes values of the first types and gives one of
    /// the second, like `T -> Bool`.
    Function(Vec<Pattern>, Box<Pattern>),
    /// A type of reflection, like `Field`.
    Meta(Meta),
}

impl Pattern {
    /// `T` stands somewhere in the type.
    pub(super) fn any(&self) -> bool {
        match self {
            Self::Any => true,
            Self::Of(_, inner) | Self::Array(inner) => inner.any(),
            Self::Dict(key, value) => key.any() || value.any(),
            Self::Function(takes, gives) => takes.iter().any(Self::any) || gives.any(),
            Self::Number(_)
            | Self::Bool
            | Self::Text
            | Self::Unit
            | Self::Struct(_)
            | Self::Handle(_)
            | Self::Meta(_) => false,
        }
    }

    /// The type of reflection somewhere in the type, like the `Field` of
    /// `[Field]`.
    pub(super) fn meta(&self) -> Option<Meta> {
        match self {
            Self::Meta(meta) => Some(*meta),
            Self::Of(_, inner) | Self::Array(inner) => inner.meta(),
            Self::Dict(key, value) => key.meta().or_else(|| value.meta()),
            Self::Function(takes, gives) => takes.iter().find_map(Self::meta).or(gives.meta()),
            Self::Number(_)
            | Self::Bool
            | Self::Text
            | Self::Unit
            | Self::Any
            | Self::Struct(_)
            | Self::Handle(_) => None,
        }
    }
}

/// What the name of a struct means.
#[derive(Clone, Copy)]
pub(super) enum Named {
    /// A struct that is no template, by its place in the list of structs.
    Struct(usize),
    /// A template struct, by its place in the list of them.
    Template(usize),
    /// A handle type of an `import C` block.
    Handle(usize),
}

/// The struct a template method belongs to.
#[derive(Clone, Copy, PartialEq, Eq, Hash)]
pub(super) enum Owner {
    /// A struct that is no template. Its method is a template by what it
    /// takes.
    Struct(usize),
    /// A template struct, whose every method is a template.
    Template(usize),
}

pub(super) struct StructTemplate<'a> {
    pub(super) source: &'a ast::Struct,
    /// The type of each field, in the order of the source.
    pub(super) fields: Vec<Pattern>,
    /// The types of the values of each case of an enum, in the order of
    /// the source.
    pub(super) cases: Vec<Vec<Pattern>>,
}

/// A function that names `T` in what it takes, or a method of a template
/// struct.
#[derive(Clone)]
pub(super) struct Template<'a> {
    pub(super) source: &'a ast::Function,
    /// The type of a method.
    pub(super) owner: Option<Pattern>,
    /// Without the `self` of a method.
    pub(super) params: Vec<Pattern>,
    /// The type behind a `->`.
    pub(super) written: Option<Pattern>,
}

impl Template<'_> {
    /// A call can tell what `T` is: it stands in the type of the method or
    /// in what the function takes.
    pub(super) fn any(&self) -> bool {
        self.owner.as_ref().is_some_and(Pattern::any) || self.params.iter().any(Pattern::any)
    }

    /// The function has a copy for each use: it names `T`, or takes a
    /// value of reflection.
    pub(super) fn generic(&self) -> bool {
        self.any() || self.by_value() || self.written.as_ref().is_some_and(Pattern::any)
    }

    /// The function takes a value of reflection, so each value it is
    /// called with gives a copy of its own.
    pub(super) fn by_value(&self) -> bool {
        self.params.iter().any(|param| param.meta().is_some())
    }
}

/// What makes a function a copy of a template.
#[derive(Clone, Copy)]
pub(super) struct CopyOf {
    /// The type of `T`. It is not known in the copy that only tries the
    /// body of a template.
    pub(super) of: Type,
    /// The use outside every template that asked for the copy. A mistake
    /// in the copy is told there: the template can be right, and the type
    /// of this use does not fit it.
    pub(super) asked: Pos,
    /// The values of reflection the copy takes, by their place in
    /// `Tables::known_sets`. 0 is the set with none.
    pub(super) knowns: usize,
}

/// A copy of a template that a body needs and that is not made yet.
pub(super) enum Want {
    Struct {
        template: usize,
        of: Type,
        pos: Pos,
    },
    Function {
        template: usize,
        of: Type,
        knowns: usize,
        asked: Pos,
    },
    /// The builder of a struct or of a case of an enum.
    Builder {
        made: Made,
        pos: Pos,
    },
}

/// What a call can mean: a function of the list, or a template that gives
/// the copy for the types of the call.
#[derive(Clone, Copy)]
pub(super) enum Callee {
    Function(usize),
    Template(usize),
}

/// A bare name of the template means the copy whose `T` is no value: the
/// `Result` of the standard library, which a call with nothing to give
/// gives. Any other bare template name means the one of `T`.
pub(super) fn holds_nothing(source: &ast::Struct) -> bool {
    source.name == RESULT && source.pos.origin.unit() == Unit::Std
}

/// The type that stands innermost in a written type: the `R` of
/// `Pair<Pair<R>>`.
fn innermost(ty: &TypeName) -> &TypeName {
    match &ty.of {
        Some(of) => innermost(of),
        None => ty,
    }
}

/// The error for a `T` where no template is around it. `ty` is the type
/// that names it, with the word `T` or as a template struct with no `< >`.
pub(super) fn no_any(ty: &TypeName, why: &str) -> Error {
    let inner = innermost(ty);
    let message = if inner.name == ANY {
        format!("`{ANY}` is known only in a template, and {why}")
    } else {
        format!(
            "`{0}` with no `< >` is a `{0}` of `{ANY}`, which is known only in a template, and {why}. Write the type in full, like `{0}<{REAL}>`",
            inner.name
        )
    };
    Error::at(inner.pos, message)
}

impl<'a> Tables<'a> {
    /// A type as the source names it.
    pub(super) fn pattern(&self, ty: &TypeName) -> Result<Pattern, Error> {
        let plain = |pattern: Pattern| match &ty.of {
            Some(of) => Err(Error::at(
                of.pos,
                format!("`{}` is no template, so no `< >` stands behind it", ty.name),
            )),
            None => Ok(pattern),
        };
        match &ty.list {
            Some(List::Array(of)) => return Ok(Pattern::Array(Box::new(self.pattern(of)?))),
            Some(List::Dict(key, value)) => {
                let key = Box::new(self.pattern(key)?);
                return Ok(Pattern::Dict(key, Box::new(self.pattern(value)?)));
            }
            Some(List::Function(takes, gives)) => {
                if takes.is_empty() {
                    return Err(Error::at(
                        ty.pos,
                        "a function value takes a value, like `R -> R`",
                    ));
                }
                let mut taken = Vec::with_capacity(takes.len());
                for value in takes {
                    taken.push(self.pattern(value)?);
                }
                return Ok(Pattern::Function(taken, Box::new(self.pattern(gives)?)));
            }
            None => {}
        }
        if ty.library.is_none()
            && let Some(number) = number::named(&ty.name)
        {
            return plain(Pattern::Number(number));
        }
        if ty.library.is_none() && ty.name == BOOL {
            return plain(Pattern::Bool);
        }
        if ty.library.is_none() && ty.name == TEXT {
            return plain(Pattern::Text);
        }
        if ty.library.is_none() && ty.name == ANY {
            return plain(Pattern::Any);
        }
        if ty.library.is_none()
            && let Some(meta) = Meta::named(&ty.name)
        {
            return plain(Pattern::Meta(meta));
        }
        if ty.library.is_none() && ty.name == BUILDER {
            return Err(Error::at(
                ty.pos,
                format!(
                    "a `{BUILDER}` is made by the `builder` of a struct type, its type is never written"
                ),
            ));
        }
        match self.named(ty)? {
            Some(Named::Struct(index)) => plain(Pattern::Struct(index)),
            Some(Named::Handle(index)) => plain(Pattern::Handle(index)),
            Some(Named::Template(template)) => {
                let inner = match &ty.of {
                    Some(of) => self.pattern(of)?,
                    None if holds_nothing(self.struct_templates[template].source) => Pattern::Unit,
                    None => Pattern::Any,
                };
                Ok(Pattern::Of(template, Box::new(inner)))
            }
            None => Err(Error::at(ty.pos, format!("unknown type `{}`", ty.name))),
        }
    }

    /// The struct a written type names: the one of the library in front
    /// of the name, else what the bare name means for the code it stands
    /// in. None for a name no struct has.
    pub(super) fn named(&self, ty: &TypeName) -> Result<Option<Named>, Error> {
        self.named_at(ty.library.as_deref(), &ty.name, ty.pos)
    }

    /// The struct with this name where the name stands at `pos`, with
    /// `library` in front of it when there is one.
    pub(super) fn named_at(
        &self,
        library: Option<&str>,
        name: &str,
        pos: Pos,
    ) -> Result<Option<Named>, Error> {
        let viewer = pos.origin.unit();
        if let Some(library) = library {
            let at = self.library(viewer, library, pos)?;
            return Ok(self.struct_names.of(Unit::Library(at), name));
        }
        match self.struct_names.seen(self.world, viewer, name) {
            Seen::One(named) => Ok(Some(named)),
            Seen::None => Ok(None),
            Seen::Many(libraries) => Err(self.in_many(name, &libraries, pos)),
        }
    }

    /// The library with this name among the ones the code of `viewer`
    /// uses, by its place in the list.
    pub(super) fn library(&self, viewer: Unit, name: &str, pos: Pos) -> Result<usize, Error> {
        self.world
            .library(viewer, name)
            .ok_or_else(|| Error::at(pos, format!("unknown library `{name}`")))
    }

    /// The type a pattern is with `of` as its `T`. It makes the copy of
    /// each template struct in it that is not there yet. `pos` is where a
    /// type that goes too deep is told.
    pub(super) fn make(
        &mut self,
        pattern: &Pattern,
        of: Option<Type>,
        pos: Pos,
    ) -> Result<Type, Error> {
        Ok(match pattern {
            Pattern::Number(number) => *number,
            Pattern::Bool => Type::Bool,
            Pattern::Text => Type::Text,
            Pattern::Unit => Type::Unit,
            Pattern::Struct(index) => Type::Struct(*index),
            Pattern::Handle(index) => Type::Handle(*index),
            Pattern::Meta(meta) => Type::Meta(*meta),
            // A pattern with a `T` is made only for a copy, which has one.
            Pattern::Any => of.unwrap_or(Type::Unknown),
            Pattern::Of(template, inner) => {
                let inner = self.make(inner, of, pos)?;
                Type::Struct(self.struct_copy(*template, inner, pos)?)
            }
            Pattern::Array(inner) => {
                let inner = self.make(inner, of, pos)?;
                self.array_of(inner)
            }
            Pattern::Dict(key, value) => {
                let key = self.make(key, of, pos)?;
                let value = self.make(value, of, pos)?;
                let made = self.dict_of(key, value);
                self.keys_fit(made, pos)?;
                made
            }
            Pattern::Function(takes, gives) => {
                let mut taken = Vec::with_capacity(takes.len());
                for value in takes {
                    taken.push(self.make(value, of, pos)?);
                }
                let gives = self.make(gives, of, pos)?;
                self.function_of(taken, gives)
            }
        })
    }

    /// The copy of a template struct for `of` as its `T`, by its place in
    /// the list of structs.
    pub(super) fn struct_copy(
        &mut self,
        template: usize,
        of: Type,
        pos: Pos,
    ) -> Result<usize, Error> {
        if let Some(&index) = self.struct_copies.get(&(template, of)) {
            return Ok(index);
        }
        let source = self.struct_templates[template].source;
        if self.depth(of) >= DEEPEST {
            return Err(Error::at(
                pos,
                format!(
                    "this needs a `{}` with more than {DEEPEST} templates inside each other. A template that uses itself with a bigger type each time never ends",
                    source.name
                ),
            ));
        }
        // With no `T` known the copy stands for every one of them.
        let label = if matches!(of, Type::Unknown | Type::Unit) {
            source.name.clone()
        } else if self.is_option(template) {
            format!("{}?", self.type_name(of))
        } else {
            format!("{}<{}>", source.name, self.type_name(of))
        };
        // The copy is listed in front of its fields: one of them can name
        // the copy itself, like an array of it.
        let index = self.structs.len();
        self.structs.push(Struct {
            name: source.name.clone(),
            fields: Vec::new(),
            cases: Vec::new(),
            unit: source.pos.origin.unit(),
            of: Some(of),
            text: None,
        });
        self.labels.push(label);
        self.copied.push(Some((template, of)));
        self.struct_copies.insert((template, of), index);
        let patterns = self.struct_templates[template].fields.clone();
        let mut fields = Vec::with_capacity(patterns.len());
        for (field, pattern) in source.fields.iter().zip(&patterns) {
            fields.push(Field {
                name: field.name.clone(),
                ty: self.make(pattern, Some(of), pos)?,
            });
        }
        let case_patterns = self.struct_templates[template].cases.clone();
        let mut cases = Vec::with_capacity(case_patterns.len());
        for (case, patterns) in source.cases.iter().zip(&case_patterns) {
            let mut data = Vec::with_capacity(patterns.len());
            for pattern in patterns {
                // A case of the copy whose `T` is no value holds nothing
                // there, like the `Ok` of a bare `Result`.
                let ty = self.make(pattern, Some(of), pos)?;
                if ty != Type::Unit {
                    data.push(ty);
                }
            }
            cases.push(Case {
                name: case.name.clone(),
                data,
            });
        }
        let made = &mut self.structs[index];
        made.fields = fields;
        made.cases = cases;
        // A key that holds the copy was read while the copy had no fields.
        let made = &self.structs[index];
        let held = made.fields.iter().map(|field| field.ty);
        let types: Vec<Type> = held
            .chain(made.cases.iter().flat_map(|case| case.data.iter().copied()))
            .collect();
        for ty in types {
            self.keys_fit(ty, pos)?;
        }
        Ok(index)
    }

    /// How many template structs stand inside each other in a type.
    fn depth(&self, ty: Type) -> usize {
        match ty {
            Type::Struct(index) => match self.copied[index] {
                Some((_, of)) => 1 + self.depth(of),
                None => 0,
            },
            Type::Array(at) => self.depth(self.element(at)),
            Type::Dict(at) => {
                let (key, value) = self.entry(at);
                self.depth(key).max(self.depth(value))
            }
            Type::Function(at) => {
                let (takes, gives) = self.callable(at);
                let deepest = takes.into_iter().map(|ty| self.depth(ty)).max();
                deepest.unwrap_or(0).max(self.depth(gives))
            }
            Type::Real
            | Type::Float32
            | Type::Whole(_)
            | Type::Bool
            | Type::Text
            | Type::Handle(_)
            | Type::Unit
            | Type::Unknown
            | Type::Open(_)
            | Type::Meta(_) => 0,
        }
    }

    /// The template struct is the `Option` of the standard library, which
    /// a type like `R?` names.
    pub(super) fn is_option(&self, template: usize) -> bool {
        let source = self.struct_templates[template].source;
        source.name == OPTION && source.pos.origin.unit() == Unit::Std
    }

    /// The template struct is the `Result` of the standard library.
    pub(super) fn is_result(&self, template: usize) -> bool {
        let source = self.struct_templates[template].source;
        source.name == RESULT && source.pos.origin.unit() == Unit::Std
    }

    /// The whole type is known. It is not while the checker has not found
    /// it yet, and in the try of a template, where `T` has no type.
    pub(super) fn settled(&self, ty: Type) -> bool {
        match ty {
            Type::Unknown | Type::Open(_) => false,
            Type::Struct(index) => match self.copied[index] {
                Some((_, of)) => self.settled(of),
                None => true,
            },
            Type::Array(at) => self.settled(self.element(at)),
            Type::Dict(at) => {
                let (key, value) = self.entry(at);
                self.settled(key) && self.settled(value)
            }
            Type::Function(at) => {
                let (takes, gives) = self.callable(at);
                takes.into_iter().all(|ty| self.settled(ty)) && self.settled(gives)
            }
            Type::Real
            | Type::Float32
            | Type::Whole(_)
            | Type::Bool
            | Type::Text
            | Type::Handle(_)
            | Type::Unit
            | Type::Meta(_) => true,
        }
    }

    /// 2 types are the same, as far as both are known. A type that is not
    /// known yet passes, the pass that knows it checks it.
    pub(super) fn same(&self, one: Type, other: Type) -> bool {
        one == other || !self.settled(one) || !self.settled(other)
    }

    /// A value of the type `ty` can stand where the pattern is written.
    /// `of` is the `T` of the call as far as the values before told it,
    /// and a `T` in the pattern that has no type yet takes this one.
    pub(super) fn fits(&self, pattern: &Pattern, ty: Type, of: &mut Option<Type>) -> bool {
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
            // `T` is a value, so a bare `Result` is no `Result<T>`: its
            // `Ok` holds nothing a `Ok(x)` could name.
            Pattern::Any if ty == Type::Unit => false,
            Pattern::Any => match *of {
                Some(known) => known == ty,
                None => {
                    *of = Some(ty);
                    true
                }
            },
            Pattern::Of(template, inner) => {
                let Type::Struct(index) = ty else {
                    return false;
                };
                match self.copied[index] {
                    Some((made, arg)) if made == *template => self.fits(inner, arg, of),
                    _ => false,
                }
            }
            Pattern::Array(inner) => match ty {
                Type::Array(at) => self.fits(inner, self.element(at), of),
                _ => false,
            },
            Pattern::Dict(key, value) => match ty {
                Type::Dict(at) => {
                    let (key_type, value_type) = self.entry(at);
                    self.fits(key, key_type, of) && self.fits(value, value_type, of)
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
                        .all(|(pattern, ty)| self.fits(pattern, ty, of))
                    && self.fits(gives, given, of)
            }
        }
    }

    /// A pattern as a message names a value of it, like ``a `Pair<R>` ``.
    /// `of` is the `T` of the call, when it is known.
    pub(super) fn wanted(&self, pattern: &Pattern, of: Option<Type>) -> String {
        match pattern {
            Pattern::Number(number) => number::a(&self.type_name(*number)),
            other => format!("a `{}`", self.shown(other, of)),
        }
    }

    fn shown(&self, pattern: &Pattern, of: Option<Type>) -> String {
        match pattern {
            Pattern::Number(number) => self.type_name(*number),
            Pattern::Bool => BOOL.to_string(),
            Pattern::Text => TEXT.to_string(),
            Pattern::Unit => "no value".to_string(),
            Pattern::Any => of.map_or_else(|| ANY.to_string(), |of| self.type_name(of)),
            Pattern::Struct(index) => self.labels[*index].clone(),
            Pattern::Handle(index) => self.handles[*index].name.clone(),
            Pattern::Meta(meta) => meta.name().to_string(),
            Pattern::Of(template, inner) => {
                let source = self.struct_templates[*template].source;
                let name = &source.name;
                match (&**inner, of) {
                    (Pattern::Unit, _) => name.clone(),
                    (Pattern::Any, None) if !holds_nothing(source) => name.clone(),
                    _ if self.is_option(*template) => format!("{}?", self.shown(inner, of)),
                    _ => format!("{name}<{}>", self.shown(inner, of)),
                }
            }
            Pattern::Array(inner) => format!("[{}]", self.shown(inner, of)),
            Pattern::Dict(key, value) => {
                format!("[{}: {}]", self.shown(key, of), self.shown(value, of))
            }
            Pattern::Function(takes, gives) => {
                let taken: Vec<String> = takes.iter().map(|ty| self.shown(ty, of)).collect();
                let one =
                    matches!(takes.as_slice(), [only] if !matches!(only, Pattern::Function(..)));
                function_type(&taken, one, &self.shown(gives, of))
            }
        }
    }

    /// What the bare name of a function that is no method means for the
    /// code of `viewer`.
    pub(super) fn function(&self, viewer: Unit, name: &str) -> Seen<Callee> {
        self.functions.seen(self.world, viewer, name)
    }

    /// The method with this name of the struct at `owner` of the list.
    pub(super) fn method(&self, owner: usize, name: &str) -> Option<Callee> {
        if let Some(&function) = self.methods.get(&(owner, name)) {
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

    /// How many values a call gives it.
    pub(super) fn takes(&self, callee: Callee) -> usize {
        match callee {
            Callee::Function(function) => self.signatures[function].params.len(),
            Callee::Template(template) => self.templates[template].params.len(),
        }
    }

    pub(super) fn name_of(&self, callee: Callee) -> &'a str {
        match callee {
            Callee::Function(function) => self.signatures[function].name,
            Callee::Template(template) => &self.templates[template].source.name,
        }
    }

    /// The templates that say what a sign does with a value of the type
    /// `left` in front of it and one of `right` behind it. `right` is None
    /// for the minus in front of a value.
    pub(super) fn signs(&self, op: BinaryOp, left: Type, right: Option<Type>) -> Vec<usize> {
        let fits = |at: &usize| {
            let found = &self.templates[*at];
            let mut of = None;
            found.source.name == op.sign()
                && found.params.len() == usize::from(right.is_some())
                && found
                    .owner
                    .as_ref()
                    .is_some_and(|owner| self.fits(owner, left, &mut of))
                && found
                    .params
                    .iter()
                    .zip(right)
                    .all(|(pattern, right)| self.fits(pattern, right, &mut of))
        };
        self.sign_templates.iter().copied().filter(fits).collect()
    }

    /// The head of the copy of a template for `of` as its `T`, and the
    /// values of reflection of the set `knowns`.
    pub(super) fn copy(
        &mut self,
        template: usize,
        of: Type,
        knowns: usize,
        asked: Pos,
    ) -> Result<Signature<'a>, Error> {
        let found = self.templates[template].clone();
        self.signature(&found, Some(CopyOf { of, asked, knowns }))
    }

    /// Makes the copy a body asked for. False when it is there already.
    pub(super) fn grant(&mut self, want: Want) -> Result<bool, Error> {
        match want {
            Want::Struct { template, of, pos } => {
                if self.struct_copies.contains_key(&(template, of)) {
                    return Ok(false);
                }
                self.struct_copy(template, of, pos)?;
            }
            Want::Function {
                template,
                of,
                knowns,
                asked,
            } => {
                if self.function_copies.contains_key(&(template, of, knowns)) {
                    return Ok(false);
                }
                let signature = self.copy(template, of, knowns, asked)?;
                self.function_copies
                    .insert((template, of, knowns), self.signatures.len());
                self.signatures.push(signature);
                self.sources.push(self.templates[template].source);
            }
            Want::Builder { made, pos } => return self.grant_builder(made, pos),
        }
        Ok(true)
    }

    /// The copy of the template at `template` for `of` as its `T`, when it
    /// is made.
    pub(super) fn copy_made(&self, template: usize, of: Type) -> Option<usize> {
        self.function_copies.get(&(template, of, 0)).copied()
    }

    /// A type as a part of a name in the object file. A symbol holds no
    /// `<`, so `Pair<R>` is `Pair..R` there, which no name of a program is.
    /// The struct of a library has the library in front of it, like
    /// `geo.Point`, so 2 libraries can have a struct of the same name.
    pub(super) fn symbol_name(&self, ty: Type) -> String {
        let index = match ty {
            Type::Struct(index) => index,
            // A symbol holds no `[`, so `[R]` is `Array..R` there.
            Type::Array(at) => return format!("Array..{}", self.symbol_name(self.element(at))),
            Type::Dict(at) => {
                let (key, value) = self.entry(at);
                return format!(
                    "Dict..{}..{}",
                    self.symbol_name(key),
                    self.symbol_name(value)
                );
            }
            // The count of the values it takes says where each type ends.
            Type::Function(at) => {
                let (takes, gives) = self.callable(at);
                let mut name = format!("Fn{}", takes.len());
                for ty in takes.into_iter().chain([gives]) {
                    name.push_str("..");
                    name.push_str(&self.symbol_name(ty));
                }
                return name;
            }
            Type::Unit => return "Unit".to_string(),
            Type::Meta(meta) => return meta.name().to_string(),
            Type::Handle(at) => {
                let handle = &self.handles[at];
                return match self.world.prefix(handle.unit) {
                    Some(library) => format!("{library}.{}", handle.name),
                    None => handle.name.clone(),
                };
            }
            Type::Real
            | Type::Float32
            | Type::Whole(_)
            | Type::Bool
            | Type::Text
            | Type::Unknown
            | Type::Open(_) => return self.type_name(ty),
        };
        if let Some(made) = self.built.get(&index) {
            let owner = self.symbol_name(Type::Struct(made.owner));
            return match made.case {
                None => format!("{BUILDER}..{owner}"),
                Some(case) => format!(
                    "{BUILDER}..{owner}..{}",
                    self.structs[made.owner].cases[case].name
                ),
            };
        }
        let name = &self.structs[index].name;
        let bare = match self.copied[index] {
            Some((_, of)) => format!("{name}..{}", self.symbol_name(of)),
            None => name.clone(),
        };
        match self.world.prefix(self.structs[index].unit) {
            Some(library) => format!("{library}.{bare}"),
            None => bare,
        }
    }
}

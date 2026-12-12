//! Templates. A struct or a function that names `T`, or that declares its
//! type names in `< >`, works for every type. Each set of types it is used
//! with gives 1 copy of it: a struct or a function with those types in the
//! places of its type names. A copy is checked and compiled like any other
//! code, so a template costs nothing when the program runs.

mod fits;
mod generics;
mod symbols;
mod told;

pub(super) use self::{
    generics::{Generics, Grows},
    told::Told,
};
use super::{Signature, Tables, builder::Made, names::Seen};
use crate::{
    ast::{
        self, ANY, BOOL, BinaryOp, DROP, HEAP, List, OPTION, REAL, RESULT, TEXT, TypeName, VOID,
        WEAK,
    },
    error::{Error, Pos, Unit},
    meta::{BUILDER, Meta},
    number,
    typed::{Case, Field, Struct, Type},
};

/// How many template structs can stand inside each other in 1 type, like
/// the 2 of `Pair<Pair<R>>`. A template that uses itself with a bigger type
/// each time would never end, this stops it.
const DEEPEST: usize = 8;

/// A type as a head writes it, where a type name stands for the type each
/// use has.
#[derive(Clone, PartialEq, Eq)]
pub(super) enum Pattern {
    /// A number type, like `R` or `U8`.
    Number(Type),
    Bool,
    Text,
    /// No value, the `T` of a bare `Result`.
    Unit,
    /// A type name of the template, by its place among them: `T`, a
    /// declared one like the `Value` of `Table<Key, Value>`, or a type of a
    /// template struct that a head writes with no `< >`.
    Param(usize),
    /// A struct that is no template, by its place in the list of structs.
    Struct(usize),
    Handle(usize),
    /// A template struct, by its place in the list of them, with its types:
    /// `Pair<R>`, or `Pair<T>`, which a bare `Pair` means too.
    Of(usize, Vec<Pattern>),
    /// An array of the type, like `[T]`.
    Array(Box<Pattern>),
    /// A heap of the type, like `Heap<T>`.
    Heap(Box<Pattern>),
    /// A `Weak` to a heap of the type, like `Weak<T>`.
    Weak(Box<Pattern>),
    /// A dictionary from the first type to the second one.
    Dict(Box<Pattern>, Box<Pattern>),
    /// A function that takes values of the first types and gives one of
    /// the second, like `T -> Bool`.
    Function(Vec<Pattern>, Box<Pattern>),
    /// A type of reflection, like `Field`.
    Meta(Meta),
    /// The builder of the struct of the type, like `Builder<Point>`, or of
    /// its case with this name, like `Builder<Move.Turn>`.
    Builder(Box<Pattern>, Option<String>),
}

impl Pattern {
    /// A type name stands somewhere in the type.
    pub(super) fn any(&self) -> bool {
        match self {
            Self::Param(_) => true,
            Self::Of(_, args) => args.iter().any(Self::any),
            Self::Array(inner) | Self::Heap(inner) | Self::Weak(inner) => inner.any(),
            Self::Dict(key, value) => key.any() || value.any(),
            Self::Function(takes, gives) => takes.iter().any(Self::any) || gives.any(),
            Self::Builder(inner, _) => inner.any(),
            Self::Number(_)
            | Self::Bool
            | Self::Text
            | Self::Unit
            | Self::Struct(_)
            | Self::Handle(_)
            | Self::Meta(_) => false,
        }
    }

    /// The type name at `at` stands somewhere in the type.
    pub(super) fn holds(&self, at: usize) -> bool {
        match self {
            Self::Param(param) => *param == at,
            Self::Of(_, args) => args.iter().any(|arg| arg.holds(at)),
            Self::Array(inner) | Self::Heap(inner) | Self::Weak(inner) => inner.holds(at),
            Self::Dict(key, value) => key.holds(at) || value.holds(at),
            Self::Function(takes, gives) => takes.iter().any(|ty| ty.holds(at)) || gives.holds(at),
            Self::Builder(inner, _) => inner.holds(at),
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
            Self::Of(_, args) => args.iter().find_map(Self::meta),
            Self::Array(inner) | Self::Heap(inner) | Self::Weak(inner) => inner.meta(),
            Self::Dict(key, value) => key.meta().or_else(|| value.meta()),
            Self::Function(takes, gives) => takes.iter().find_map(Self::meta).or(gives.meta()),
            Self::Builder(inner, _) => inner.meta(),
            Self::Number(_)
            | Self::Bool
            | Self::Text
            | Self::Unit
            | Self::Param(_)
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
    /// `Heap` and `Weak`, the built in types of `std/heap.math`.
    Heap,
    Weak,
}

pub(super) struct StructTemplate<'a> {
    pub(super) source: &'a ast::Struct,
    /// Its type names: the ones it declares in `< >`, else `T`.
    pub(super) names: Vec<&'a str>,
    /// The type of each field, in the order of the source.
    pub(super) fields: Vec<Pattern>,
    /// The types of the values of each case of an enum, in the order of
    /// the source.
    pub(super) cases: Vec<Vec<Pattern>>,
}

impl<'a> StructTemplate<'a> {
    /// Its type names as a head or a body sees them.
    pub(super) fn names(&self) -> Vec<Option<&'a str>> {
        self.names.iter().copied().map(Some).collect()
    }
}

/// A function that names `T` in what it takes, or that declares its type
/// names, or a method of a template struct.
#[derive(Clone)]
pub(super) struct Template<'a> {
    pub(super) source: &'a ast::Function,
    /// The type names its head and its body can use.
    pub(super) generics: Generics<'a>,
    /// The type of a method.
    pub(super) owner: Option<Pattern>,
    /// Without the `self` of a method.
    pub(super) params: Vec<Pattern>,
    /// The type behind a `->`.
    pub(super) written: Option<Pattern>,
}

impl Template<'_> {
    /// The values of a call can tell the type of the type name at `at`: it
    /// stands in the type of the method or in what the function takes.
    pub(super) fn told_by_values(&self, at: usize) -> bool {
        self.owner.as_ref().is_some_and(|owner| owner.holds(at))
            || self.params.iter().any(|param| param.holds(at))
    }

    /// The function has a copy for each use: it has a type name, or takes
    /// a value of reflection.
    pub(super) fn generic(&self) -> bool {
        !self.generics.names.is_empty() || self.by_value()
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
    /// The template, by its place in the list of them.
    pub(super) template: usize,
    /// The key of the types of its type names. It is `Type::Unknown` in
    /// the copy that only tries the body of a template.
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

/// The error for a `T` where no template is around it. `ty` is the type
/// that names it, with the word `T` or as a template struct with no `< >`.
pub(super) fn no_any(ty: &TypeName, why: &str) -> Error {
    let message = if ty.name == ANY {
        format!("`{ANY}` is known only in a template, and {why}")
    } else {
        format!(
            "`{0}` with no `< >` is a `{0}` of `{ANY}`, which is known only in a template, and {why}. Write the type in full, like `{0}<{REAL}>`",
            ty.name
        )
    };
    Error::at(ty.pos, message)
}

impl<'a> Tables<'a> {
    /// A type as the source names it. `generics` are the type names the
    /// code it stands in can use, and a head can add to them.
    pub(super) fn pattern(
        &self,
        ty: &TypeName,
        generics: &mut Generics<'a>,
    ) -> Result<Pattern, Error> {
        let plain = |pattern: Pattern| match ty.args.first() {
            Some(first) => Err(Error::at(
                first.pos,
                format!("`{}` is no template, so no `< >` stands behind it", ty.name),
            )),
            None => Ok(pattern),
        };
        match &ty.list {
            Some(List::Array(of)) => {
                return Ok(Pattern::Array(Box::new(self.pattern(of, generics)?)));
            }
            Some(List::Dict(key, value)) => {
                let key = Box::new(self.pattern(key, generics)?);
                return Ok(Pattern::Dict(key, Box::new(self.pattern(value, generics)?)));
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
                    taken.push(self.pattern(value, generics)?);
                }
                let gives = Box::new(self.pattern(gives, generics)?);
                return Ok(Pattern::Function(taken, gives));
            }
            None => {}
        }
        if ty.library.is_none() {
            if let Some(at) = generics.find(&ty.name) {
                return plain(Pattern::Param(at));
            }
            if ty.name == ANY {
                return plain(generics.any(ty)?);
            }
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
        if ty.library.is_none() && ty.name == VOID {
            return plain(Pattern::Unit);
        }
        if ty.library.is_none() && (ty.name == HEAP || ty.name == WEAK) {
            let [inner] = ty.args.as_slice() else {
                return Err(Error::at(
                    ty.pos,
                    format!("`{0}` holds 1 type in `< >`, like `{0}<Node>`", ty.name),
                ));
            };
            let inner = Box::new(self.pattern(inner, generics)?);
            return Ok(if ty.name == HEAP {
                Pattern::Heap(inner)
            } else {
                Pattern::Weak(inner)
            });
        }
        if ty.library.is_none()
            && let Some(meta) = Meta::named(&ty.name)
        {
            return plain(Pattern::Meta(meta));
        }
        if ty.library.is_none() && ty.name == BUILDER {
            let [made] = ty.args.as_slice() else {
                return Err(Error::at(
                    ty.pos,
                    format!(
                        "a `{BUILDER}` holds the type it builds in `< >`, like `{BUILDER}<Point>` or `{BUILDER}<Move.Turn>`"
                    ),
                ));
            };
            // A case stands behind its enum, like `Move.Turn`.
            let (owner, case) = match made.name.split_once('.') {
                Some((owner, case)) => (owner.to_string(), Some(case.to_string())),
                None => (made.name.clone(), None),
            };
            let owner = TypeName {
                name: owner,
                ..made.clone()
            };
            let inner = self.pattern(&owner, generics)?;
            if !matches!(
                inner,
                Pattern::Struct(_) | Pattern::Of(..) | Pattern::Param(_)
            ) {
                return Err(Error::at(
                    made.pos,
                    format!("a `{BUILDER}` builds a struct or a case of an enum"),
                ));
            }
            return Ok(Pattern::Builder(Box::new(inner), case));
        }
        match self.named(ty)? {
            Some(Named::Struct(index)) => plain(Pattern::Struct(index)),
            Some(Named::Handle(index)) => plain(Pattern::Handle(index)),
            Some(Named::Template(template)) => {
                let found = &self.struct_templates[template];
                let count = found.names.len();
                let args = if !ty.args.is_empty() {
                    if ty.args.len() != count {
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
                Ok(Pattern::Of(template, args))
            }
            None => Err(Error::at(ty.pos, format!("unknown type `{}`", ty.name))),
        }
    }

    /// The error for a `< >` that gives a template struct another count of
    /// types than it has type names.
    fn wrong_types(&self, template: usize, given: usize, pos: Pos) -> Error {
        let found = &self.struct_templates[template];
        let names: Vec<String> = found.names.iter().map(|name| format!("`{name}`")).collect();
        let what = if found.names.len() == 1 {
            "type"
        } else {
            "types"
        };
        Error::at(
            pos,
            format!(
                "`{}` has {} {what}, {}, but this `< >` gives {given}",
                found.source.name,
                found.names.len(),
                names.join(" and ")
            ),
        )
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

    /// The type a pattern is with the types `told` gives its type names.
    /// It makes the copy of each template struct in it that is not there
    /// yet. `pos` is where a type that goes too deep is told.
    pub(super) fn make(&mut self, pattern: &Pattern, told: &Told, pos: Pos) -> Result<Type, Error> {
        Ok(match pattern {
            Pattern::Number(number) => *number,
            Pattern::Bool => Type::Bool,
            Pattern::Text => Type::Text,
            Pattern::Unit => Type::Unit,
            Pattern::Struct(index) => Type::Struct(*index),
            Pattern::Handle(index) => Type::Handle(*index),
            Pattern::Meta(meta) => Type::Meta(*meta),
            // A pattern with a type name is made only for a copy, which
            // has its type.
            Pattern::Param(at) => told.get(*at).unwrap_or(Type::Unknown),
            Pattern::Of(template, args) => {
                let mut inner = self.struct_told(*template);
                for (at, arg) in args.iter().enumerate() {
                    let ty = self.make(arg, told, pos)?;
                    inner.set(at, ty);
                }
                let of = self.key(&inner).unwrap_or(Type::Unknown);
                Type::Struct(self.struct_copy(*template, of, pos)?)
            }
            Pattern::Array(inner) => {
                let inner = self.make(inner, told, pos)?;
                self.array_of(inner)
            }
            Pattern::Heap(inner) => {
                let inner = self.make(inner, told, pos)?;
                self.heap_of(inner)
            }
            Pattern::Weak(inner) => {
                let inner = self.make(inner, told, pos)?;
                self.weak_of(inner)
            }
            Pattern::Builder(inner, case) => {
                let Type::Struct(owner) = self.make(inner, told, pos)? else {
                    return Ok(Type::Unknown);
                };
                let made = self.made_of(owner, case.as_deref(), pos)?;
                self.grant_builder(made, pos)?;
                Type::Struct(self.builders[&made])
            }
            Pattern::Dict(key, value) => {
                let key = self.make(key, told, pos)?;
                let value = self.make(value, told, pos)?;
                let made = self.dict_of(key, value);
                self.keys_fit(made, pos)?;
                made
            }
            Pattern::Function(takes, gives) => {
                let mut taken = Vec::with_capacity(takes.len());
                for value in takes {
                    taken.push(self.make(value, told, pos)?);
                }
                let gives = self.make(gives, told, pos)?;
                self.function_of(taken, gives)
            }
        })
    }

    /// The copy of a template struct for the key `of` of its types, by its
    /// place in the list of structs.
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
        // With no type known the copy stands for every one of them.
        let label = if matches!(of, Type::Unknown | Type::Unit) {
            source.name.clone()
        } else if self.is_option(template) {
            format!("{}?", self.type_name(of))
        } else {
            format!("{}<{}>", source.name, self.type_name(of))
        };
        // The copy is listed in front of its fields: one of them can name
        // the copy itself, like an array of it.
        let told = self.told(&self.struct_templates[template].names(), of);
        let index = self.structs.len();
        self.structs.push(Struct {
            name: source.name.clone(),
            fields: Vec::new(),
            cases: Vec::new(),
            unit: source.pos.origin.unit(),
            of: told.types(),
            text: None,
            live: self
                .method_templates
                .contains_key(&(Owner::Template(template), DROP)),
            drop: None,
            copy: None,
            parent: None,
        });
        self.labels.push(label);
        self.copied.push(Some((template, of)));
        self.struct_copies.insert((template, of), index);
        let patterns = self.struct_templates[template].fields.clone();
        let mut fields = Vec::with_capacity(patterns.len());
        for (field, pattern) in source.fields.iter().zip(&patterns) {
            fields.push(Field {
                name: field.name.clone(),
                ty: self.make(pattern, &told, pos)?,
            });
        }
        let case_patterns = self.struct_templates[template].cases.clone();
        let mut cases = Vec::with_capacity(case_patterns.len());
        for (case, patterns) in source.cases.iter().zip(&case_patterns) {
            let mut data = Vec::with_capacity(patterns.len());
            for pattern in patterns {
                // A case of the copy whose `T` is no value holds nothing
                // there, like the `Ok` of a bare `Result`.
                let ty = self.make(pattern, &told, pos)?;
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
            Type::Args(at) => {
                let types = self.args_at(at);
                types
                    .into_iter()
                    .map(|ty| self.depth(ty))
                    .max()
                    .unwrap_or(0)
            }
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
            Type::Heap(at) | Type::Weak(at) => self.depth(self.heap_value(at)),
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
    /// it yet, and in the try of a template, where a type name has no type.
    pub(super) fn settled(&self, ty: Type) -> bool {
        match ty {
            Type::Unknown | Type::Open(_) => false,
            Type::Struct(index) => match self.copied[index] {
                Some((_, of)) => self.settled(of),
                None => true,
            },
            Type::Args(at) => self.args_at(at).into_iter().all(|ty| self.settled(ty)),
            Type::Array(at) => self.settled(self.element(at)),
            Type::Dict(at) => {
                let (key, value) = self.entry(at);
                self.settled(key) && self.settled(value)
            }
            Type::Function(at) => {
                let (takes, gives) = self.callable(at);
                takes.into_iter().all(|ty| self.settled(ty)) && self.settled(gives)
            }
            Type::Heap(at) | Type::Weak(at) => self.settled(self.heap_value(at)),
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

    /// What the bare name of a function that is no method means for the
    /// code of `viewer`.
    pub(super) fn function(&self, viewer: Unit, name: &str) -> Seen<Callee> {
        self.functions.seen(self.world, viewer, name)
    }

    /// The method with this name of the struct at `owner` of the list,
    /// its own or one it takes from a parent.
    pub(super) fn method(&self, owner: usize, name: &str) -> Option<Callee> {
        self.method_of(owner, name).map(|(found, _)| found)
    }

    /// The method with this name that the struct at `owner` defines.
    pub(super) fn own_method(&self, owner: usize, name: &str) -> Option<Callee> {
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
            let mut told = Told::new(&found.generics.names);
            found.source.name == op.sign()
                && found.params.len() == usize::from(right.is_some())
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
        self.sign_templates.iter().copied().filter(fits).collect()
    }

    /// The head of the copy of a template for the key `of` of its types,
    /// and the values of reflection of the set `knowns`.
    pub(super) fn copy(
        &mut self,
        template: usize,
        of: Type,
        knowns: usize,
        asked: Pos,
    ) -> Result<Signature<'a>, Error> {
        let found = self.templates[template].clone();
        let copy = CopyOf {
            template,
            of,
            asked,
            knowns,
        };
        self.signature(&found, Some(copy))
    }

    /// The types the copy `copy` gives to the type names of its template.
    /// No type names for a function that is no copy.
    pub(super) fn told_of(&self, copy: Option<CopyOf>) -> Told<'a> {
        match copy {
            Some(copy) => self.told(&self.templates[copy.template].generics.names, copy.of),
            None => Told::default(),
        }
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

    /// The copy of the template at `template` for the key `of`, when it is
    /// made.
    pub(super) fn copy_made(&self, template: usize, of: Type) -> Option<usize> {
        self.function_copies.get(&(template, of, 0)).copied()
    }
}

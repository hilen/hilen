//! What a text can name: what its own index holds, then what the files of
//! the standard library hold.

use std::{iter::once, ops::Range};

use super::{
    index::{
        Case, Constant, Dot, Field, Function, Index, Local, LocalKind, Struct, Symbol, Ty, declared,
    },
    shelf::{Book, Part},
};
use crate::{
    ast::{BOOL, BinaryOp, RESULT, TEXT, TIME},
    check::{PRINT, RANDOM, SEED},
    number::name_of,
    typed::{FileOp, Gives, TimeOp},
};

/// How deep a struct is looked into for a `T`. A struct of code that is
/// still typed can hold itself, and the look would never end.
const DEEPEST: usize = 8;

/// The head of `print` as a line of code. It takes a number or a struct,
/// so its 1 value is a `T`.
const PRINT_HEADER: &str = "print T";
/// The heads of `random` and `seed` as lines of code.
const RANDOM_HEADER: &str = "random -> R";
const SEED_HEADER: &str = "seed Z";
/// The words of the language a body can hold.
const WORDS: [&str; 15] = [
    "if", "else", "while", "for", "break", "continue", "return", "true", "false", "and", "or",
    "not", "xor", "shl", "shr",
];
const SELF: &str = "self";
/// The names of the number types, the ones of math first.
const NUMBERS: [&str; 15] = [
    "R", "Z", "N", "F32", "F64", "I8", "I16", "I32", "I64", "I128", "U8", "U16", "U32", "U64",
    "U128",
];

/// The text a thing is defined in.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Home {
    /// The text of the index.
    Here,
    /// A file of the standard library, by its place in the list of them.
    Library(usize),
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum OfferKind {
    Function,
    Method,
    Struct,
    Field,
    Local,
    Keyword,
    Type,
    Constant,
    Enum,
    Case,
}

/// A name the list of completions offers.
#[derive(Debug, PartialEq, Eq)]
pub struct Offer {
    pub label: String,
    pub detail: String,
    pub kind: OfferKind,
}

#[derive(Clone, Copy)]
pub struct Known<'a> {
    pub index: &'a Index,
    pub library: &'a [Book],
    /// The library whose names alone count: the one in front of the dot
    /// of a long name, like `geo` in `geo.area`.
    only: Option<&'a str>,
}

impl<'a> Known<'a> {
    pub fn new(index: &'a Index, library: &'a [Book]) -> Self {
        Self {
            index,
            library,
            only: None,
        }
    }

    /// What the library with this name defines, and nothing else.
    pub fn within<'b>(self, library: &'b str) -> Known<'b>
    where
        'a: 'b,
    {
        Known {
            index: self.index,
            library: self.library,
            only: Some(library),
        }
    }

    /// The header of the library with this name, with its place among the
    /// texts around.
    pub fn header(self, library: &str) -> Option<(usize, &'a Book)> {
        let named = |book: &Book| matches!(&book.part, Part::Header(name) if name == library);
        self.library
            .iter()
            .enumerate()
            .find(|(_, book)| named(book))
    }

    /// The texts a name is looked up in, in the order the compiler takes
    /// them: the text itself, the other source files of its project, the
    /// standard library, then the headers of the libraries. With 1 library
    /// named, only its header.
    fn indexes(self) -> impl Iterator<Item = (Home, &'a Index)> {
        let takes = move |book: &Book, rank: usize| match (&book.part, self.only) {
            (Part::Header(name), Some(only)) => rank == 2 && name == only,
            (Part::Standard | Part::Source, Some(_)) => false,
            (Part::Source, None) => rank == 0,
            (Part::Standard, None) => rank == 1,
            (Part::Header(_), None) => rank == 2,
        };
        let books = move |rank: usize| {
            self.library
                .iter()
                .enumerate()
                .filter(move |(_, book)| takes(book, rank))
                .map(|(at, book)| (Home::Library(at), &book.index))
        };
        let here = self.only.is_none().then_some((Home::Here, self.index));
        here.into_iter()
            .chain(books(0))
            .chain(books(1))
            .chain(books(2))
    }

    /// Every text in the order a list of names shows them: the texts
    /// around, then the text itself.
    fn listed(self) -> impl Iterator<Item = (Home, &'a Index)> {
        let library = self
            .library
            .iter()
            .enumerate()
            .map(|(at, book)| (Home::Library(at), &book.index));
        library.chain(once((Home::Here, self.index)))
    }

    fn functions(self) -> impl Iterator<Item = (Home, &'a Function)> {
        self.indexes()
            .flat_map(|(home, index)| index.functions.iter().map(move |function| (home, function)))
    }

    /// The text a home is. `source` is the text of the index.
    fn text(self, home: Home, source: &'a str) -> &'a str {
        match home {
            Home::Here => source,
            Home::Library(at) => &self.library[at].text,
        }
    }

    pub fn structure(self, name: &str) -> Option<(Home, &'a Struct)> {
        self.indexes().find_map(|(home, index)| {
            let item = index.structs.iter().find(|item| item.name == name)?;
            Some((home, item))
        })
    }

    pub fn field(self, owner: &str, name: &str) -> Option<(Home, &'a Field)> {
        let (home, item) = self.structure(owner)?;
        let field = item.fields.iter().find(|field| field.name == name)?;
        Some((home, field))
    }

    /// A method of a struct by its name.
    pub fn method(self, owner: &str, name: &str) -> Option<(Home, &'a Function)> {
        self.functions()
            .find(|(_, function)| function.name == name && owned_by(function, owner))
    }

    /// A case of the enum `owner` by its name.
    pub fn case(self, owner: &str, name: &str) -> Option<(Home, &'a Case)> {
        let (home, item) = self.structure(owner)?;
        let case = item.cases.iter().find(|case| case.name == name)?;
        Some((home, case))
    }

    /// The enum that has a case of this name, the first one the compiler
    /// would look in.
    pub fn case_owner(self, name: &str) -> Option<&'a str> {
        self.indexes().find_map(|(_, index)| {
            let has = |item: &&Struct| item.cases.iter().any(|case| case.name == name);
            index
                .structs
                .iter()
                .find(has)
                .map(|item| item.name.as_str())
        })
    }

    /// The struct with this name is an enum: it has cases.
    pub fn is_enum(self, name: &str) -> bool {
        self.structure(name)
            .is_some_and(|(_, item)| !item.cases.is_empty())
    }

    /// The type of a value of a case of the enum `owner`. The values of a
    /// case of a template enum say what its `T` is. `values` are the types
    /// of the values in its `()`.
    pub fn case_type(self, owner: &str, name: &str, values: &[Option<Ty>]) -> Ty {
        let bare = Ty::Struct(owner.to_string());
        let Some((_, case)) = self.case(owner, name).filter(|_| self.template(owner)) else {
            return bare;
        };
        let mut of = None;
        for (pattern, value) in case.data.iter().zip(values) {
            if let (Some(pattern), Some(value)) = (pattern, value)
                && !self.fits(pattern, value, &mut of)
            {
                break;
            }
        }
        match of {
            Some(of) => Ty::Of(owner.to_string(), Box::new(of)),
            None => bare,
        }
    }

    /// The struct is a template: a field or a case of it names `T`, or
    /// holds a template struct with no `< >`.
    pub fn template(self, name: &str) -> bool {
        self.template_within(name, 0)
    }

    fn template_within(self, name: &str, depth: usize) -> bool {
        let Some((_, item)) = self.structure(name).filter(|_| depth < DEEPEST) else {
            return false;
        };
        let fields = item.fields.iter().map(|field| field.ty.as_ref());
        let cases = item
            .cases
            .iter()
            .flat_map(|case| case.data.iter().map(Option::as_ref));
        fields
            .chain(cases)
            .flatten()
            .any(|ty| self.names_any(ty, depth + 1))
    }

    /// `T` stands in the type: by its name, or as a template struct with
    /// no `< >`.
    fn names_any(self, ty: &Ty, depth: usize) -> bool {
        match ty {
            Ty::Any => true,
            Ty::Real | Ty::Float32 | Ty::Whole(_) | Ty::Open(_) | Ty::Bool | Ty::Text => false,
            Ty::Of(_, of) | Ty::Array(of) => self.names_any(of, depth),
            Ty::Dict(key, value) => self.names_any(key, depth) || self.names_any(value, depth),
            Ty::Function(takes, gives) => {
                takes.iter().any(|ty| self.names_any(ty, depth)) || self.names_any(gives, depth)
            }
            Ty::Struct(name) => self.template_within(name, depth),
        }
    }

    /// A value of the type `ty` can stand where `pattern` is written.
    /// `of` is the `T` of the call as far as the values before told it,
    /// and a `T` in the pattern that has no type yet takes this one.
    pub fn fits(self, pattern: &Ty, ty: &Ty, of: &mut Option<Ty>) -> bool {
        match (pattern, ty) {
            (Ty::Any, _) => match of {
                Some(known) => known == ty,
                None => {
                    *of = Some(ty.clone());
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
            // A template struct with no `< >` is the one of `T`.
            (Ty::Struct(name), Ty::Of(other, arg)) => {
                name == other && self.template(name) && self.fits(&Ty::Any, arg, of)
            }
            (Ty::Struct(name), Ty::Struct(other)) => {
                if name == other && self.template(name) && of.is_none() {
                    *of = Some(Ty::Any);
                }
                name == other
            }
            (Ty::Of(name, inner), Ty::Of(other, arg)) => name == other && self.fits(inner, arg, of),
            // The tokens did not tell the `T` of this value.
            (Ty::Of(name, _), Ty::Struct(other)) => name == other,
            (Ty::Array(inner), Ty::Array(element)) => self.fits(inner, element, of),
            (Ty::Dict(key, value), Ty::Dict(key_type, value_type)) => {
                self.fits(key, key_type, of) && self.fits(value, value_type, of)
            }
            (Ty::Function(takes, gives), Ty::Function(taken, given)) => {
                takes.len() == taken.len()
                    && takes
                        .iter()
                        .zip(taken)
                        .all(|(pattern, ty)| self.fits(pattern, ty, of))
                    && self.fits(gives, given, of)
            }
            _ => false,
        }
    }

    /// The type with `of` in the place of each `T`. With no `of` a
    /// template struct stays with no `< >`, and a bare `T` is not known.
    pub fn filled(self, ty: &Ty, of: Option<&Ty>) -> Option<Ty> {
        let bare = |name: &String| Ty::Struct(name.clone());
        match ty {
            Ty::Real | Ty::Float32 | Ty::Whole(_) | Ty::Open(_) => Some(ty.clone()),
            Ty::Bool => Some(Ty::Bool),
            Ty::Text => Some(Ty::Text),
            Ty::Any => of.cloned(),
            Ty::Of(name, inner) => Some(match self.filled(inner, of) {
                Some(inner) => Ty::Of(name.clone(), Box::new(inner)),
                None => bare(name),
            }),
            Ty::Struct(name) => Some(match of.filter(|_| self.template(name)) {
                Some(of) => Ty::Of(name.clone(), Box::new(of.clone())),
                None => bare(name),
            }),
            Ty::Array(inner) => Some(Ty::Array(Box::new(self.filled(inner, of)?))),
            Ty::Dict(key, value) => Some(Ty::Dict(
                Box::new(self.filled(key, of)?),
                Box::new(self.filled(value, of)?),
            )),
            Ty::Function(takes, gives) => {
                let taken: Option<Vec<Ty>> = takes.iter().map(|ty| self.filled(ty, of)).collect();
                Some(Ty::Function(taken?, Box::new(self.filled(gives, of)?)))
            }
        }
    }

    /// The type of a field of a value of the type `receiver`. The `T` of
    /// the field is the one of the value.
    pub fn field_type(self, field: &Ty, receiver: &Ty) -> Option<Ty> {
        let of = match receiver {
            Ty::Of(_, of) => Some(&**of),
            Ty::Struct(name) if self.template(name) => Some(&Ty::Any),
            Ty::Struct(_)
            | Ty::Real
            | Ty::Float32
            | Ty::Whole(_)
            | Ty::Open(_)
            | Ty::Bool
            | Ty::Text
            | Ty::Any
            | Ty::Array(_)
            | Ty::Dict(..)
            | Ty::Function(..) => None,
        };
        self.filled(field, of)
    }

    /// What a function gives for the types of 1 call. `receiver` is the
    /// type a method is called on, and `args` the types of the values.
    pub fn gives(
        self,
        function: &Function,
        receiver: Option<&Ty>,
        args: &[Option<Ty>],
    ) -> Option<Ty> {
        let mut of = None;
        let mut fit = true;
        if let (Some(owner), Some(receiver)) = (&function.owner, receiver) {
            fit = self.fits(owner, receiver, &mut of);
        }
        for (param, arg) in function.params().zip(args) {
            if let (true, Some(param), Some(arg)) = (fit, param, arg) {
                fit = self.fits(param, arg, &mut of);
            }
        }
        // A value of another type is a mistake the compiler tells. What
        // the values in front of it said still stands.
        self.filled(function.result.as_ref()?, of.as_ref())
    }

    /// The type of a struct value. The values of a template struct say
    /// what its `T` is. `values` are the fields the value names, each with
    /// the type of its value.
    pub fn valued(self, name: &str, values: &[(String, Option<Ty>)]) -> Ty {
        let bare = Ty::Struct(name.to_string());
        let Some((_, item)) = self.structure(name).filter(|_| self.template(name)) else {
            return bare;
        };
        let mut of = None;
        for (field, value) in values {
            let pattern = item.fields.iter().find(|known| known.name == *field);
            let pattern = pattern.and_then(|known| known.ty.as_ref());
            if let (Some(pattern), Some(value)) = (pattern, value)
                && !self.fits(pattern, value, &mut of)
            {
                break;
            }
        }
        match of {
            Some(of) => Ty::Of(name.to_string(), Box::new(of)),
            None => bare,
        }
    }

    /// What a sign gives with a value of `left` in front of it and one of
    /// `right` behind it. `right` is None for the minus in front of a
    /// value.
    pub fn sign(self, left: &Ty, op: BinaryOp, right: Option<&Ty>) -> Option<Ty> {
        let result = |function: &Function| {
            let mut of = None;
            let owner = function.owner.as_ref()?;
            if function.name != op.sign() || !self.fits(owner, left, &mut of) {
                return None;
            }
            let mut params = function.params();
            let fits = match (right, params.next()) {
                (None, None) => true,
                (Some(right), Some(Some(param))) => {
                    params.next().is_none() && self.fits(param, right, &mut of)
                }
                _ => false,
            };
            let gives = function.result.as_ref();
            fits.then(|| gives.and_then(|ty| self.filled(ty, of.as_ref())))
        };
        self.functions()
            .find_map(|(_, function)| result(function))
            .flatten()
    }

    /// A function that is no method.
    pub fn free(self, name: &str) -> Option<(Home, &'a Function)> {
        self.functions()
            .find(|(_, function)| function.owner.is_none() && function.name == name)
    }

    pub fn constant(self, name: &str) -> Option<(Home, &'a Constant)> {
        self.indexes().find_map(|(home, index)| {
            let constant = index.constants.iter().find(|item| item.name == name)?;
            Some((home, constant))
        })
    }

    /// Where a symbol is defined: the text, and the bytes of its name
    /// there. None for `print` and `R`, which are built in, and for a
    /// name no text defines.
    pub fn definition(self, symbol: &Symbol) -> Option<(Home, Range<usize>)> {
        let (home, range) = match symbol {
            Symbol::Function(name) => {
                let (home, function) = self.free(name)?;
                (home, &function.range)
            }
            Symbol::Type(Ty::Struct(name)) => {
                let (home, item) = self.structure(name)?;
                (home, &item.range)
            }
            // A type that is built in has no place in a source, and a
            // name is never a type with a `< >`.
            Symbol::Type(
                Ty::Real
                | Ty::Float32
                | Ty::Whole(_)
                | Ty::Open(_)
                | Ty::Bool
                | Ty::Text
                | Ty::Any
                | Ty::Of(..)
                | Ty::Array(_)
                | Ty::Dict(..)
                | Ty::Function(..),
            ) => {
                return None;
            }
            Symbol::Field { owner, name } => {
                let (home, field) = self.field(owner, name)?;
                (home, &field.range)
            }
            Symbol::Method { owner, name } => {
                let (home, function) = self.method(owner, name)?;
                (home, &function.range)
            }
            Symbol::Case { owner, name } => {
                let (home, case) = self.case(owner, name)?;
                (home, &case.range)
            }
            Symbol::Local { function, name } => {
                (Home::Here, &self.index.local(*function, name)?.range)
            }
            Symbol::Constant(name) => {
                let (home, constant) = self.constant(name)?;
                (home, &constant.range)
            }
            // The top of the header of the library.
            Symbol::Library(name) => {
                let (at, _) = self.header(name)?;
                return Some((Home::Library(at), 0..0));
            }
            Symbol::Of { library, symbol } => return self.within(library).definition(symbol),
        };
        Some((home, range.clone()))
    }

    /// The head of a function as a line of code. What the function gives
    /// stands behind a `->`, also when the source leaves that to the body.
    /// `source` is the text of the index.
    fn head(self, home: Home, function: &Function, source: &'a str) -> String {
        let written = &self.text(home, source)[function.header.clone()];
        match &function.result {
            Some(ty) if !function.written => format!("{written} -> {}", ty.written()),
            _ => written.to_string(),
        }
    }

    /// What a symbol is, as a line of code. `source` is the text of the
    /// index.
    pub fn describe(self, symbol: &Symbol, source: &'a str) -> Option<String> {
        let cut =
            |home: Home, bytes: &Range<usize>| self.text(home, source)[bytes.clone()].to_string();
        match symbol {
            Symbol::Function(name) if name == PRINT => Some(PRINT_HEADER.to_string()),
            Symbol::Function(name) if name == RANDOM => Some(RANDOM_HEADER.to_string()),
            Symbol::Function(name) if name == SEED => Some(SEED_HEADER.to_string()),
            Symbol::Function(name) => match (FileOp::named(name), TimeOp::named(name)) {
                (Some(op), _) => Some(file_header(op)),
                (None, Some(op)) => Some(time_header(op)),
                (None, None) => self
                    .free(name)
                    .map(|(home, function)| self.head(home, function, source)),
            },
            Symbol::Method { owner, name } => self
                .method(owner, name)
                .map(|(home, function)| self.head(home, function, source)),
            Symbol::Type(Ty::Struct(name)) => self
                .structure(name)
                .map(|(home, item)| cut(home, &item.whole)),
            Symbol::Type(ty) => Some(ty.written()),
            Symbol::Field { owner, name } => self
                .field(owner, name)
                .map(|(_, field)| declared(name, field.ty.as_ref())),
            Symbol::Case { owner, name } => self
                .case(owner, name)
                .map(|(_, case)| format!("{owner}.{}", case.describe())),
            Symbol::Local { function, name } => {
                self.index.local(*function, name).map(Local::describe)
            }
            Symbol::Constant(name) => self
                .constant(name)
                .map(|(home, constant)| cut(home, &constant.whole)),
            // The project file says what a library is, not a text here.
            Symbol::Library(_) => None,
            Symbol::Of { library, symbol } => self.within(library).describe(symbol, source),
        }
    }

    /// What a symbol is in plain words, for a symbol that no line of the
    /// source explains: a built in type.
    pub fn about(symbol: &Symbol) -> Option<&'static str> {
        match symbol {
            Symbol::Type(ty) => ty.about(),
            Symbol::Of { symbol, .. } => Self::about(symbol),
            Symbol::Function(_)
            | Symbol::Field { .. }
            | Symbol::Method { .. }
            | Symbol::Case { .. }
            | Symbol::Local { .. }
            | Symbol::Constant(_)
            | Symbol::Library(_) => None,
        }
    }

    /// The names that can stand at a byte. Behind a `.` these are the
    /// fields and the methods of the struct in front of it. Anywhere else:
    /// the words of the language, every struct, function and constant, and
    /// what the function the byte is in can name by itself.
    pub fn offers(self, byte: usize, source: &'a str) -> Vec<Offer> {
        if let Some(dot) = dot_before(source, byte) {
            let known = self.index.dots.iter().find(|(at, _)| *at == dot);
            return match known {
                // Behind an array, a dictionary or a text stand its built in
                // methods.
                Some((_, Dot::Value(Some(ty @ (Ty::Array(_) | Ty::Dict(..) | Ty::Text))))) => ty
                    .members()
                    .into_iter()
                    .map(|(name, gives)| {
                        let detail = gives.map(|ty| ty.written()).unwrap_or_default();
                        offer(name, &detail, OfferKind::Method)
                    })
                    .collect(),
                Some((_, Dot::Value(Some(ty)))) => ty
                    .owner()
                    .map_or_else(Vec::new, |owner| self.members(owner, source)),
                // Behind a library stand the names it defines.
                Some((_, Dot::Library(library))) => {
                    let only = self.within(library);
                    let mut offers = Vec::new();
                    only.list(only.indexes(), source, &mut offers);
                    offers
                }
                // Behind an enum stand its cases.
                Some((_, Dot::Enum { library, name })) => match library {
                    Some(library) => self.within(library).cases(name),
                    None => self.cases(name),
                },
                // No struct stands at a dot inside a number or behind a
                // value that is none.
                Some((_, Dot::Value(None))) | None => Vec::new(),
            };
        }
        let mut offers = vec![offer(PRINT, PRINT_HEADER, OfferKind::Function)];
        offers
            .extend(FileOp::ALL.map(|op| offer(op.name(), &file_header(op), OfferKind::Function)));
        offers.push(offer(RANDOM, RANDOM_HEADER, OfferKind::Function));
        offers.push(offer(SEED, SEED_HEADER, OfferKind::Function));
        offers
            .extend(TimeOp::ALL.map(|op| offer(op.name(), &time_header(op), OfferKind::Function)));
        offers.extend(WORDS.map(|word| offer(word, "", OfferKind::Keyword)));
        for name in NUMBERS {
            offers.push(offer(name, "", OfferKind::Type));
        }
        offers.push(offer(BOOL, "", OfferKind::Type));
        offers.push(offer(TEXT, "", OfferKind::Type));
        self.list(self.listed(), source, &mut offers);
        // The function a byte is in is the last one that starts before it.
        let around = self
            .index
            .functions
            .iter()
            .rev()
            .find(|function| function.header.start <= byte);
        let Some(around) = around else {
            return offers;
        };
        if let Some(owner) = around.owner.as_ref().and_then(Ty::owner) {
            offers.push(offer(SELF, owner, OfferKind::Keyword));
            offers.extend(self.members(owner, source));
            // A method of an enum names its cases with no enum in front.
            offers.extend(self.cases(owner));
        }
        for local in &around.locals {
            // A name the body declares counts from the end of its name on.
            if local.kind == LocalKind::Parameter || local.range.end < byte {
                offers.push(offer(&local.name, &local.describe(), OfferKind::Local));
            }
        }
        offers
    }

    /// Adds the structs, the functions and the constants of some texts to
    /// a list of names. A name the list has already stays as it is.
    fn list(
        self,
        texts: impl Iterator<Item = (Home, &'a Index)>,
        source: &'a str,
        offers: &mut Vec<Offer>,
    ) {
        for (home, index) in texts {
            let text = self.text(home, source);
            for item in &index.structs {
                let found = if item.cases.is_empty() {
                    offer(
                        &item.name,
                        &format!("struct {}", item.name),
                        OfferKind::Struct,
                    )
                } else {
                    offer(&item.name, &format!("enum {}", item.name), OfferKind::Enum)
                };
                push_new(offers, found);
            }
            for function in &index.functions {
                if function.owner.is_none() {
                    let header = self.head(home, function, source);
                    push_new(offers, offer(&function.name, &header, OfferKind::Function));
                }
            }
            for constant in &index.constants {
                let whole = &text[constant.whole.clone()];
                push_new(offers, offer(&constant.name, whole, OfferKind::Constant));
            }
        }
    }

    /// The cases of an enum.
    fn cases(self, owner: &str) -> Vec<Offer> {
        let Some((_, item)) = self.structure(owner) else {
            return Vec::new();
        };
        item.cases
            .iter()
            .map(|case| offer(&case.name, &case.describe(), OfferKind::Case))
            .collect()
    }

    /// The fields of a struct and its methods with a name.
    fn members(self, owner: &str, source: &'a str) -> Vec<Offer> {
        let fields = self
            .structure(owner)
            .map(|(_, item)| item.fields.as_slice());
        let mut offers: Vec<Offer> = fields
            .unwrap_or_default()
            .iter()
            .map(|field| {
                let detail = declared(&field.name, field.ty.as_ref());
                offer(&field.name, &detail, OfferKind::Field)
            })
            .collect();
        let functions = self
            .listed()
            .flat_map(|(home, index)| index.functions.iter().map(move |function| (home, function)));
        for (home, function) in functions {
            if owned_by(function, owner) && BinaryOp::of_sign(&function.name).is_none() {
                let header = self.head(home, function, source);
                offers.push(offer(&function.name, &header, OfferKind::Method));
            }
        }
        offers
    }
}

/// The function is a method of the struct `owner`.
fn owned_by(function: &Function, owner: &str) -> bool {
    function.owner.as_ref().and_then(Ty::owner) == Some(owner)
}

/// The byte of the `.` that the name at `byte` stands behind, if it does.
fn dot_before(source: &str, byte: usize) -> Option<usize> {
    let typed = |c: char| c.is_ascii_alphanumeric() || c == '_';
    let head = source.get(..byte)?.trim_end_matches(typed).trim_end();
    head.ends_with('.').then(|| head.len() - 1)
}

fn push_new(offers: &mut Vec<Offer>, new: Offer) {
    if offers.iter().all(|known| known.label != new.label) {
        offers.push(new);
    }
}

pub fn offer(label: &str, detail: &str, kind: OfferKind) -> Offer {
    Offer {
        label: label.to_string(),
        detail: detail.to_string(),
        kind,
    }
}

/// What a file function gives, as the tokens write a type.
pub fn file_gives(op: FileOp) -> Ty {
    let result = |of: Ty| Ty::Of(RESULT.to_string(), Box::new(of));
    match op.gives() {
        Gives::Bool => Ty::Bool,
        Gives::Done => Ty::Struct(RESULT.to_string()),
        Gives::Text => result(Ty::Text),
        Gives::Texts => result(Ty::Array(Box::new(Ty::Text))),
    }
}

/// The head of a file function as a line of code, like
/// `read_file(path: Text) -> Result<Text>`.
fn file_header(op: FileOp) -> String {
    let params: Vec<String> = op
        .params()
        .iter()
        .map(|name| format!("{name}: {TEXT}"))
        .collect();
    format!(
        "{}({}) -> {}",
        op.name(),
        params.join(", "),
        file_gives(op).written()
    )
}

/// What a function of time gives, as the tokens write a type. None for
/// `sleep`, which gives nothing.
pub fn time_gives(op: TimeOp) -> Option<Ty> {
    match op {
        TimeOp::Clock => Some(Ty::Real),
        TimeOp::Sleep => None,
        TimeOp::Now | TimeOp::Local => Some(Ty::Struct(TIME.to_string())),
    }
}

/// The head of a function of time as a line of code, like
/// `sleep(seconds: R)`.
fn time_header(op: TimeOp) -> String {
    let gives = time_gives(op).map_or_else(String::new, |ty| format!(" -> {}", ty.written()));
    if op.params().is_empty() {
        return format!("{}{gives}", op.name());
    }
    let takes = name_of(op.takes()).unwrap_or_default();
    let params: Vec<String> = op
        .params()
        .iter()
        .map(|name| format!("{name}: {takes}"))
        .collect();
    format!("{}({}){gives}", op.name(), params.join(", "))
}

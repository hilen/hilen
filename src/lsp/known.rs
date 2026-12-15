//! What a text can name: what its own index holds, then what the files of
//! the standard library hold.

use std::{iter::once, ops::Range};

use super::{
    heads::{built_in_head, built_in_heads},
    index::{
        Case, Constant, Dot, Field, Function, Index, Literal, Local, LocalKind, Struct, Symbol, Ty,
        declared,
    },
    shelf::{Book, Part},
};

mod templates;

pub use self::templates::Told;
use crate::ast::{BOOL, BinaryOp, HEAP, OWN_ONLY, Overload, TEXT, WEAK};

/// The words of the language a body can hold.
const WORDS: [&str; 15] = [
    "if", "else", "while", "for", "break", "continue", "return", "true", "false", "and", "or",
    "not", "xor", "shl", "shr",
];
const SELF: &str = "self";
/// The word in front of a function that code calls on the name of a type.
const STATIC: &str = "static";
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

    /// The export of the library with this name, with its place among the
    /// texts around.
    pub fn export(self, library: &str) -> Option<(usize, &'a Book)> {
        let named = |book: &Book| matches!(&book.part, Part::Export(name) if name == library);
        self.library
            .iter()
            .enumerate()
            .find(|(_, book)| named(book))
    }

    /// The texts a name is looked up in, in the order the compiler takes
    /// them: the text itself, the other source files of its project, the
    /// standard library, then the exports of the libraries. With 1 library
    /// named, only its export.
    fn indexes(self) -> impl Iterator<Item = (Home, &'a Index)> {
        let takes = move |book: &Book, rank: usize| match (&book.part, self.only) {
            (Part::Export(name), Some(only)) => rank == 2 && name == only,
            (Part::Standard | Part::Source, Some(_)) => false,
            (Part::Source, None) => rank == 0,
            (Part::Standard, None) => rank == 1,
            (Part::Export(_), None) => rank == 2,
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
            .filter(|(_, function)| !function.test)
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

    /// The struct `owner` and its parents, the struct itself first. A loop
    /// of parents, which does not build, ends at the first repeat.
    fn lineage(self, owner: &str) -> Vec<(Home, &'a Struct)> {
        let mut found: Vec<(Home, &'a Struct)> = Vec::new();
        let mut name = Some(owner);
        while let Some(at) = name {
            if found.iter().any(|(_, item)| item.name == at) {
                break;
            }
            let Some(next) = self.structure(at) else {
                break;
            };
            found.push(next);
            name = next.1.parent.as_deref();
        }
        found
    }

    pub fn field(self, owner: &str, name: &str) -> Option<(Home, &'a Field)> {
        self.lineage(owner).into_iter().find_map(|(home, item)| {
            let field = item.fields.iter().find(|field| field.name == name)?;
            Some((home, field))
        })
    }

    /// A method of a struct by its name, its own or one it takes from a
    /// parent. A child takes no operator and no method of `OWN_ONLY`.
    pub fn method(self, owner: &str, name: &str) -> Option<(Home, &'a Function)> {
        let own = |owner: &str| {
            self.functions()
                .find(|(_, function)| function.name == name && owned_by(function, owner))
        };
        if let Some(found) = own(owner) {
            return Some(found);
        }
        if OWN_ONLY.contains(&name) || BinaryOp::of_operator(name).is_some() {
            return None;
        }
        let lineage = self.lineage(owner);
        lineage.iter().skip(1).find_map(|(_, item)| own(&item.name))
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
                | Ty::Param(_)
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
            Symbol::TypeName(name) => {
                let (_, range) = self
                    .index
                    .type_names
                    .iter()
                    .find(|(known, _)| known == name)?;
                (Home::Here, range)
            }
            // The top of the export of the library.
            Symbol::Library(name) => {
                let (at, _) = self.export(name)?;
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
            Symbol::Function(name) => built_in_head(name).or_else(|| {
                self.free(name)
                    .map(|(home, function)| self.head(home, function, source))
            }),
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
            Symbol::TypeName(name) => Some(name.clone()),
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
            Symbol::TypeName(_) => Some(
                "A type name of a template, declared in `< >` behind its name. Each use of the template gives it a type.",
            ),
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
    /// fields and the methods of the struct in front of it. Where a struct
    /// value wants the name of a field, its fields with no value yet.
    /// Anywhere else: the words of the language, every struct, function and
    /// constant, and what the function the byte is in can name by itself.
    pub fn offers(self, byte: usize, source: &'a str) -> Vec<Offer> {
        if let Some(fields) = self.unset_fields(byte, source) {
            return fields;
        }
        if let Some(dot) = dot_before(source, byte) {
            let known = self.index.dots.iter().find(|(at, _)| *at == dot);
            return match known {
                // Behind a heap or a `Weak` stand its own methods of
                // `std/heap.math`, then the members of its value. Behind any
                // other value stand the members of its type.
                Some((_, Dot::Value(Some(ty)))) => {
                    let mut offers = Vec::new();
                    if let Ty::Of(name, _) = ty
                        && (name == HEAP || name == WEAK)
                    {
                        offers.extend(self.members(name, source));
                    }
                    if let Some(owner) = ty.owner() {
                        offers.extend(self.members(owner, source));
                    }
                    offers
                }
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
        if self.heads_member(byte, source) {
            return vec![offer(STATIC, "", OfferKind::Keyword)];
        }
        let mut offers: Vec<Offer> = built_in_heads()
            .iter()
            .map(|(name, head)| offer(name, head, OfferKind::Function))
            .collect();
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

    /// The head of a member of a block of methods starts at `byte`: it is
    /// in the block and in no body, with only blanks and the word being
    /// typed in front of it on its line.
    fn heads_member(self, byte: usize, source: &str) -> bool {
        let before = source.get(..byte).unwrap_or_default();
        let line = before.rsplit('\n').next().unwrap_or_default();
        let word = |letter: char| letter.is_alphanumeric() || letter == '_';
        let blank = line.trim_end_matches(word).trim().is_empty();
        let index = self.index;
        blank
            && index.methods.iter().any(|block| block.contains(&byte))
            && !index
                .bodies
                .iter()
                .any(|body| body.start < byte && byte < body.end)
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
                if function.owner.is_none() && !function.test {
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

    /// The fields with no value yet of the struct value whose next field
    /// name the word at `byte` is. That word stands right behind the `{`
    /// or behind the value of a field. A name that is written already is
    /// offered at its own place, so it can change.
    fn unset_fields(self, byte: usize, source: &str) -> Option<Vec<Offer>> {
        let typed = |c: char| c.is_ascii_alphanumeric() || c == '_';
        let start = source.get(..byte)?.trim_end_matches(typed).len();
        let before = source[..start].trim_end().len();
        let literal: &Literal = self
            .index
            .literals
            .iter()
            .filter(|literal| literal.inside.start <= start && start <= literal.inside.end)
            .max_by_key(|literal| literal.inside.start)?;
        if before != literal.inside.start && !literal.ends.contains(&before) {
            return None;
        }
        let known = match &literal.library {
            Some(library) => self.within(library),
            None => self,
        };
        let lineage = known.lineage(&literal.name);
        if lineage.is_empty() {
            return None;
        }
        let offers = lineage
            .iter()
            .rev()
            .flat_map(|(_, item)| &item.fields)
            .filter(|field| {
                !literal
                    .given
                    .iter()
                    .any(|(name, at)| *name == field.name && *at != start)
            })
            .map(|field| {
                let detail = declared(&field.name, field.ty.as_ref());
                offer(&field.name, &detail, OfferKind::Field)
            })
            .collect();
        Some(offers)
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

    /// The fields of a struct and its methods with a name, with the ones
    /// it takes from its parents.
    fn members(self, owner: &str, source: &'a str) -> Vec<Offer> {
        let lineage = self.lineage(owner);
        let mut offers: Vec<Offer> = lineage
            .iter()
            .rev()
            .flat_map(|(_, item)| &item.fields)
            .map(|field| {
                let detail = declared(&field.name, field.ty.as_ref());
                offer(&field.name, &detail, OfferKind::Field)
            })
            .collect();
        let functions = self
            .listed()
            .flat_map(|(home, index)| index.functions.iter().map(move |function| (home, function)));
        let taken = |function: &Function| {
            !OWN_ONLY.contains(&function.name.as_str())
                && lineage
                    .iter()
                    .skip(1)
                    .any(|(_, item)| owned_by(function, &item.name))
        };
        for (home, function) in functions {
            let member = !function.on_type && (owned_by(function, owner) || taken(function));
            let operator = BinaryOp::of_operator(&function.name).is_some()
                || Overload::of_operator(&function.name).is_some();
            if member && !operator {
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

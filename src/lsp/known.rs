//! What a text can name: what its own index holds, then what the files of
//! the standard library hold.

use std::{iter::once, ops::Range};

use super::{
    index::{Constant, Field, Function, Index, Local, LocalKind, Struct, Symbol, Ty, declared},
    shelf::Book,
};
use crate::{
    ast::{BinaryOp, REAL},
    check::PRINT,
};

const PRINT_HEADER: &str = "print(value: R)";
/// The words a piece of code can start with.
const WORDS: [&str; 5] = ["impl", "let", "var", "if", "else"];
const SELF: &str = "self";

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
}

impl<'a> Known<'a> {
    /// The files of the library, then the text itself.
    fn indexes(self) -> impl Iterator<Item = (Home, &'a Index)> {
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
            Home::Library(at) => self.library[at].text,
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
        self.functions().find(|(_, function)| {
            function.name == name
                && matches!(&function.owner, Some(Ty::Struct(found)) if found == owner)
        })
    }

    /// The method that says what a sign does with a value of `left` in
    /// front of it and one of `right` behind it. `right` is None for the
    /// minus in front of a value.
    pub fn operator(self, left: &Ty, op: BinaryOp, right: Option<&Ty>) -> Option<&'a Function> {
        self.functions()
            .map(|(_, function)| function)
            .find(|function| {
                let mut params = function.params();
                let fits = match (right, params.next()) {
                    (None, None) => true,
                    (Some(right), Some(Some(param))) => param == right && params.next().is_none(),
                    _ => false,
                };
                fits && function.name == op.sign() && function.owner.as_ref() == Some(left)
            })
    }

    /// A function outside every `impl` block.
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
            Symbol::Type(Ty::Real) => return None,
            Symbol::Field { owner, name } => {
                let (home, field) = self.field(owner, name)?;
                (home, &field.range)
            }
            Symbol::Method { owner, name } => {
                let (home, function) = self.method(owner, name)?;
                (home, &function.range)
            }
            Symbol::Local { function, name } => {
                (Home::Here, &self.index.local(*function, name)?.range)
            }
            Symbol::Constant(name) => {
                let (home, constant) = self.constant(name)?;
                (home, &constant.range)
            }
        };
        Some((home, range.clone()))
    }

    /// The head of a function as a line of code. What the function gives
    /// stands behind a `->`, also when the source leaves that to the body.
    /// `source` is the text of the index.
    fn header(self, home: Home, function: &Function, source: &'a str) -> String {
        let written = &self.text(home, source)[function.header.clone()];
        match &function.result {
            Some(ty) if !function.written => format!("{written} -> {}", ty.name()),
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
            Symbol::Function(name) => self
                .free(name)
                .map(|(home, function)| self.header(home, function, source)),
            Symbol::Method { owner, name } => self
                .method(owner, name)
                .map(|(home, function)| self.header(home, function, source)),
            Symbol::Type(Ty::Struct(name)) => self
                .structure(name)
                .map(|(home, item)| cut(home, &item.whole)),
            Symbol::Type(ty @ Ty::Real) => Some(ty.name().to_string()),
            Symbol::Field { owner, name } => self
                .field(owner, name)
                .map(|(_, field)| declared(name, field.ty.as_ref())),
            Symbol::Local { function, name } => {
                self.index.local(*function, name).map(Local::describe)
            }
            Symbol::Constant(name) => self
                .constant(name)
                .map(|(home, constant)| cut(home, &constant.whole)),
        }
    }

    /// What a symbol is in plain words, for a symbol that no line of the
    /// source explains: a built in type.
    pub fn about(symbol: &Symbol) -> Option<&'static str> {
        match symbol {
            Symbol::Type(ty) => ty.about(),
            Symbol::Function(_)
            | Symbol::Field { .. }
            | Symbol::Method { .. }
            | Symbol::Local { .. }
            | Symbol::Constant(_) => None,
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
                Some((_, Some(Ty::Struct(owner)))) => self.members(owner, source),
                // A dot inside a number or behind a value that is no struct.
                _ => Vec::new(),
            };
        }
        let mut offers = vec![offer(PRINT, PRINT_HEADER, OfferKind::Function)];
        offers.extend(WORDS.map(|word| offer(word, "", OfferKind::Keyword)));
        offers.push(offer(REAL, "", OfferKind::Type));
        for (home, index) in self.indexes() {
            let text = self.text(home, source);
            for item in &index.structs {
                let detail = format!("struct {}", item.name);
                push_new(&mut offers, offer(&item.name, &detail, OfferKind::Struct));
            }
            for function in &index.functions {
                if function.owner.is_none() {
                    let header = self.header(home, function, source);
                    push_new(
                        &mut offers,
                        offer(&function.name, &header, OfferKind::Function),
                    );
                }
            }
            for constant in &index.constants {
                let whole = &text[constant.whole.clone()];
                push_new(
                    &mut offers,
                    offer(&constant.name, whole, OfferKind::Constant),
                );
            }
        }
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
        if let Some(Ty::Struct(owner)) = &around.owner {
            offers.push(offer(SELF, owner, OfferKind::Keyword));
            offers.extend(self.members(owner, source));
        }
        for local in &around.locals {
            // A `let` or a `var` counts from the end of its name on.
            if local.kind == LocalKind::Parameter || local.range.end < byte {
                offers.push(offer(&local.name, &local.describe(), OfferKind::Local));
            }
        }
        offers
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
        for (home, function) in self.functions() {
            let of_owner = matches!(&function.owner, Some(Ty::Struct(found)) if found == owner);
            if of_owner && BinaryOp::of_sign(&function.name).is_none() {
                let header = self.header(home, function, source);
                offers.push(offer(&function.name, &header, OfferKind::Method));
            }
        }
        offers
    }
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

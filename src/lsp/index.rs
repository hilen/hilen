//! What the names of a source mean, read from its tokens alone. A source
//! that does not parse yet, like a line the user is typing, still has its
//! colors, its completions and its jumps this way.

use std::ops::Range;

use super::{shelf::Book, walk::read};
use crate::{ast::REAL, lexer::Token};

/// What a piece of the source is, each with its own color.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Role {
    Keyword,
    Number,
    Type,
    Function,
    Parameter,
    Comment,
    Variable,
    Field,
    Constant,
    /// `if` and `else`, the keywords that pick what runs.
    Control,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Symbol {
    /// A function outside every `impl` block by its name, `print` too.
    Function(String),
    /// A type where its name is written: a struct, or a built in one.
    Type(Ty),
    Field {
        owner: String,
        name: String,
    },
    Method {
        owner: String,
        name: String,
    },
    /// A parameter, a `let` or a `var`, by the place of its function in
    /// the list of functions.
    Local {
        function: usize,
        name: String,
    },
    /// A `let` outside every function.
    Constant(String),
}

/// The type of a value, as far as the tokens tell it.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Ty {
    Real,
    Struct(String),
}

impl Ty {
    pub fn name(&self) -> &str {
        match self {
            Self::Real => REAL,
            Self::Struct(name) => name,
        }
    }

    /// What a built in type is, in the words the hover of its name shows.
    /// A struct says what it is with its own source.
    pub fn about(&self) -> Option<&'static str> {
        match self {
            Self::Real => Some("A built in real number, a 64 bit float."),
            Self::Struct(_) => None,
        }
    }
}

/// A place where a symbol is written.
#[derive(Clone)]
pub struct Name {
    pub range: Range<usize>,
    pub symbol: Symbol,
}

#[derive(Clone)]
pub struct Field {
    pub name: String,
    pub range: Range<usize>,
    pub ty: Option<Ty>,
}

#[derive(Clone)]
pub struct Struct {
    pub name: String,
    /// The bytes of the name where the struct is defined.
    pub range: Range<usize>,
    /// The bytes from the name to the `}` that ends the struct.
    pub whole: Range<usize>,
    pub fields: Vec<Field>,
}

#[derive(Clone, Copy, PartialEq, Eq)]
pub enum LocalKind {
    Parameter,
    Constant,
    Variable,
}

#[derive(Clone)]
pub struct Local {
    pub name: String,
    pub range: Range<usize>,
    pub ty: Option<Ty>,
    pub kind: LocalKind,
}

impl Local {
    /// The local as a line of code.
    pub fn describe(&self) -> String {
        let declared = declared(&self.name, self.ty.as_ref());
        match self.kind {
            LocalKind::Parameter => declared,
            LocalKind::Constant => format!("let {declared}"),
            LocalKind::Variable => format!("var {declared}"),
        }
    }
}

#[derive(Clone)]
pub struct Function {
    /// A method that says what a sign does has the sign as its name.
    pub name: String,
    /// The bytes of the name where the function is defined.
    pub range: Range<usize>,
    /// The bytes from the name to the last piece before the body.
    pub header: Range<usize>,
    /// The type of the `impl` block a method stands in.
    pub owner: Option<Ty>,
    /// What a call gives: the type behind a `->`, else the type of the
    /// value the body ends with, as far as the tokens tell it. None for a
    /// function that gives nothing too.
    pub result: Option<Ty>,
    /// A `->` in the source says what the function gives.
    pub written: bool,
    /// The parameters, then each `let` and `var` in the order of the source.
    pub locals: Vec<Local>,
}

impl Function {
    /// The types of the parameters, in their order.
    pub fn params(&self) -> impl Iterator<Item = Option<&Ty>> {
        self.locals
            .iter()
            .filter(|local| local.kind == LocalKind::Parameter)
            .map(|local| local.ty.as_ref())
    }
}

/// A `let` outside every function.
#[derive(Clone)]
pub struct Constant {
    pub name: String,
    pub range: Range<usize>,
    /// The bytes from `let` to the end of the value.
    pub whole: Range<usize>,
    pub ty: Option<Ty>,
}

#[derive(Clone, Default)]
pub struct Index {
    pub structs: Vec<Struct>,
    pub functions: Vec<Function>,
    pub constants: Vec<Constant>,
    pub names: Vec<Name>,
    /// The colored pieces in the order of the source.
    pub marks: Vec<(Range<usize>, Role)>,
    /// The type in front of each `.` of a body, by the byte of the dot.
    pub dots: Vec<(usize, Option<Ty>)>,
}

impl Index {
    /// The index of 1 text. `library` is what the text can name on top of
    /// its own: the files of the standard library.
    pub fn new(tokens: &[Token], comments: &[Range<usize>], library: &[Book]) -> Self {
        let mut index = Self::default();
        read(tokens, &mut index, library);
        let comments = comments.iter().cloned().map(|range| (range, Role::Comment));
        index.marks.extend(comments);
        index.marks.sort_by_key(|(range, _)| range.start);
        index.names.sort_by_key(|name| name.range.start);
        index
    }

    pub fn name(&mut self, range: &Range<usize>, symbol: Symbol, role: Role) {
        self.names.push(Name {
            range: range.clone(),
            symbol,
        });
        self.marks.push((range.clone(), role));
    }

    /// A name that stands where a type is due.
    pub fn type_at(&mut self, name: &str, range: Range<usize>) -> Ty {
        let ty = if name == REAL {
            Ty::Real
        } else {
            Ty::Struct(name.to_string())
        };
        self.name(&range, Symbol::Type(ty.clone()), Role::Type);
        ty
    }

    /// A function outside every `impl` block of this text.
    pub fn free(&self, name: &str) -> Option<&Function> {
        self.functions
            .iter()
            .find(|function| function.owner.is_none() && function.name == name)
    }

    pub fn local(&self, function: usize, name: &str) -> Option<&Local> {
        let locals = &self.functions.get(function)?.locals;
        locals.iter().find(|local| local.name == name)
    }

    /// The name at a byte, also when the cursor stands right after it.
    pub fn name_at(&self, byte: usize) -> Option<&Name> {
        self.names
            .iter()
            .find(|name| name.range.start <= byte && byte <= name.range.end)
    }

    /// Every place a symbol is written in this text, the one that defines
    /// it too.
    pub fn uses(&self, symbol: &Symbol) -> Vec<Range<usize>> {
        self.names
            .iter()
            .filter(|name| name.symbol == *symbol)
            .map(|name| name.range.clone())
            .collect()
    }
}

/// A name with its type, when the type is known.
pub fn declared(name: &str, ty: Option<&Ty>) -> String {
    match ty {
        Some(ty) => format!("{name}: {}", ty.name()),
        None => name.to_string(),
    }
}

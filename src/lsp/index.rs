//! What the names of a source mean, read from its tokens alone. A source
//! that does not parse yet, like a line the user is typing, still has its
//! colors, its completions and its jumps this way.

use std::{collections::HashMap, ops::Range};

use super::{shelf::Book, walk::read};
use crate::{
    ast::{ANY, ARRAY, BOOL, DICTIONARY, HEAP, OPTION, REAL, TEXT, WEAK, function_type},
    lexer::{Token, TokenKind},
    names::starts_capital,
    number::{self, Whole},
    typed::{ArrayOp, TextOp, Type},
};

/// The type of each written number of a text, by its line and its column,
/// as the compiler settled it.
pub type Numbers = HashMap<(usize, usize), Ty>;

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
    /// The keywords that pick what runs: `if`, `else`, the 2 loops,
    /// `break` and `continue`.
    Control,
    /// `T`, the type a template stands for.
    TypeParameter,
    /// The name of a library in front of a dot, like `geo` in `geo.area`.
    Library,
    /// A case of an enum, like `V4`.
    Case,
    /// A text in quotes.
    Text,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Symbol {
    /// A function that is no method by its name, `print` too.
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
    /// A case of the enum `owner`.
    Case {
        owner: String,
        name: String,
    },
    /// A parameter or a name a body declares, by the place of its
    /// function in the list of functions.
    Local {
        function: usize,
        name: String,
    },
    /// A name outside every function with its value.
    Constant(String),
    /// A type name a template declares in `< >`, like the `Key` of
    /// `Table<Key, Value>`.
    TypeName(String),
    /// The name of a library in front of a dot, like `geo` in `geo.area`.
    Library(String),
    /// A function, a type or a constant of a library, named with the
    /// library in front of it: the name behind the dot of `geo.area`.
    Of {
        library: String,
        symbol: Box<Symbol>,
    },
}

/// What stands in front of a `.` of a body.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Dot {
    /// A value, with its type as far as the tokens tell it.
    Value(Option<Ty>),
    /// A library, by its name.
    Library(String),
    /// An enum, whose cases stand behind the dot, like the `Ip` of
    /// `Ip.V4`. `library` is the library in front of it.
    Enum {
        library: Option<String>,
        name: String,
    },
}

/// The type of a value, as far as the tokens tell it.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Ty {
    Real,
    /// `F32`.
    Float32,
    /// A whole number type, like `Z` or `U8`.
    Whole(Whole),
    /// A written number whose type the compiler did not tell. It takes
    /// the type of a number it meets. Alone it is a `Z`, or an `R` when
    /// it is written with a `.`, which the value says.
    Open(bool),
    Bool,
    Text,
    /// A type name of a template, like `T` or the `Key` of
    /// `Table<Key, Value>`: the type each use gives it.
    Param(String),
    /// A struct by its name. A template struct with no `< >` is the one
    /// of its own type names, or one whose types the tokens do not tell.
    Struct(String),
    /// A template struct with its types, like `Pair<R>` or
    /// `Table<Text, R>`.
    Of(String, Vec<Ty>),
    /// An array of the type, like `[R]`.
    Array(Box<Ty>),
    /// A dictionary from the first type to the second one, like `[Ip: R]`.
    Dict(Box<Ty>, Box<Ty>),
    /// A function that takes values of the first types and gives one of
    /// the second, like `R -> R`.
    Function(Vec<Ty>, Box<Ty>),
}

impl Ty {
    /// The template struct `name` with 1 type, like an `Option`.
    pub fn one(name: &str, ty: Self) -> Self {
        Self::Of(name.to_string(), vec![ty])
    }

    /// The type of a value read where it is: a `Weak` for a heap, which
    /// stays in its place, and any other type as it is.
    pub fn held_where_it_is(self) -> Self {
        match self {
            Self::Of(name, args) if name == HEAP => Self::Of(WEAK.to_string(), args),
            other => other,
        }
    }

    /// `T`, the type name a template has with no `< >`.
    pub fn any() -> Self {
        Self::Param(ANY.to_string())
    }

    /// A number type of the compiler as a type of the index.
    pub fn number(ty: Type) -> Option<Self> {
        match ty {
            Type::Real => Some(Self::Real),
            Type::Float32 => Some(Self::Float32),
            Type::Whole(whole) => Some(Self::Whole(whole)),
            _ => None,
        }
    }

    pub fn is_number(&self) -> bool {
        matches!(
            self,
            Self::Real | Self::Float32 | Self::Whole(_) | Self::Open(_)
        )
    }

    /// The type as the source writes it, like `Pair<R>`. A `Pair<T>` is a
    /// bare `Pair` there, and an `Option<R>` is `R?`.
    pub fn written(&self) -> String {
        match self {
            Self::Real => REAL.to_string(),
            Self::Float32 => "F32".to_string(),
            Self::Whole(whole) => whole.name(),
            Self::Open(false) => Whole::Z.name(),
            Self::Open(true) => REAL.to_string(),
            Self::Bool => BOOL.to_string(),
            Self::Text => TEXT.to_string(),
            Self::Param(name) => name.clone(),
            Self::Of(name, args) if name == OPTION && args.len() == 1 => {
                format!("{}?", args[0].written())
            }
            Self::Of(name, args) if *args != [Self::any()] => {
                let written: Vec<String> = args.iter().map(Self::written).collect();
                format!("{name}<{}>", written.join(", "))
            }
            Self::Struct(name) | Self::Of(name, _) => name.clone(),
            Self::Array(of) => format!("[{}]", of.written()),
            Self::Dict(key, value) => format!("[{}: {}]", key.written(), value.written()),
            Self::Function(takes, gives) => {
                let one = matches!(takes.as_slice(), [only] if !matches!(only, Self::Function(..)));
                let taken: Vec<String> = takes.iter().map(Self::written).collect();
                function_type(&taken, one, &gives.written())
            }
        }
    }

    /// The struct whose fields and methods a value of the type has. A heap
    /// and a `Weak` have the ones of their value.
    pub fn owner(&self) -> Option<&str> {
        match self {
            Self::Of(name, args) if name == HEAP || name == WEAK => {
                args.first().and_then(Self::owner)
            }
            Self::Struct(name) | Self::Of(name, _) => Some(name),
            Self::Real
            | Self::Float32
            | Self::Whole(_)
            | Self::Open(_)
            | Self::Bool
            | Self::Text
            | Self::Param(_)
            | Self::Array(_)
            | Self::Dict(..)
            | Self::Function(..) => None,
        }
    }

    /// The built in methods of an array, a dictionary or a text by their
    /// names, with what each gives when the tokens tell it.
    pub fn members(&self) -> Vec<(&'static str, Option<Ty>)> {
        match self {
            Self::Text => {
                let texts = || Some(Self::Array(Box::new(Self::Text)));
                TextOp::MEMBERS
                    .into_iter()
                    .chain(TextOp::METHODS)
                    .chain(TextOp::PLACES)
                    .map(|op| {
                        let gives = match op {
                            TextOp::Count | TextOp::Size => Some(Self::Whole(Whole::Z)),
                            TextOp::Byte => Some(Self::Whole(Whole {
                                bits: 8,
                                signed: false,
                            })),
                            TextOp::Number => Some(Self::one(OPTION, Self::Real)),
                            TextOp::Lines | TextOp::Words | TextOp::Split => texts(),
                            TextOp::Trim | TextOp::Join | TextOp::Part | TextOp::Letter => {
                                Some(Self::Text)
                            }
                            TextOp::Append => None,
                            TextOp::Empty
                            | TextOp::Contains
                            | TextOp::StartsWith
                            | TextOp::EndsWith => Some(Self::Bool),
                        };
                        (op.name(), gives)
                    })
                    .collect()
            }
            Self::Array(element) => {
                let option = |of: Self| Some(Self::one(OPTION, of));
                let held = || option((**element).clone());
                let same = || Some(self.clone());
                let gives = |op: ArrayOp| match op {
                    ArrayOp::Remove
                    | ArrayOp::Insert
                    | ArrayOp::Reserve
                    | ArrayOp::ShrinkToFit
                    | ArrayOp::Map
                    | ArrayOp::Fold => None,
                    ArrayOp::Pop | ArrayOp::First | ArrayOp::Last | ArrayOp::Find => held(),
                    ArrayOp::Contains | ArrayOp::Any | ArrayOp::All => Some(Self::Bool),
                    ArrayOp::IndexOf => option(Self::Whole(Whole::Z)),
                    ArrayOp::Slice
                    | ArrayOp::Sorted
                    | ArrayOp::Reversed
                    | ArrayOp::Filter
                    | ArrayOp::SortedBy => same(),
                    ArrayOp::Join => Some(Self::Text),
                };
                let mut members = vec![
                    ("count", Some(Self::Whole(Whole::Z))),
                    ("is_empty", Some(Self::Bool)),
                    ("append", None),
                ];
                let ops = ArrayOp::MEMBERS.into_iter().chain(ArrayOp::METHODS);
                members.extend(ops.map(|op| (op.name(), gives(op))));
                members
            }
            Self::Dict(key, value) => vec![
                ("count", Some(Self::Whole(Whole::Z))),
                ("is_empty", Some(Self::Bool)),
                ("keys", Some(Self::Array(key.clone()))),
                ("contains", Some(Self::Bool)),
                ("get", Some(Self::one(OPTION, (**value).clone()))),
                ("remove", None),
            ],
            _ => Vec::new(),
        }
    }

    /// What a built in type is, in the words the hover of its name shows.
    /// A struct says what it is with its own source.
    pub fn about(&self) -> Option<&'static str> {
        match self {
            Self::Real | Self::Open(true) => {
                Some("A built in real number, a 64 bit float. `F64` is another name of it.")
            }
            Self::Open(false) => {
                Some("A built in whole number of 64 bits with a sign. `I64` is another name of it.")
            }
            Self::Float32 => Some("A built in real number, a 32 bit float."),
            Self::Whole(whole) => Some(match (whole.signed, whole.bits) {
                (true, 64) => {
                    "A built in whole number of 64 bits with a sign. `I64` is another name of it."
                }
                (false, 64) => {
                    "A built in whole number of 64 bits with no sign, from 0 up. `U64` is another name of it."
                }
                (true, _) => {
                    "A built in whole number with a sign. Its name says how many bits it has."
                }
                (false, _) => {
                    "A built in whole number with no sign, from 0 up. Its name says how many bits it has."
                }
            }),
            Self::Bool => Some("A built in truth value, `true` or `false`."),
            Self::Text => Some(
                "A built in text: letters in quotes, like `\"total {sum}\"`. It never changes, `+` makes a new one.",
            ),
            Self::Param(_) => Some(
                "The type of a template. A struct or a function that names it works for every type, and each use says which one it is.",
            ),
            Self::Struct(_) | Self::Of(..) => None,
            Self::Array(_) => Some("A built in array: its elements, from index 0 on."),
            Self::Dict(..) => Some("A built in dictionary: a value for each of its keys."),
            Self::Function(..) => Some(
                "A function as a value: the types of the values it takes, then the type of what it gives.",
            ),
        }
    }
}

/// A type as the tokens write it, with where it ends.
pub struct Written {
    pub ty: Ty,
    /// The token behind the type.
    pub next: usize,
    /// A `>=` ended the type: its `>` with a `=` typed right behind it.
    /// `next` stands behind both.
    pub equals: bool,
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

/// A struct, or an enum, which has cases and no fields.
#[derive(Clone)]
pub struct Struct {
    pub name: String,
    /// The bytes of the name where the struct is defined.
    pub range: Range<usize>,
    /// The bytes from the name to the `}` that ends the struct.
    pub whole: Range<usize>,
    /// The type names it declares in `< >`, like the `Key` and `Value` of
    /// `Table<Key, Value>`.
    pub types: Vec<String>,
    /// The name of the struct behind the `:`, like the `Animal` of
    /// `Dog: Animal { .. }`.
    pub parent: Option<String>,
    pub fields: Vec<Field>,
    pub cases: Vec<Case>,
}

/// A case of an enum, with the type of each value it holds.
#[derive(Clone)]
pub struct Case {
    pub name: String,
    pub range: Range<usize>,
    pub data: Vec<Option<Ty>>,
}

impl Case {
    /// The case as the source writes it, like `Rect(R R)`.
    pub fn describe(&self) -> String {
        if self.data.is_empty() {
            return self.name.clone();
        }
        let data: Vec<String> = self
            .data
            .iter()
            .map(|ty| ty.as_ref().map_or_else(|| "?".to_string(), Ty::written))
            .collect();
        format!("{}({})", self.name, data.join(" "))
    }
}

#[derive(Clone, Copy, PartialEq, Eq)]
pub enum LocalKind {
    Parameter,
    /// A name the body gave its first value, like `total = 0`.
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
    /// The local as a line of code: its name and its type.
    pub fn describe(&self) -> String {
        declared(&self.name, self.ty.as_ref())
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
    /// The type a method belongs to.
    pub owner: Option<Ty>,
    /// A `static` function of `owner`, which code calls on the name of the
    /// type, not on a value of it.
    pub on_type: bool,
    /// The type names its head declares in `< >`, like the `First` and
    /// `Second` of `zip<First, Second>`.
    pub types: Vec<String>,
    /// What a call gives: the type behind a `->`, else the type of the
    /// value the body ends with, as far as the tokens tell it. None for a
    /// function that gives nothing too.
    pub result: Option<Ty>,
    /// A `->` in the source says what the function gives.
    pub written: bool,
    /// The parameters, then each name the body declares, in the order of
    /// the source.
    pub locals: Vec<Local>,
    /// A `test` block, which no code can call.
    pub test: bool,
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

/// A name outside every function with its value.
#[derive(Clone)]
pub struct Constant {
    pub name: String,
    pub range: Range<usize>,
    /// The bytes from the name to the end of the value.
    pub whole: Range<usize>,
    pub ty: Option<Ty>,
}

/// A struct value of a body, like `Point { x: 3 y: 4 }`.
#[derive(Clone)]
pub struct Literal {
    pub name: String,
    /// The library written in front of the name.
    pub library: Option<String>,
    /// The bytes between its braces. An open one ends where its reader
    /// stopped.
    pub inside: Range<usize>,
    /// The byte behind the value of each field it gives.
    pub ends: Vec<usize>,
    /// The fields it gives, each with the byte its name starts at.
    pub given: Vec<(String, usize)>,
}

#[derive(Clone, Default)]
pub struct Index {
    pub structs: Vec<Struct>,
    pub functions: Vec<Function>,
    pub constants: Vec<Constant>,
    pub names: Vec<Name>,
    /// The colored pieces in the order of the source.
    pub marks: Vec<(Range<usize>, Role)>,
    /// What stands in front of each `.` of a body, by the byte of the dot.
    pub dots: Vec<(usize, Dot)>,
    pub literals: Vec<Literal>,
    /// The types the compiler settled for the written numbers. With none
    /// for a number it is a `Z`, or an `R` when it has a `.`.
    pub numbers: Numbers,
    /// The type names the templates of the text declare in `< >`, each
    /// with the bytes of its first declaration.
    pub type_names: Vec<(String, Range<usize>)>,
}

impl Index {
    /// The index of 1 text. `library` is what the text can name on top of
    /// its own: the files of the standard library.
    pub fn new(tokens: &[Token], comments: &[Range<usize>], library: &[Book]) -> Self {
        Self::with_numbers(tokens, comments, library, Numbers::new())
    }

    /// The index of 1 text whose written numbers have the types the
    /// compiler settled for them.
    pub fn with_numbers(
        tokens: &[Token],
        comments: &[Range<usize>],
        library: &[Book],
        numbers: Numbers,
    ) -> Self {
        let mut index = Self {
            numbers,
            ..Self::default()
        };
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

    /// A type name a template declares in `< >`, where it is declared.
    pub fn declare_type_name(&mut self, name: &str, range: Range<usize>) {
        if !self.type_names.iter().any(|(known, _)| known == name) {
            self.type_names.push((name.to_string(), range.clone()));
        }
        self.name(
            &range,
            Symbol::TypeName(name.to_string()),
            Role::TypeParameter,
        );
    }

    /// A name that stands where a type is due. `library` is the library
    /// written in front of it.
    fn type_at(&mut self, name: &str, range: Range<usize>, library: Option<&str>) -> Ty {
        if library.is_none() && self.type_names.iter().any(|(known, _)| known == name) {
            self.name(
                &range,
                Symbol::TypeName(name.to_string()),
                Role::TypeParameter,
            );
            return Ty::Param(name.to_string());
        }
        let numbered = library
            .is_none()
            .then(|| number::named(name).and_then(Ty::number))
            .flatten();
        let (ty, role) = match name {
            _ if numbered.is_some() => (numbered.unwrap_or(Ty::Real), Role::Type),
            BOOL => (Ty::Bool, Role::Type),
            TEXT => (Ty::Text, Role::Type),
            ANY => (Ty::any(), Role::TypeParameter),
            _ => (Ty::Struct(name.to_string()), Role::Type),
        };
        let symbol = Symbol::Type(ty.clone());
        let symbol = match library {
            Some(library) => Symbol::Of {
                library: library.to_string(),
                symbol: Box::new(symbol),
            },
            None => symbol,
        };
        self.name(&range, symbol, role);
        ty
    }

    /// Reads the type that starts at the token `at`. A `->` behind a type
    /// makes it the type of a function, like `R -> R`, and the types of
    /// several values of a function stand in `( )`, like `(R, Z) -> Bool`.
    /// No token from `end` on is read. None when no type stands there.
    pub fn written_type(&mut self, tokens: &[Token], at: usize, end: usize) -> Option<Written> {
        let kind = |at: usize| tokens.get(at).filter(|_| at < end).map(|token| &token.kind);
        if kind(at) != Some(&TokenKind::LeftParen) {
            let found = self.plain_type(tokens, at, end)?;
            if found.equals || kind(found.next) != Some(&TokenKind::Arrow) {
                return Some(found);
            }
            return Some(match self.written_type(tokens, found.next + 1, end) {
                Some(gives) => Written {
                    ty: Ty::Function(vec![found.ty], Box::new(gives.ty)),
                    next: gives.next,
                    equals: gives.equals,
                },
                // A `->` with no type behind it yet.
                None => found,
            });
        }
        let mut takes = Vec::new();
        let mut next = at + 1;
        while let Some(value) = self.written_type(tokens, next, end) {
            takes.push(value.ty);
            next = value.next;
            if kind(next) != Some(&TokenKind::Comma) {
                break;
            }
            next += 1;
        }
        if kind(next) == Some(&TokenKind::RightParen) {
            next += 1;
        }
        if kind(next) != Some(&TokenKind::Arrow) {
            return None;
        }
        let gives = self.written_type(tokens, next + 1, end)?;
        Some(Written {
            ty: Ty::Function(takes, Box::new(gives.ty)),
            next: gives.next,
            equals: gives.equals,
        })
    }

    /// Reads a type that is no function: a name, an array type like `[R]`
    /// or a dictionary type like `[Ip: R]`, and a `?` behind it makes it
    /// an `Option`. In the head of a function the `->` behind the type of
    /// its 1 value starts what the function gives.
    pub fn plain_type(&mut self, tokens: &[Token], at: usize, end: usize) -> Option<Written> {
        let kind = |at: usize| tokens.get(at).filter(|_| at < end).map(|token| &token.kind);
        let found = if kind(at) == Some(&TokenKind::LeftBracket) {
            let first = self.written_type(tokens, at + 1, end)?;
            let (ty, next) = if kind(first.next) == Some(&TokenKind::Colon) {
                let value = self.written_type(tokens, first.next + 1, end)?;
                (Ty::Dict(Box::new(first.ty), Box::new(value.ty)), value.next)
            } else {
                (Ty::Array(Box::new(first.ty)), first.next)
            };
            let closed = kind(next) == Some(&TokenKind::RightBracket);
            Written {
                ty,
                next: next + usize::from(closed),
                equals: false,
            }
        } else {
            self.named_type(tokens, at, end)?
        };
        if found.equals || kind(found.next) != Some(&TokenKind::Question) {
            return Some(found);
        }
        Some(Written {
            ty: Ty::one(OPTION, found.ty),
            next: found.next + 1,
            equals: false,
        })
    }

    /// A type by its name, and behind the name of a template struct its
    /// types in `< >`, like `Pair<R>` or `Table<Text, R>`. A library can stand in
    /// front of the name, like `geo.Point`.
    fn named_type(&mut self, tokens: &[Token], at: usize, end: usize) -> Option<Written> {
        let kind = |at: usize| tokens.get(at).filter(|_| at < end).map(|token| &token.kind);
        let Some(TokenKind::Ident(first)) = kind(at) else {
            return None;
        };
        let (library, at) = match (kind(at + 1), kind(at + 2)) {
            (Some(TokenKind::Dot), Some(TokenKind::Ident(name)))
                if !starts_capital(first) && starts_capital(name) =>
            {
                let symbol = Symbol::Library(first.clone());
                self.name(&tokens[at].range, symbol, Role::Library);
                (Some(first.as_str()), at + 2)
            }
            _ => (None, at),
        };
        let Some(TokenKind::Ident(name)) = kind(at) else {
            return None;
        };
        let ty = self.type_at(name, tokens[at].range.clone(), library);
        let plain = |ty: Ty, next: usize| Written {
            ty,
            next,
            equals: false,
        };
        if kind(at + 1) != Some(&TokenKind::Less) {
            return Some(plain(ty, at + 1));
        }
        // A `<` with no type behind it yet.
        let Some(mut inner) = self.written_type(tokens, at + 2, end) else {
            return Some(plain(ty, at + 2));
        };
        let mut args = vec![inner.ty.clone()];
        while kind(inner.next) == Some(&TokenKind::Comma) {
            match self.written_type(tokens, inner.next + 1, end) {
                Some(next) => {
                    args.push(next.ty.clone());
                    inner = next;
                }
                // A `,` with no type behind it yet.
                None => return Some(plain(Ty::Struct(name.clone()), inner.next + 1)),
            }
        }
        // `Array<R>` and `Dictionary<K, V>` are the long names of `[R]` and
        // `[K: V]`.
        let ty = match (library, name.as_str(), args.as_slice()) {
            (None, ARRAY, [of]) => Ty::Array(Box::new(of.clone())),
            (None, DICTIONARY, [key, value]) => {
                Ty::Dict(Box::new(key.clone()), Box::new(value.clone()))
            }
            _ => Ty::Of(name.clone(), args),
        };
        Some(match kind(inner.next) {
            Some(TokenKind::Greater) => plain(ty, inner.next + 1),
            Some(TokenKind::GreaterEqual) => Written {
                ty,
                next: inner.next + 1,
                equals: true,
            },
            _ => plain(ty, inner.next),
        })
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
        Some(ty) => format!("{name}: {}", ty.written()),
        None => name.to_string(),
    }
}

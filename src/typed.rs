//! A program after the checker. Every name is found and every value has
//! its type, so the code generator decides nothing.
//!
//! A value is a row of reals. An `R` is 1 of them, a struct is the reals
//! of its fields one after another, and a call that gives no value has
//! none. So a field of a value is a part of its row. An enum is the number
//! of its case, then the reals of the values of the case, and as many more
//! as its biggest case needs. Each case starts at the same place, so the
//! values of 1 case lie where the values of another lie in another value.
//!
//! An array, a dictionary and a text are 1 real each: the bits of the
//! address of their memory, which counts the values that use it. A handle
//! is 1 real with the bits of a C pointer, which nothing counts.
//!
//! A whole number is 1 real too, which holds its 64 bits. One of fewer
//! bits is kept as the same number of 64 bits, and one of 128 bits takes
//! 2 reals, the low half first. An `F32` is kept as the `R` of the same
//! value.

use std::ops::Range;

use crate::{
    ast::{BOOL, BinaryOp, Comparison, Logic, OPTION, TEXT, function_type},
    error::{Pos, Unit},
    number::{Whole, name_of},
};

#[derive(Clone, Copy, PartialEq, Eq, Hash)]
pub enum Type {
    /// A real number of 64 bits, `R`.
    Real,
    /// A real number of 32 bits, `F32`.
    Float32,
    /// A whole number, like `Z` or `U8`.
    Whole(Whole),
    /// `true` or `false`, 1 real that is 1 or 0.
    Bool,
    /// A text, which never changes.
    Text,
    /// What a call gives that gives no value.
    Unit,
    /// A struct by its place in the list of structs.
    Struct(usize),
    /// An array by the place of its element type in `Program::arrays`.
    Array(usize),
    /// A dictionary by the place of its key and value types in
    /// `Program::dicts`.
    Dict(usize),
    /// A function as a value, by the place of what it takes and gives in
    /// `Program::callables`. It is 1 real: the bits of the address of
    /// its memory, which holds its code and a copy of each name of the
    /// code around it that it uses, and counts the values that use it.
    Function(usize),
    /// A handle type of an `import C` block, by its place in
    /// `Program::handles`.
    Handle(usize),
    /// What a value is while the checker has not found it yet, like what a
    /// function gives whose body it did not read so far. No checked
    /// program holds one.
    Unknown,
    /// A written number whose type no use has settled yet, by its number
    /// in the read that looks for the types of the written numbers. No
    /// checked program holds one.
    Open(u32),
}

impl Type {
    pub fn is_number(self) -> bool {
        matches!(self, Self::Real | Self::Float32 | Self::Whole(_))
    }
}

pub struct Program {
    pub structs: Vec<Struct>,
    pub functions: Vec<Function>,
    /// The place of `main` in the list of functions. None for a library,
    /// which has no `main`.
    pub main: Option<usize>,
    /// The element type of each array type.
    pub arrays: Vec<Type>,
    /// The key type and the value type of each dictionary type.
    pub dicts: Vec<(Type, Type)>,
    /// The type of each number a function writes, with its place. An
    /// editor shows the types of the names by it.
    pub numbers: Vec<(Pos, Type)>,
    /// The types of the values each function type takes, and the type of
    /// what it gives.
    pub callables: Vec<(Vec<Type>, Type)>,
    pub handles: Vec<Handle>,
}

pub struct Handle {
    pub name: String,
    pub unit: Unit,
}

impl Program {
    /// A type as the source writes it, like `[R]`, `Pair<R>` or `R -> R`.
    pub fn written(&self, ty: Type) -> String {
        match ty {
            Type::Real | Type::Float32 | Type::Whole(_) => name_of(ty).unwrap_or_default(),
            Type::Bool => BOOL.to_string(),
            Type::Text => TEXT.to_string(),
            Type::Array(at) => format!("[{}]", self.written(self.arrays[at])),
            Type::Dict(at) => {
                let (key, value) = self.dicts[at];
                format!("[{}: {}]", self.written(key), self.written(value))
            }
            Type::Function(at) => {
                let (takes, gives) = &self.callables[at];
                let one = matches!(takes.as_slice(), [only] if !matches!(only, Type::Function(_)));
                let taken: Vec<String> = takes.iter().map(|ty| self.written(*ty)).collect();
                function_type(&taken, one, &self.written(*gives))
            }
            Type::Handle(at) => self.handles[at].name.clone(),
            Type::Struct(index) => {
                let item = &self.structs[index];
                match item.of {
                    Some(of) if item.name == OPTION && item.unit == Unit::Std => {
                        format!("{}?", self.written(of))
                    }
                    Some(Type::Unit | Type::Unknown) | None => item.name.clone(),
                    Some(of) => format!("{}<{}>", item.name, self.written(of)),
                }
            }
            Type::Unit | Type::Unknown | Type::Open(_) => String::new(),
        }
    }
}

#[derive(Clone, Copy, PartialEq, Eq)]
pub enum CKind {
    Real,
    Single,
    Whole(Whole),
    Bool,
    /// A `char *`, NULL for `None` when `optional`.
    Text {
        optional: bool,
    },
    Handle {
        optional: bool,
    },
}

/// None for a type C has no value for.
pub fn c_kind(structs: &[Struct], ty: Type) -> Option<CKind> {
    Some(match ty {
        Type::Real => CKind::Real,
        Type::Float32 => CKind::Single,
        Type::Whole(whole) if !whole.wide() => CKind::Whole(whole),
        Type::Bool => CKind::Bool,
        Type::Text => CKind::Text { optional: false },
        Type::Handle(_) => CKind::Handle { optional: false },
        Type::Struct(index) => {
            let item = &structs[index];
            if item.name != OPTION || item.unit != Unit::Std {
                return None;
            }
            match item.of? {
                Type::Text => CKind::Text { optional: true },
                Type::Handle(_) => CKind::Handle { optional: true },
                _ => return None,
            }
        }
        _ => return None,
    })
}

/// A struct, or an enum, which has cases and no fields.
pub struct Struct {
    pub name: String,
    pub fields: Vec<Field>,
    pub cases: Vec<Case>,
    /// Whose struct it is. A copy of a template struct is of the unit of
    /// its template.
    pub unit: Unit,
    /// The type of the `T` of a copy of a template struct. None for a
    /// struct that is no template.
    pub of: Option<Type>,
    /// Its method `text`, by its place in the list of functions, when it
    /// takes no value and gives a `Text`. `print` and a text with values
    /// in braces write the struct with it.
    pub text: Option<usize>,
}

pub struct Field {
    pub name: String,
    pub ty: Type,
}

/// A case of an enum. Its number in the value is its place in the list.
pub struct Case {
    pub name: String,
    pub data: Vec<Type>,
}

pub struct Function {
    /// The name of the function in the object file.
    pub symbol: String,
    /// Where the source names the function. A copy of a template stands
    /// at the place of its template.
    pub pos: Pos,
    /// The type of each local. The parameters come first, and the first
    /// one of a method is its `self`.
    pub locals: Vec<Type>,
    pub params: usize,
    pub result: Type,
    /// A method that changes its struct. It gives the changed `self` back
    /// in front of its result.
    pub changing: bool,
    /// None for a function of the C library, `symbol` is its C name then,
    /// and for a function whose code only a library file holds.
    pub body: Option<Block>,
    /// The machine code of the function is in a library file or in the C
    /// library. A build calls it there and does not make it again.
    pub ready: bool,
    /// The function is a part of the unit that is built, and no copy of a
    /// template. A library gives it to its users under its symbol.
    pub shared: bool,
    /// The function is a value: its first local is the value itself, and
    /// these locals are the names of the code around it that it uses.
    /// They get their values from the memory of the value, in this order.
    /// None for a function that is called by its name.
    pub captures: Option<Vec<usize>>,
    pub foreign: Option<Foreign>,
    /// A function of a file of the standard library that a build makes
    /// only when its code calls it.
    pub on_use: bool,
}

#[derive(Clone)]
pub struct Foreign {
    /// None for the C library of the system.
    pub library: Option<String>,
    /// For each parameter, whether C gives a value back through it.
    pub outs: Vec<bool>,
    /// For each parameter, then for the result: a `CText`, which is never
    /// freed.
    pub kept: Vec<bool>,
    /// What frees a `Text` the function gives. None for `free`.
    pub frees: Option<String>,
}

/// The statements of a `{ }` and the value it ends with.
#[derive(Clone, Default)]
pub struct Block {
    pub steps: Vec<Statement>,
    pub tail: Option<Box<Expr>>,
}

impl Block {
    /// The type of the value the block gives.
    pub fn ty(&self) -> Type {
        self.tail.as_ref().map_or(Type::Unit, |tail| tail.ty)
    }
}

#[derive(Clone)]
pub enum Statement {
    /// A new value for a local or for a part of it.
    Set {
        place: Place,
        value: Expr,
    },
    Run(Expr),
    /// The body runs again and again while the condition, a `Bool`, holds.
    While {
        condition: Expr,
        body: Block,
    },
    /// The body runs once for each value of the local `counter`, from
    /// `from` up to `to` in steps of 1. Both ends are computed once,
    /// before the first step.
    For {
        counter: usize,
        from: Expr,
        to: Expr,
        body: Block,
    },
    /// The body runs once for each element of the array `list`, which is
    /// computed once. The local `element` holds the element of the step.
    Each {
        element: usize,
        list: Expr,
        body: Block,
    },
    /// Leaves the innermost loop.
    Break,
    /// Goes on with the next step of the innermost loop.
    Continue,
    /// Leaves the function at once, with this value when it gives one.
    Return(Option<Expr>),
    /// The `?` behind a value, which the local `held` keeps: a value that
    /// is not the first case of its enum, an `Err` or a `None`, leaves
    /// the function. The function gives that `Err` or a `None` then.
    /// `option` says the value is an `Option`. With `stops` the function
    /// is `main`, which has no caller: the program tells the reason of
    /// the `Err` and ends.
    Bail {
        held: usize,
        option: bool,
        stops: bool,
    },
}

/// A local, or a part inside it: some of the reals of the local. With
/// `hops` the reals hold an array or a dictionary, and the place is an
/// element or a value inside it, maybe deeper still.
#[derive(Clone)]
pub struct Place {
    pub local: usize,
    pub reals: Range<usize>,
    pub hops: Vec<Hop>,
    /// The type of the value at the place.
    pub ty: Type,
}

/// 1 step of a place into the memory of an array or a dictionary: to the
/// element at an index, or to the value of a key, then to some of its
/// reals.
#[derive(Clone)]
pub struct Hop {
    pub into: Inside,
    pub reals: Range<usize>,
    /// The reals are the whole element or value. A new value for the
    /// whole value of a key adds the key when the dictionary has none.
    pub whole: bool,
}

#[derive(Clone)]
pub enum Inside {
    /// An element of an array, by its index.
    Element(Expr),
    /// The value of a key of a dictionary.
    Value(Expr),
}

#[derive(Clone)]
pub struct Expr {
    pub kind: ExprKind,
    pub ty: Type,
}

#[derive(Clone)]
pub enum ExprKind {
    /// A real number, a `Bool` as 1 or 0, or the number of a case.
    Number(f64),
    /// A whole number by its bits, in as many bits as its type has.
    Whole(u128),
    /// The same number in another number type, the one of this value. A
    /// change that can lose something stops the program when it does.
    Convert(Box<Expr>),
    /// A function as a value: the function with this symbol, and a copy
    /// of each name of the code around it that it uses.
    Closure {
        symbol: String,
        captures: Vec<Expr>,
    },
    /// A call of a function that a value holds.
    CallValue {
        function: Box<Expr>,
        args: Vec<Expr>,
    },
    /// A bit operation of 2 whole numbers. The 2 sides of `and`, `or` and
    /// `xor` are of the type of this value. A shift moves the left one
    /// by the right one, a whole number of any type.
    Bits {
        op: BitOp,
        left: Box<Expr>,
        right: Box<Expr>,
    },
    /// `not` of a whole number: each of its bits turned around.
    Flip(Box<Expr>),
    Local(usize),
    /// A field: some of the reals of the value it is read from.
    Part {
        base: Box<Expr>,
        reals: Range<usize>,
    },
    Negate(Box<Expr>),
    Binary {
        op: BinaryOp,
        left: Box<Expr>,
        right: Box<Expr>,
    },
    /// A struct value. The fields stand in the order of the source, each
    /// with the place of its first real in the struct.
    Literal(Vec<(usize, Expr)>),
    Call {
        function: usize,
        /// The `self` of a method is the first one.
        args: Vec<Expr>,
        /// Where the changed `self` of a changing method goes after the call.
        changed: Option<Place>,
    },
    /// A call of a C function. `args` are the values of the parameters
    /// that C does not give back through, `outs` the places of the others,
    /// each in their order.
    Foreign {
        function: usize,
        args: Vec<Expr>,
        outs: Vec<Place>,
    },
    Print(Box<Expr>),
    /// `print` of a text in quotes with no value in braces, which ends
    /// the line too.
    PrintText(String),
    /// A text in quotes with no value in braces.
    Text(String),
    /// A text in quotes with values in braces, like `"total {sum}"`. Each
    /// value is written the way `print` writes it.
    Format(Vec<Piece>),
    /// Statements and the value they end with, as 1 value.
    Block(Block),
    /// Only 1 of the 2 blocks runs, and its value is the value of the
    /// whole. The condition is a `Bool`.
    If {
        condition: Box<Expr>,
        then: Block,
        otherwise: Block,
    },
    /// A chain of comparisons, which holds when each pair of neighbors
    /// does. Each value is computed once, and the chain stops at the first
    /// pair that does not hold. The values are numbers, or `Bool` values
    /// for `==` and `!=`.
    Compare {
        first: Box<Expr>,
        links: Vec<(Comparison, Expr)>,
    },
    Not(Box<Expr>),
    /// The right value is computed only when the left one does not tell
    /// the answer.
    Logic {
        op: Logic,
        left: Box<Expr>,
        right: Box<Expr>,
    },
    /// An array value with these elements.
    Array(Vec<Expr>),
    /// A dictionary value with these keys and values.
    Dict(Vec<(Expr, Expr)>),
    /// The element of an array at an index.
    Element {
        base: Box<Expr>,
        index: Box<Expr>,
    },
    /// The value of a key of a dictionary.
    Value {
        base: Box<Expr>,
        key: Box<Expr>,
    },
    /// A built in method of an array, a dictionary or a text, which is
    /// the first value, or a file function.
    Builtin {
        op: Builtin,
        args: Vec<Expr>,
        /// Where the changed array or dictionary goes after a method that
        /// changes it.
        changed: Option<Place>,
    },
}

#[derive(Clone, Copy, PartialEq, Eq)]
pub enum Builtin {
    /// How many elements or keys: `count`.
    Count,
    /// `is_empty`.
    Empty,
    /// `append(v)` of an array, which changes it.
    Append,
    /// `+` of 2 arrays: the elements of both.
    Join,
    /// `keys` of a dictionary: an array of its keys.
    Keys,
    /// `contains(k)` of a dictionary.
    Contains,
    /// `get(k)` of a dictionary: the value as an `Option`.
    Get,
    /// `remove(k)` of a dictionary, which changes it.
    Remove,
    Text(TextOp),
    File(FileOp),
    Array(ArrayOp),
    /// `random`: a real number from 0 up to 1. It takes no value.
    Random,
    /// `seed(n)`: the numbers of `random` start again from a whole number.
    Seed,
    Time(TimeOp),
}

/// A built in function of time.
#[derive(Clone, Copy, PartialEq, Eq)]
pub enum TimeOp {
    /// `clock`: the seconds of a clock that only goes on, as an `R`. It
    /// is good for the time between 2 points alone.
    Clock,
    /// `sleep(seconds)`: waits.
    Sleep,
    /// `now`: the `Time` of now, on the clock of this place.
    Now,
    /// `time(year, month, day, hour, minute, second)`: the `Time` of a
    /// date, on the clock of this place.
    Local,
}

impl TimeOp {
    pub const ALL: [Self; 4] = [Self::Clock, Self::Sleep, Self::Now, Self::Local];

    /// The function a name means, None for any other name.
    pub fn named(name: &str) -> Option<Self> {
        Self::ALL.into_iter().find(|op| op.name() == name)
    }

    /// The name a program calls it by.
    pub fn name(self) -> &'static str {
        match self {
            Self::Clock => "clock",
            Self::Sleep => "sleep",
            Self::Now => "now",
            Self::Local => "time",
        }
    }

    /// The names of the values it takes. One that takes none is called
    /// with no `()`.
    pub fn params(self) -> &'static [&'static str] {
        match self {
            Self::Clock | Self::Now => &[],
            Self::Sleep => &["seconds"],
            Self::Local => &["year", "month", "day", "hour", "minute", "second"],
        }
    }

    /// The type of each value it takes.
    pub fn takes(self) -> Type {
        match self {
            Self::Sleep => Type::Real,
            Self::Clock | Self::Now | Self::Local => Type::Whole(Whole::Z),
        }
    }
}

/// A built in method of an array, which is the first value.
#[derive(Clone, Copy, PartialEq, Eq)]
pub enum ArrayOp {
    /// `remove(index)`, which changes the array.
    Remove,
    /// `insert(index, value)`, which changes the array.
    Insert,
    /// `pop()`: takes the last element off the array and gives it as an
    /// `Option`.
    Pop,
    Contains,
    /// `index_of(value)`: the index of the first such element, as a `Z?`.
    IndexOf,
    /// `slice(from, to)`: the elements from an index to another, both in.
    Slice,
    /// A new array with the elements in their order, the smallest first.
    Sorted,
    Reversed,
    First,
    Last,
    /// `map(f)`: an array of what a function gives for each element.
    Map,
    /// `filter(f)`: the elements a function says `true` for.
    Filter,
    /// `sorted_by(f)`: a new array in the order of a function, which says
    /// if its first value goes in front of its second.
    SortedBy,
    /// `find(f)`: the first element a function says `true` for.
    Find,
    Any,
    All,
    /// `fold(start, f)`: 1 value made from all elements. The function
    /// takes the value so far and an element and gives the next value.
    Fold,
    /// `join(sep)` of an array of texts: 1 text.
    Join,
}

impl ArrayOp {
    /// The methods a program calls with no `()`.
    pub const MEMBERS: [Self; 4] = [Self::Sorted, Self::Reversed, Self::First, Self::Last];
    /// The methods a program calls with `()`.
    pub const METHODS: [Self; 14] = [
        Self::Remove,
        Self::Insert,
        Self::Pop,
        Self::Contains,
        Self::IndexOf,
        Self::Slice,
        Self::Map,
        Self::Filter,
        Self::SortedBy,
        Self::Find,
        Self::Any,
        Self::All,
        Self::Fold,
        Self::Join,
    ];

    /// The method a name means among `ops`.
    pub fn named(ops: &[Self], name: &str) -> Option<Self> {
        ops.iter().copied().find(|op| op.name() == name)
    }

    /// The name a program calls it by.
    pub fn name(self) -> &'static str {
        match self {
            Self::Remove => "remove",
            Self::Insert => "insert",
            Self::Pop => "pop",
            Self::Contains => "contains",
            Self::IndexOf => "index_of",
            Self::Slice => "slice",
            Self::Sorted => "sorted",
            Self::Reversed => "reversed",
            Self::First => "first",
            Self::Last => "last",
            Self::Map => "map",
            Self::Filter => "filter",
            Self::SortedBy => "sorted_by",
            Self::Find => "find",
            Self::Any => "any",
            Self::All => "all",
            Self::Fold => "fold",
            Self::Join => "join",
        }
    }
}

#[derive(Clone, Copy, PartialEq, Eq)]
pub enum BitOp {
    And,
    Or,
    Xor,
    ShiftLeft,
    ShiftRight,
}

/// A piece of a text with values in braces.
#[derive(Clone)]
pub enum Piece {
    Letters(String),
    Value(Expr),
}

/// A built in method of a text, or a sign between 2 texts.
#[derive(Clone, Copy, PartialEq, Eq)]
pub enum TextOp {
    /// How many letters: `count`.
    Count,
    /// `is_empty`.
    Empty,
    /// The number the text is, as an `R?`: `number`.
    Number,
    Lines,
    Words,
    Trim,
    /// `split(sep)`.
    Split,
    Contains,
    StartsWith,
    EndsWith,
    /// `+` of 2 texts.
    Join,
}

impl TextOp {
    /// The methods a program calls with no `()`.
    pub const MEMBERS: [Self; 6] = [
        Self::Count,
        Self::Empty,
        Self::Number,
        Self::Lines,
        Self::Words,
        Self::Trim,
    ];
    /// The methods that take 1 text in `()`.
    pub const METHODS: [Self; 4] = [
        Self::Split,
        Self::Contains,
        Self::StartsWith,
        Self::EndsWith,
    ];

    /// The name a program calls it by.
    pub fn name(self) -> &'static str {
        match self {
            Self::Count => "count",
            Self::Empty => "is_empty",
            Self::Number => "number",
            Self::Lines => "lines",
            Self::Words => "words",
            Self::Trim => "trim",
            Self::Split => "split",
            Self::Contains => "contains",
            Self::StartsWith => "starts_with",
            Self::EndsWith => "ends_with",
            Self::Join => "+",
        }
    }
}

/// A file function of the standard library. Its values are texts: paths,
/// and the text that goes into a file.
#[derive(Clone, Copy, PartialEq, Eq)]
pub enum FileOp {
    Read,
    Write,
    Append,
    Exists,
    Remove,
    ReadFolder,
    MakeFolder,
    RemoveFolder,
    FolderExists,
    Rename,
    Copy,
}

/// What a file function gives.
#[derive(Clone, Copy, PartialEq, Eq)]
pub enum Gives {
    Bool,
    /// A bare `Result`, whose `Ok` holds no value.
    Done,
    /// A `Result<Text>`.
    Text,
    /// A `Result<[Text]>`.
    Texts,
}

impl FileOp {
    pub const ALL: [Self; 11] = [
        Self::Read,
        Self::Write,
        Self::Append,
        Self::Exists,
        Self::Remove,
        Self::ReadFolder,
        Self::MakeFolder,
        Self::RemoveFolder,
        Self::FolderExists,
        Self::Rename,
        Self::Copy,
    ];

    /// The function a name means, None for any other name.
    pub fn named(name: &str) -> Option<Self> {
        Self::ALL.into_iter().find(|op| op.name() == name)
    }

    /// The name a program calls it by.
    pub fn name(self) -> &'static str {
        match self {
            Self::Read => "read_file",
            Self::Write => "write_file",
            Self::Append => "append_file",
            Self::Exists => "file_exists",
            Self::Remove => "remove_file",
            Self::ReadFolder => "read_folder",
            Self::MakeFolder => "make_folder",
            Self::RemoveFolder => "remove_folder",
            Self::FolderExists => "folder_exists",
            Self::Rename => "rename",
            Self::Copy => "copy_file",
        }
    }

    /// The names of the values it takes, each a `Text`.
    pub fn params(self) -> &'static [&'static str] {
        match self {
            Self::Write | Self::Append => &["path", "text"],
            Self::Rename | Self::Copy => &["from", "to"],
            Self::Read
            | Self::Exists
            | Self::Remove
            | Self::ReadFolder
            | Self::MakeFolder
            | Self::RemoveFolder
            | Self::FolderExists => &["path"],
        }
    }

    pub fn gives(self) -> Gives {
        match self {
            Self::Exists | Self::FolderExists => Gives::Bool,
            Self::Read => Gives::Text,
            Self::ReadFolder => Gives::Texts,
            Self::Write
            | Self::Append
            | Self::Remove
            | Self::MakeFolder
            | Self::RemoveFolder
            | Self::Rename
            | Self::Copy => Gives::Done,
        }
    }
}

/// How many reals a value of a type holds.
pub fn size(structs: &[Struct], ty: Type) -> usize {
    match ty {
        Type::Whole(whole) if whole.wide() => 2,
        Type::Real
        | Type::Float32
        | Type::Whole(_)
        | Type::Bool
        | Type::Text
        | Type::Array(_)
        | Type::Dict(_)
        | Type::Function(_)
        | Type::Handle(_)
        | Type::Open(_) => 1,
        Type::Unit | Type::Unknown => 0,
        Type::Struct(index) => {
            let item = &structs[index];
            if item.cases.is_empty() {
                return item
                    .fields
                    .iter()
                    .map(|field| size(structs, field.ty))
                    .sum();
            }
            let biggest = item
                .cases
                .iter()
                .map(|case| case.data.iter().map(|ty| size(structs, *ty)).sum())
                .max();
            1 + biggest.unwrap_or(0)
        }
    }
}

/// The reals of a field inside the reals of its struct.
pub fn part(structs: &[Struct], owner: usize, field: usize) -> Range<usize> {
    let fields = &structs[owner].fields;
    let start: usize = fields[..field]
        .iter()
        .map(|before| size(structs, before.ty))
        .sum();
    start..start + size(structs, fields[field].ty)
}

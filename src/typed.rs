//! A program after the checker. Every name is found and every value has
//! its type, so the code generator decides nothing.
//!
//! A value is a row of parts, each a number of the machine, see `layout`.
//! A number is 1 part, a struct is the parts of its fields one after
//! another, and a call that gives no value has none. So a field of a value
//! is a range of its parts. An enum is the number of its case, then the
//! parts of each case one after another, and an `Option` whose value has a
//! spare value is the parts of its value alone.
//!
//! An array, a dictionary, a text, a function value, a heap and a `Weak`
//! are 1 part each: the address of their memory. A handle is the address
//! C gave, which nothing counts.

pub mod heap;

use std::ops::Range;

use self::heap::HeapOp;
use crate::{
    ast::{BOOL, BinaryOp, Comparison, HEAP, Logic, OPTION, TEXT, VOID, WEAK, function_type},
    check::Facts,
    error::{Origin, Pos, Unit},
    layout,
    meta::{Known, Meta},
    number::{Whole, name_of},
};

#[derive(Clone, Copy, PartialEq, Eq, Hash)]
pub enum Type {
    /// A real number of 64 bits, `F64`.
    Real,
    /// A real number of 32 bits, `F32`.
    Float32,
    /// A whole number, like `I64` or `U8`.
    Whole(Whole),
    /// `true` or `false`, 1 byte that is 1 or 0.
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
    /// `Program::callables`. It is the address of its memory, which holds
    /// its code and a copy of each name of the code around it that it
    /// uses, and counts the values that use it.
    Function(usize),
    /// A value with 1 owner in a block of its own, by the place of the
    /// type of the value in `Program::heaps`.
    Heap(usize),
    /// A value that points to the block of a heap but does not own it, by
    /// the place of the type of the value in `Program::heaps`.
    Weak(usize),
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
    /// A value that describes the code, like a field of a struct. The
    /// checker knows each such value, and the program never holds one.
    Meta(Meta),
    /// The types of a copy of a template with more than 1 type name, by
    /// their place in the list of the checker. It is the key of the copy,
    /// no value has it.
    Args(usize),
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
    /// which has no `main`, and for a build of the tests.
    pub main: Option<usize>,
    /// The tests a build of the tests runs, in the order of the source.
    /// None for any other build.
    pub tests: Option<Vec<Test>>,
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
    /// The type of the value of each heap type, which `Type::Heap` and
    /// `Type::Weak` name.
    pub heaps: Vec<Type>,
    /// What the checker found on its own, which explicit code writes out.
    pub facts: Facts,
    /// Every constant the code sees, in the order of the checker.
    pub constants: Vec<Constant>,
}

/// A constant of the source.
pub struct Constant {
    pub name: String,
    pub pos: Pos,
    /// The line its value ends on, from 1.
    pub last_line: usize,
}

/// A test of a build of the tests.
pub struct Test {
    pub name: String,
    /// The place of its code in the list of functions.
    pub function: usize,
}

pub struct Handle {
    pub name: String,
    pub unit: Unit,
    /// The type C gives it, like `sqlite3 *`.
    pub c_type: String,
    /// The headers of its `import C` block, which declare its C type.
    pub headers: Vec<String>,
}

impl Program {
    /// A type as the source writes it, like `[F64]`, `Pair<F64>` or `F64 -> F64`.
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
            Type::Heap(at) => format!("{HEAP}<{}>", self.written(self.heaps[at])),
            Type::Weak(at) => format!("{WEAK}<{}>", self.written(self.heaps[at])),
            Type::Meta(meta) => meta.name().to_string(),
            Type::Struct(index) => {
                let item = &self.structs[index];
                match item.of.as_slice() {
                    [of] if item.name == OPTION && item.unit == Unit::Std => {
                        format!("{}?", self.written(*of))
                    }
                    [] | [Type::Unit | Type::Unknown] => item.name.clone(),
                    types => {
                        let written: Vec<String> = types
                            .iter()
                            .map(|ty| match ty {
                                Type::Unit => VOID.to_string(),
                                _ => self.written(*ty),
                            })
                            .collect();
                        format!("{}<{}>", item.name, written.join(", "))
                    }
                }
            }
            Type::Unit | Type::Unknown | Type::Open(_) | Type::Args(_) => String::new(),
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
        /// Its place in `Program::handles`.
        at: usize,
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
        Type::Handle(at) => CKind::Handle {
            optional: false,
            at,
        },
        Type::Struct(index) => {
            let item = &structs[index];
            if item.name != OPTION || item.unit != Unit::Std {
                return None;
            }
            match item.of.first()? {
                Type::Text => CKind::Text { optional: true },
                Type::Handle(at) => CKind::Handle {
                    optional: true,
                    at: *at,
                },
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
    /// The Hilen file of its definition, the one of its template for a copy.
    pub origin: Origin,
    /// The types of the type names of a copy of a template struct, in
    /// their order. Empty for a struct that is no template.
    pub of: Vec<Type>,
    /// Its method `text`, by its place in the list of functions, when it
    /// takes no value and gives a `Text`. `print` and a text with values
    /// in braces write the struct with it.
    pub text: Option<usize>,
    /// The struct has a `drop`, so its value has 1 more part behind its
    /// fields: 1 while the value is there, and 0 when it moved away or
    /// never got one. The `drop` runs only for a value that is there.
    pub live: bool,
    /// Its method `drop`, by its place in the list of functions, which runs
    /// when a value of it is dropped, before its fields are.
    pub drop: Option<usize>,
    /// Its method `copy`, which runs on each copy of a value of it, after
    /// its fields are counted up. A struct with a `drop` and no `copy`
    /// moves and is never copied.
    pub copy: Option<usize>,
    /// Its own `==` and `<` with a value of its type, and its method
    /// `hash`, by their places in the list of functions. A compare, an
    /// order and a hash of the standard library use them. A struct with
    /// no `==` of its own is compared field by field.
    pub same: Option<usize>,
    pub less: Option<usize>,
    pub hash: Option<usize>,
    /// The fields of the parent come first, so the parts of the fields of
    /// the parent are the first parts of the struct.
    pub parent: Option<usize>,
    /// Where the source writes it: its first line, with its file, and the
    /// line of its `}`. None for a struct that hilen makes, like a builder.
    pub written: Option<(Pos, usize)>,
}

#[derive(Clone)]
pub struct Field {
    pub source: Option<Pos>,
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
    /// The name a function written in place is given to, which names it
    /// in the C.
    pub label: Option<String>,
    /// Where the source names the function. A copy of a template stands
    /// at the place of its template.
    pub pos: Pos,
    /// The type of each local. The parameters come first, and the first
    /// one of a method is its `self`.
    pub locals: Vec<Type>,
    /// The name of each local, as the source writes it, for C mode.
    pub names: Vec<String>,
    pub params: usize,
    pub changed_params: Vec<usize>,
    pub taking: Vec<usize>,
    /// The locals that read a value where it stays, like the element of a
    /// loop. The function never drops them.
    pub lent: Vec<usize>,
    /// The locals a block of the body declares. They drop where the code
    /// leaves their block, so the end of the function has none of them
    /// left to drop.
    pub dropped: Vec<usize>,
    pub result: Type,
    pub method_of: Option<usize>,
    pub struct_method: bool,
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
    /// The C function of the standard library that a body of `{ import C }`
    /// calls.
    pub import_c: Option<String>,
    /// A function of a file of the standard library that a build makes
    /// only when its code calls it.
    pub asynchronous: bool,
    pub on_use: bool,
}

impl Function {
    pub fn mutates(&self, at: usize) -> bool {
        self.captures.is_none()
            && !self.asynchronous
            && self.changed_params.contains(&at)
            && !self.taking.contains(&at)
    }

    /// The function drops the value of the local at `at` when it leaves:
    /// every local but a parameter the caller still holds.
    pub fn owns(&self, at: usize) -> bool {
        !self.lent.contains(&at) && (at >= self.params || self.taking.contains(&at))
    }

    /// The function drops the local at `at` when it leaves, and no block
    /// dropped it before.
    pub fn drops_last(&self, at: usize) -> bool {
        self.owns(at) && !self.dropped.contains(&at)
    }
}

#[derive(Clone)]
pub struct Foreign {
    /// None for the C library of the system.
    pub library: Option<String>,
    /// The headers of its `import C` block, which declare it.
    pub headers: Vec<String>,
    /// A constant of C, which C reads with no call.
    pub constant: bool,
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
    /// The locals the block declares, in their order. Each one drops at
    /// the end of the block, after its value.
    pub drops: Vec<usize>,
    /// Where the steps of the block stand in the source, for C mode. None
    /// for a block the checker makes.
    pub lines: Option<Box<StepLines>>,
}

/// The lines of the source the steps of a block stand on, from 1.
#[derive(Clone, Default)]
pub struct StepLines {
    /// The line of each step. A step behind the last one listed has none.
    pub steps: Vec<usize>,
    /// The line of the value the block ends with.
    pub tail: Option<usize>,
    /// The line of the `}` that ends the block, where its drops stand.
    pub end: Option<usize>,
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
        /// The first value of a new local. The local holds its zero then,
        /// so no old value is dropped.
        first: bool,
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
        inclusive: bool,
        body: Block,
    },
    /// The body runs once for each element of the array `list`, which is
    /// computed once. The local `element` holds the element of the step.
    Each {
        consuming: bool,
        element: usize,
        list: Expr,
        body: Block,
    },
    /// A loop over an array the checker knows: 1 body for each element,
    /// one after another. `break` and `continue` work as in any loop.
    Unrolled(Vec<Block>),
    /// Leaves the innermost loop. The locals of the blocks it leaves drop
    /// first, in the order of their blocks from the inside out.
    Break(Vec<usize>),
    /// Goes on with the next step of the innermost loop, with the drops of
    /// a `break`.
    Continue(Vec<usize>),
    /// Leaves the function at once, with this value when it gives one. The
    /// locals of the blocks around drop after the value, from the inside
    /// out.
    Return(Option<Expr>, Vec<usize>),
    /// The `?` behind a value, which the local `held` keeps: a value that
    /// is not the first case of its enum, an `Err` or a `None`, leaves
    /// the function. The function gives that `Err` or a `None` then.
    /// `option` says the value is an `Option`. With `stops` the function
    /// is `main`, which has no caller: the program tells the reason of
    /// the `Err` and ends. A way out drops the locals of the blocks around
    /// first, like a `return`.
    Bail {
        held: usize,
        option: bool,
        stops: bool,
        drops: Vec<usize>,
    },
}

/// A local, or a part inside it: some of the parts of the local. With
/// `hops` the parts hold an array or a dictionary, and the place is an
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
/// parts.
#[derive(Clone)]
pub struct Hop {
    pub into: Inside,
    /// The type of the element, the value or the value of the heap the
    /// step goes into, which says where its parts lie.
    pub of: Type,
    pub reals: Range<usize>,
    /// The parts are the whole element or value. A new value for the
    /// whole value of a key adds the key when the dictionary has none.
    pub whole: bool,
}

#[derive(Clone)]
pub enum Inside {
    /// An element of an array, by its index.
    Element(Expr),
    /// The value of a key of a dictionary.
    Value(Expr),
    /// The value of a heap, in its block, of the type `value`. `weak` says
    /// the step goes through a `Weak`, whose value can be gone. `unwrap` is
    /// the message of the `!` of an optional heap the step goes through,
    /// whose `None` has no block.
    Heap {
        weak: bool,
        value: Type,
        unwrap: Option<String>,
    },
}

#[derive(Clone)]
pub struct Expr {
    pub kind: ExprKind,
    pub ty: Type,
}

impl Expr {
    pub fn borrowed_branch(&self) -> bool {
        matches!(self.kind, ExprKind::Borrowed(..))
    }
}

#[derive(Clone)]
pub enum ExprKind {
    /// A real number, or a `Bool` as 1 or 0.
    Number(f64),
    /// A whole number by its bits, in as many bits as its type has.
    Whole(u128),
    /// The same number in another number type, the one of this value. A
    /// change that can lose something stops the program when it does.
    Convert(Box<Expr>),
    /// `x.clone()`: a copy of a value that moves, which shares nothing
    /// with it.
    Cloned(Box<Expr>),
    Borrowed(Box<Expr>, Pos),
    Mutable(Place),
    /// A part of the value of a local, like an element, which moves out of
    /// it from `place`. The rest of the value drops at once, and the local
    /// has no value after it.
    MovedOut {
        local: usize,
        part: Box<Expr>,
        place: Option<Place>,
    },
    /// A function as a value: the function with this symbol, and a copy
    /// of each name of the code around it that it uses. `lent` says of
    /// each copy that it reads the name where it stays, so the value never
    /// drops it.
    Closure {
        symbol: String,
        captures: Vec<Expr>,
        lent: Vec<bool>,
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
    /// A field: some of the parts of the value it is read from.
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
    /// with the place of its first part in the struct.
    Literal(Vec<(usize, Expr)>),
    /// The value of the case `case` of an enum, with the values the case
    /// holds.
    Variant {
        case: usize,
        values: Vec<Expr>,
    },
    /// The number of the case of a value of an enum, a `U32`.
    CaseOf(Box<Expr>),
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
    /// `print` or `eprint` of a value, which ends the line.
    Print(Box<Expr>, Out),
    /// `print` or `eprint` of a text in quotes with no value in braces,
    /// which ends the line too.
    PrintText(String, Out),
    /// `expect(condition)`: when the condition does not hold, `message`
    /// goes to stderr and the program ends. The message names the place
    /// and the code of the condition. A comparison adds the values it
    /// computed behind it.
    Expect {
        condition: Box<Expr>,
        message: String,
    },
    /// The `!` behind a value of an `Option` or a `Result`. The first
    /// case, the `Some` or the `Ok`, gives what it holds. Any other case
    /// writes `message` and then the value to stderr, and the program
    /// ends. `option` says the value is an `Option`, whose `None` is
    /// written in backticks.
    Unwrap {
        value: Box<Expr>,
        option: bool,
        message: String,
    },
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
    /// The arm of the case of an enum value runs, and its value is the
    /// value of the whole. Each arm has the number of its case, or none
    /// for `_`, which runs for every case no arm before it names. The arms
    /// name every case together.
    Match {
        value: Box<Expr>,
        arms: Vec<(Option<usize>, Block)>,
    },
    /// A chain of comparisons, which holds when each pair of neighbors
    /// does. Each value is computed once, and the chain stops at the first
    /// pair that does not hold. The values are numbers, texts, structs, or
    /// `Bool` values for `==` and `!=`.
    Compare {
        first: Box<Expr>,
        links: Vec<(Comparison, Expr)>,
        /// The function of the `==` or the `<` each link calls, which a
        /// method gives its meaning, like the one of a text. None for a
        /// link of numbers or of `Bool` values, and for 2 structs with no
        /// `==` of their own, which are compared field by field. Empty when
        /// no link calls one.
        calls: Vec<Option<usize>>,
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
    /// A value the checker knows. Only a text, a whole number, a `Bool`
    /// and an array of them reach the code generator.
    Known(Known),
    Heap(HeapOp),
    /// A number constant where its name stands, by its place in
    /// `Program::constants`, with its value. The C of its own file can
    /// name it, any other place computes the value.
    Constant {
        index: usize,
        value: Box<Expr>,
    },
}

/// Where `print` and `eprint` write.
#[derive(Clone, Copy, PartialEq, Eq)]
pub enum Out {
    Stdout,
    Stderr,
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

pub fn inherits(structs: &[Struct], child: usize, owner: usize) -> bool {
    let mut at = structs[child].parent;
    while let Some(parent) = at {
        if parent == owner {
            return true;
        }
        at = structs[parent].parent;
    }
    false
}

/// How many parts a value of a type holds.
pub fn size(structs: &[Struct], ty: Type) -> usize {
    layout::count(structs, ty)
}

/// The parts of a field inside the parts of its struct.
pub fn part(structs: &[Struct], owner: usize, field: usize) -> Range<usize> {
    let fields = &structs[owner].fields;
    let start: usize = fields[..field]
        .iter()
        .map(|before| size(structs, before.ty))
        .sum();
    start..start + size(structs, fields[field].ty)
}

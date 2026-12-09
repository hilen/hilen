//! A program after the checker. Every name is found and every value has
//! its type, so the code generator decides nothing.
//!
//! A value is a row of reals. An `R` is 1 of them, a struct is the reals
//! of its fields one after another, and a call that gives no value has
//! none. So a field of a value is a part of its row. An enum is the number
//! of its case, then the reals of the values of the case, and as many more
//! as its biggest case needs. Each case starts at the same place, so the
//! values of 1 case lie where the values of another lie in another value.

use std::ops::Range;

use crate::{
    ast::{BinaryOp, Comparison, Logic},
    error::{Pos, Unit},
};

#[derive(Clone, Copy, PartialEq, Eq, Hash)]
pub enum Type {
    Real,
    /// `true` or `false`, 1 real that is 1 or 0.
    Bool,
    /// What a call gives that gives no value.
    Unit,
    /// A struct by its place in the list of structs.
    Struct(usize),
    /// What a value is while the checker has not found it yet, like what a
    /// function gives whose body it did not read so far. No checked
    /// program holds one.
    Unknown,
}

pub struct Program {
    pub structs: Vec<Struct>,
    pub functions: Vec<Function>,
    /// The place of `main` in the list of functions. None for a library,
    /// which has no `main`.
    pub main: Option<usize>,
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
}

/// The statements of a `{ }` and the value it ends with.
#[derive(Default)]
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
    /// Leaves the innermost loop.
    Break,
    /// Goes on with the next step of the innermost loop.
    Continue,
}

/// A local, or a field inside it: some of the reals of the local.
pub struct Place {
    pub local: usize,
    pub reals: Range<usize>,
}

pub struct Expr {
    pub kind: ExprKind,
    pub ty: Type,
}

pub enum ExprKind {
    Number(f64),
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
    Print(Box<Expr>),
    /// `print` of a text, which ends the line too.
    PrintText(String),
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
}

/// How many reals a value of a type holds.
pub fn size(structs: &[Struct], ty: Type) -> usize {
    match ty {
        Type::Real | Type::Bool => 1,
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

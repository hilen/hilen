//! A program after the checker. Every name is found and every value has
//! its type, so the code generator decides nothing.
//!
//! A value is a row of reals. An `R` is 1 of them, a struct is the reals
//! of its fields one after another, and a call that gives no value has
//! none. So a field of a value is a part of its row.

use std::ops::Range;

use crate::ast::BinaryOp;

#[derive(Clone, Copy, PartialEq, Eq)]
pub enum Type {
    Real,
    /// What a call gives that gives no value.
    Unit,
    /// A struct by its place in the list of structs.
    Struct(usize),
}

pub struct Program {
    pub structs: Vec<Struct>,
    pub functions: Vec<Function>,
    /// The place of `main` in the list of functions.
    pub main: usize,
}

pub struct Struct {
    pub name: String,
    pub fields: Vec<Field>,
}

pub struct Field {
    pub name: String,
    pub ty: Type,
}

pub struct Function {
    /// The name of the function in the object file.
    pub symbol: String,
    /// The type of each local. The parameters come first, and the first
    /// one of a method is its `self`.
    pub locals: Vec<Type>,
    pub params: usize,
    pub result: Type,
    /// A method that changes its struct. It gives the changed `self` back
    /// in front of its result.
    pub changing: bool,
    pub body: Vec<Statement>,
    pub tail: Option<Expr>,
}

pub enum Statement {
    /// A new value for a local or for a part of it.
    Set {
        place: Place,
        value: Expr,
    },
    Run(Expr),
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
}

/// How many reals a value of a type holds.
pub fn size(structs: &[Struct], ty: Type) -> usize {
    match ty {
        Type::Real => 1,
        Type::Unit => 0,
        Type::Struct(index) => structs[index]
            .fields
            .iter()
            .map(|field| size(structs, field.ty))
            .sum(),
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

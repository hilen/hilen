use crate::error::Pos;

/// The name of the type of a real number.
pub const REAL: &str = "Real";

pub struct Program {
    pub functions: Vec<Function>,
}

pub struct Function {
    pub name: String,
    pub pos: Pos,
    pub params: Vec<Param>,
    pub result: Type,
    pub body: Block,
}

pub struct Param {
    pub name: String,
    pub pos: Pos,
}

#[derive(Clone, Copy, PartialEq, Eq)]
pub enum Type {
    Real,
    Unit,
}

pub struct Block {
    pub statements: Vec<Expr>,
    pub tail: Option<Expr>,
    pub end: Pos,
}

pub struct Expr {
    pub kind: ExprKind,
    pub pos: Pos,
}

pub enum ExprKind {
    Number(f64),
    Variable(String),
    Negate(Box<Expr>),
    Binary {
        op: BinaryOp,
        left: Box<Expr>,
        right: Box<Expr>,
    },
    Call {
        name: String,
        args: Vec<Expr>,
    },
}

pub enum BinaryOp {
    Add,
    Subtract,
    Multiply,
    Divide,
    Power,
}

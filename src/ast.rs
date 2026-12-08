use crate::error::Pos;

/// The name of the type of a real number.
pub const REAL: &str = "R";

pub struct Program {
    pub structs: Vec<Struct>,
    pub impls: Vec<Impl>,
    pub functions: Vec<Function>,
}

pub struct Struct {
    pub name: String,
    pub pos: Pos,
    pub fields: Vec<Binding>,
}

/// The methods of a struct.
pub struct Impl {
    pub target: TypeName,
    pub methods: Vec<Function>,
}

pub struct Function {
    pub name: String,
    pub pos: Pos,
    pub params: Vec<Binding>,
    pub result: Option<TypeName>,
    pub body: Block,
}

/// A name with its type: a field of a struct or a parameter of a function.
pub struct Binding {
    pub name: String,
    pub pos: Pos,
    pub ty: TypeName,
}

/// A type as the source names it, `R` or a struct.
pub struct TypeName {
    pub name: String,
    pub pos: Pos,
}

pub struct Block {
    pub statements: Vec<Statement>,
    pub tail: Option<Expr>,
    pub end: Pos,
}

pub enum Statement {
    /// A `let` or a `var`.
    Declare {
        mutable: bool,
        name: String,
        pos: Pos,
        ty: Option<TypeName>,
        value: Expr,
    },
    /// A new value for what stands in front of the `=`.
    Assign {
        target: Expr,
        pos: Pos,
        value: Expr,
    },
    Expr(Expr),
}

pub struct Expr {
    pub kind: ExprKind,
    pub pos: Pos,
}

pub enum ExprKind {
    Number(f64),
    Variable(String),
    /// The struct of a method as a whole.
    SelfValue,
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
    Field {
        base: Box<Expr>,
        name: String,
    },
    MethodCall {
        base: Box<Expr>,
        name: String,
        args: Vec<Expr>,
    },
    /// A struct value, like `Point { x: 3, y: 4 }`.
    Literal {
        name: String,
        fields: Vec<FieldInit>,
    },
}

pub struct FieldInit {
    pub name: String,
    pub pos: Pos,
    pub value: Expr,
}

#[derive(Clone, Copy)]
pub enum BinaryOp {
    Add,
    Subtract,
    Multiply,
    Divide,
    Power,
}

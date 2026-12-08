use crate::error::Pos;

/// The name of the type of a real number.
pub const REAL: &str = "R";
/// The struct of the standard library that a number like `4i` is.
pub const COMPLEX: &str = "C";

#[derive(Default)]
pub struct Program {
    pub structs: Vec<Struct>,
    pub impls: Vec<Impl>,
    pub functions: Vec<Function>,
    pub constants: Vec<Constant>,
}

pub struct Struct {
    pub name: String,
    pub pos: Pos,
    pub fields: Vec<Binding>,
}

/// The methods of a type.
pub struct Impl {
    pub target: TypeName,
    pub methods: Vec<Function>,
}

pub struct Function {
    /// A method that says what a sign does has the sign as its name,
    /// like `+`.
    pub name: String,
    pub pos: Pos,
    pub params: Vec<Binding>,
    /// The type behind a `->`. With none the body says what the function
    /// gives.
    pub result: Option<TypeName>,
    /// None for a function of the C library, which the standard library
    /// names with no body.
    pub body: Option<Block>,
}

/// A `let` outside every function.
pub struct Constant {
    pub name: String,
    pub pos: Pos,
    pub ty: Option<TypeName>,
    pub value: Expr,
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
    pub tail: Option<Box<Expr>>,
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
    /// An `if` with no `;` behind it and more code after it.
    Branch(Expr),
}

pub struct Expr {
    pub kind: ExprKind,
    pub pos: Pos,
}

pub enum ExprKind {
    Number(f64),
    /// A number with `i` right behind it, like `4i`.
    Imaginary(f64),
    Variable(String),
    /// The value a method is called on, as a whole.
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
    /// `if a < b { .. } else { .. }`. An `else if` is an `else` whose block
    /// holds only that `if`.
    If {
        condition: Box<Condition>,
        then: Block,
        otherwise: Option<Block>,
    },
}

pub struct FieldInit {
    pub name: String,
    pub pos: Pos,
    pub value: Expr,
}

/// What an `if` asks: how 2 numbers compare.
pub struct Condition {
    pub left: Expr,
    pub op: Comparison,
    pub right: Expr,
}

#[derive(Clone, Copy)]
pub enum Comparison {
    Equal,
    NotEqual,
    Less,
    LessEqual,
    Greater,
    GreaterEqual,
}

#[derive(Clone, Copy, PartialEq, Eq, Hash)]
pub enum BinaryOp {
    Add,
    Subtract,
    Multiply,
    Divide,
    Power,
}

impl BinaryOp {
    pub const ALL: [Self; 5] = [
        Self::Add,
        Self::Subtract,
        Self::Multiply,
        Self::Divide,
        Self::Power,
    ];

    /// The sign as the source writes it.
    pub fn sign(self) -> &'static str {
        match self {
            Self::Add => "+",
            Self::Subtract => "-",
            Self::Multiply => "*",
            Self::Divide => "/",
            Self::Power => "^",
        }
    }

    /// The sign as a word, for a name in the object file.
    pub fn word(self) -> &'static str {
        match self {
            Self::Add => "add",
            Self::Subtract => "sub",
            Self::Multiply => "mul",
            Self::Divide => "div",
            Self::Power => "pow",
        }
    }

    /// The sign a method is named by, None for a method with a name.
    pub fn of_sign(name: &str) -> Option<Self> {
        Self::ALL.into_iter().find(|op| op.sign() == name)
    }
}

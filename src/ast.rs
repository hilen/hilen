use std::ops::Range;

use crate::error::Pos;

/// The name of the type of a real number.
pub const REAL: &str = "R";
/// The struct of the standard library that a number like `4i` is.
pub const COMPLEX: &str = "C";
/// The name of the parameter of a function that takes 1 value. Its head
/// has only the type, like `double R { 2 * a }`.
pub const PARAM: &str = "a";
/// The type that stands for any type. A struct or a function that names
/// it is a template, and no struct can have the name.
pub const ANY: &str = "T";

#[derive(Default)]
pub struct Program {
    pub structs: Vec<Struct>,
    pub impls: Vec<Impl>,
    pub functions: Vec<Function>,
    pub constants: Vec<Constant>,
}

/// A struct, or an enum: a type whose value is 1 of its cases. An enum has
/// cases and no fields, a struct fields and no cases.
pub struct Struct {
    pub name: String,
    pub pos: Pos,
    pub fields: Vec<Binding>,
    pub cases: Vec<Case>,
    /// The bytes of the struct in its text, from its name to its `}`.
    pub whole: Range<usize>,
}

/// A case of an enum, with the types of the values it holds, like
/// `Rect(R R)`.
pub struct Case {
    pub name: String,
    pub pos: Pos,
    pub data: Vec<TypeName>,
}

/// The methods of a type: a block with its name that holds functions,
/// like `Point { length { .. } }`.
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
    pub body: Body,
    /// The bytes of the head in its text: from the name to the last piece
    /// in front of the body.
    pub head: Range<usize>,
    /// The bytes of the function in its text, from its name to the end of
    /// its body.
    pub whole: Range<usize>,
}

/// What stands behind the head of a function.
pub enum Body {
    /// The code of the function.
    Code(Block),
    /// Nothing: a function of the C library, which the standard library
    /// names with no body.
    External,
    /// A body of `..`, in the header of a library: the code is in the
    /// library file. `changes` says the body is `self = ..`, which marks a
    /// method that changes its struct.
    Hidden { changes: bool },
}

impl Body {
    /// The code of the body, None for a function that has none here.
    pub fn code(&self) -> Option<&Block> {
        match self {
            Self::Code(block) => Some(block),
            Self::External | Self::Hidden { .. } => None,
        }
    }
}

/// A name outside every function with its value, like `TAU = 2 * PI`. It
/// never changes.
pub struct Constant {
    pub name: String,
    pub pos: Pos,
    pub ty: Option<TypeName>,
    pub value: Expr,
    /// The bytes of the constant in its text, from its name to the end of
    /// its value.
    pub whole: Range<usize>,
}

/// A name with its type: a field of a struct or a parameter of a function.
pub struct Binding {
    pub name: String,
    pub pos: Pos,
    pub ty: TypeName,
}

/// A type as the source names it: `R`, `T` or a struct. A template struct
/// can have the type of its `T` in `< >` behind it, like `Pair<R>`.
pub struct TypeName {
    /// The library in front of the name, like the `geo` of `geo.Point`.
    pub library: Option<String>,
    pub name: String,
    pub pos: Pos,
    /// The type in `< >`.
    pub of: Option<Box<TypeName>>,
}

pub struct Block {
    pub statements: Vec<Statement>,
    pub tail: Option<Box<Expr>>,
    pub end: Pos,
}

pub enum Statement {
    /// A new name with its type written, like `total: R = 0`.
    Declare {
        name: String,
        pos: Pos,
        ty: TypeName,
        value: Expr,
    },
    /// A value for what stands in front of the `=`. A bare name that the
    /// function does not know yet is new by it, like `total = 0`.
    Assign { target: Expr, pos: Pos, value: Expr },
    /// A new value for what stands in front of the sign, made from its
    /// old one: `total += 2` adds the value, and `total++` adds 1. `pos`
    /// is the place of the sign.
    Update { target: Expr, pos: Pos, value: Expr },
    /// A value in the middle of a block. Nothing takes it.
    Expr(Expr),
    /// The last value of a block with a `;` behind it, which stands at
    /// `pos`: the block does not give that value.
    Drop { value: Expr, pos: Pos },
}

pub struct Expr {
    pub kind: ExprKind,
    pub pos: Pos,
}

pub enum ExprKind {
    Number(f64),
    /// A number with `i` right behind it, like `4i`.
    Imaginary(f64),
    /// A text in quotes. It stands only as the value of `print`.
    Text(String),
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
    /// A struct value, like `Point { x: 3 y: 4 }`. `library` is the
    /// library in front of the name, like the `geo` of `geo.Point { .. }`.
    Literal {
        library: Option<String>,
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
    /// A case of an enum as a value, like `Shape.Rect(3 4)`, or `V4` with
    /// no enum in front where the type is known. `args` is None with no
    /// `()`.
    Case {
        ty: Option<TypeName>,
        name: String,
        args: Option<Vec<Expr>>,
    },
    /// A value of an enum with an arm for each case, like
    /// `ip { V4 4 V6 6 }`. Only the arm of its case runs. `open` is the
    /// place of the `{`.
    Match {
        value: Box<Expr>,
        arms: Vec<Arm>,
        open: Pos,
    },
}

/// 1 arm of a match: a case with names for its values, or `_` for every
/// case that has no arm, and the code that runs for it.
pub struct Arm {
    /// None for `_`.
    pub case: Option<String>,
    pub pos: Pos,
    pub binds: Vec<Bind>,
    pub body: Block,
}

/// The name an arm gives to a value of its case. None for `_`, which
/// leaves the value out.
pub struct Bind {
    pub name: Option<String>,
    pub pos: Pos,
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

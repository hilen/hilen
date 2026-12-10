//! The types and the values of reflection, which the checker knows while it
//! builds a program, like the fields of a struct.

use crate::typed::Type;

/// The types of the values reflection gives.
#[derive(Clone, Copy, PartialEq, Eq, Hash)]
pub enum Meta {
    Type,
    StructType,
    EnumType,
    Case,
    NumberType,
    FunctionType,
    Field,
    Method,
    Param,
}

/// The struct a builder is. A program names it only through `builder`.
pub const BUILDER: &str = "Builder";

impl Meta {
    pub const ALL: [Self; 9] = [
        Self::Type,
        Self::StructType,
        Self::EnumType,
        Self::Case,
        Self::NumberType,
        Self::FunctionType,
        Self::Field,
        Self::Method,
        Self::Param,
    ];

    pub fn name(self) -> &'static str {
        match self {
            Self::Type => "Type",
            Self::StructType => "StructType",
            Self::EnumType => "EnumType",
            Self::Case => "Case",
            Self::NumberType => "NumberType",
            Self::FunctionType => "FunctionType",
            Self::Field => "Field",
            Self::Method => "Method",
            Self::Param => "Param",
        }
    }

    pub fn named(name: &str) -> Option<Self> {
        Self::ALL.into_iter().find(|meta| meta.name() == name)
    }
}

/// A value the checker knows while it builds the program. A text, a whole
/// number, a `Bool` and an array of them become constants of the program.
/// Every other one exists only in the checker.
#[derive(Clone, PartialEq, Eq, Hash)]
pub enum Known {
    Type(Type),
    /// The struct by its place in the list of structs.
    StructType(usize),
    /// The enum by its place in the list of structs.
    EnumType(usize),
    /// A case of the enum at `owner`, by its place among the cases.
    Case {
        owner: usize,
        case: usize,
    },
    NumberType(Type),
    /// A function type by its place in `Program::callables`.
    FunctionType(usize),
    /// A field of the struct at `owner`, or with `case` a value a case of
    /// the enum at `owner` holds.
    Field {
        owner: usize,
        case: Option<usize>,
        index: usize,
    },
    /// A method by its place in the list of functions.
    Method(usize),
    Param {
        method: usize,
        index: usize,
    },
    Text(String),
    Whole(i128),
    Bool(bool),
    List(Vec<Known>),
    Option(Option<Box<Known>>),
}

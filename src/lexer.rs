use std::{
    fmt::{self, Display, Formatter},
    ops::Range,
};

use crate::error::{Error, Origin, Pos};

#[cfg(any(test, bootstrap))]
mod bootstrap;
#[cfg(not(bootstrap))]
mod native;
#[cfg(all(test, not(bootstrap)))]
mod parity;

#[cfg(bootstrap)]
pub use bootstrap::{is_name, scan};
#[cfg(not(bootstrap))]
pub use native::{is_name, scan};

#[derive(Clone, Debug, PartialEq)]
pub enum TokenKind {
    If,
    Else,
    /// `match`, in front of the value of a match, like `match ip { .. }`.
    Match,
    SelfValue,
    While,
    For,
    Break,
    Continue,
    /// `return`, which leaves the function at once.
    Return,
    True,
    False,
    And,
    Or,
    Not,
    /// `xor`: 1 of 2 values holds and not both, bit by bit for 2 whole
    /// numbers.
    Xor,
    /// `shl` and `shr`, which move the bits of a whole number up or down.
    Shl,
    Shr,
    In,
    Import,
    Static,
    /// `fn`, in front of a function, or of the head of a function made in
    /// place, like `fn(a: F64) -> F64 { return 2 * a }`.
    Fn,
    /// `struct`, in front of a struct.
    Struct,
    /// `enum`, in front of an enum.
    Enum,
    /// `impl`, in front of a block of methods.
    Impl,
    /// `const`, in front of a constant.
    Const,
    /// `let`, in front of a new name of a body.
    Let,
    /// `mut`, in front of a parameter that the function changes, and in
    /// front of the `self` of a method that changes its value.
    Mut,
    Ident(String),
    /// A number with a `.` or an exponent, like `0.5` or `1e3`.
    Number(f64),
    /// A number of digits alone, like `42`.
    Whole(u128),
    /// A number with `i` right behind it, like `4i`.
    Imaginary(f64),
    /// A letter of 1 byte in `'`, like `'{'`, as its byte.
    Byte(u8),
    /// A text in quotes, like `"V4"`, with its escapes read.
    Text(String),
    /// The start of a text with values in braces, from its `"` to its
    /// first `{`, like `"total {`. The tokens of the value come next.
    TextStart(String),
    /// The piece of such a text between 2 values, from a `}` to the next
    /// `{`.
    TextMiddle(String),
    /// The end of such a text, from its last `}` to its `"`.
    TextEnd(String),
    LeftParen,
    RightParen,
    LeftBrace,
    RightBrace,
    LeftBracket,
    RightBracket,
    /// `?` behind a type, which makes `F64?` the `Option<F64>`.
    Question,
    /// `&` in front of a value the code reads where it is, like the type of
    /// a parameter that is lent, `a: &[I64]`, or a value lent to a call.
    Ampersand,
    /// `!` right behind a value, which gives what its `Some` or its `Ok`
    /// holds and stops the program on any other case.
    Exclamation,
    Comma,
    Colon,
    Semicolon,
    Arrow,
    /// `=>`, between the case of an arm and its value, like `V4 => 4`.
    FatArrow,
    Dot,
    /// `..`, between the 2 ends of the range of a `for`.
    DotDot,
    DotDotEqual,
    Equals,
    EqualEqual,
    NotEqual,
    Less,
    LessEqual,
    Greater,
    GreaterEqual,
    Plus,
    /// `+=`, which adds a value to what stands in front of it.
    PlusEquals,
    /// `++`, which adds 1 to what stands in front of it.
    PlusPlus,
    Minus,
    Star,
    Slash,
    /// `%`, the rest of a division.
    Percent,
    Caret,
    End,
}

impl Display for TokenKind {
    fn fmt(&self, f: &mut Formatter<'_>) -> fmt::Result {
        let symbol = match self {
            Self::Ident(name) => return write!(f, "`{name}`"),
            Self::Number(number) => return write!(f, "`{number}`"),
            Self::Whole(number) => return write!(f, "`{number}`"),
            Self::Imaginary(number) => return write!(f, "`{number}i`"),
            Self::Byte(byte) => {
                return write!(f, "`'{}'`", char::from(*byte).escape_default());
            }
            Self::Text(_) | Self::TextStart(_) | Self::TextMiddle(_) | Self::TextEnd(_) => {
                return f.write_str("a text");
            }
            Self::End => return f.write_str("the end of the file"),
            Self::Static => "static",
            Self::Fn => "fn",
            Self::Struct => "struct",
            Self::Enum => "enum",
            Self::Impl => "impl",
            Self::Const => "const",
            Self::Let => "let",
            Self::Mut => "mut",
            Self::If => "if",
            Self::Match => "match",
            Self::Else => "else",
            Self::SelfValue => "self",
            Self::While => "while",
            Self::For => "for",
            Self::Break => "break",
            Self::Continue => "continue",
            Self::Return => "return",
            Self::True => "true",
            Self::False => "false",
            Self::And => "and",
            Self::Or => "or",
            Self::Not => "not",
            Self::Xor => "xor",
            Self::Shl => "shl",
            Self::Shr => "shr",
            Self::In => "in",
            Self::Import => "import",
            Self::LeftParen => "(",
            Self::RightParen => ")",
            Self::LeftBrace => "{",
            Self::RightBrace => "}",
            Self::LeftBracket => "[",
            Self::RightBracket => "]",
            Self::Question => "?",
            Self::Ampersand => "&",
            Self::Exclamation => "!",
            Self::Comma => ",",
            Self::Colon => ":",
            Self::Semicolon => ";",
            Self::Arrow => "->",
            Self::FatArrow => "=>",
            Self::Dot => ".",
            Self::DotDot => "..",
            Self::DotDotEqual => "..=",
            Self::Equals => "=",
            Self::EqualEqual => "==",
            Self::NotEqual => "!=",
            Self::Less => "<",
            Self::LessEqual => "<=",
            Self::Greater => ">",
            Self::GreaterEqual => ">=",
            Self::Plus => "+",
            Self::PlusEquals => "+=",
            Self::PlusPlus => "++",
            Self::Minus => "-",
            Self::Star => "*",
            Self::Slash => "/",
            Self::Percent => "%",
            Self::Caret => "^",
        };
        write!(f, "`{symbol}`")
    }
}

#[derive(Clone, Debug, PartialEq)]
pub struct Token {
    pub kind: TokenKind,
    pub pos: Pos,
    /// The bytes of the token in the source.
    pub range: Range<usize>,
    /// The line the token ends on. Only a raw text goes over lines.
    pub last_line: usize,
}

/// What a source holds, also one with a mistake in it. The scan goes on
/// after a char it does not know, so an editor can color the rest.
pub struct Scan {
    pub tokens: Vec<Token>,
    /// The bytes of each `//` comment, without the end of its line.
    pub comments: Vec<Range<usize>>,
    /// The first mistake.
    pub error: Option<Error>,
}

/// The tokens of a text. `origin` says which text it is, every place in it
/// carries that.
pub fn lex(source: &str, origin: Origin) -> Result<Vec<Token>, Error> {
    let scan = scan(source, origin);
    match scan.error {
        Some(error) => Err(error),
        None => Ok(scan.tokens),
    }
}


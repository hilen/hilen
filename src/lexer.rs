use std::{
    fmt::{self, Display, Formatter},
    ops::Range,
};

use crate::{
    error::{Error, Origin, Pos},
    script,
};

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

#[derive(Clone, Debug)]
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

pub fn scan(source: &str, origin: Origin) -> Scan {
    let mut lexer = Lexer {
        chars: source.chars().collect(),
        at: 0,
        offset: 0,
        pos: Pos {
            origin,
            line: 1,
            column: 1,
        },
        comments: Vec::new(),
    };
    if script::source(source) {
        while lexer.peek().is_some_and(|c| c != '\n') {
            lexer.bump();
        }
        lexer.comments.push(0..lexer.offset);
    }
    let mut tokens = Vec::new();
    let mut error = None;
    // The texts whose values in braces are read now, the innermost last:
    // where each starts, and how many `{` of its value are open.
    let mut open: Vec<(Pos, usize)> = Vec::new();
    loop {
        let line = lexer.pos.line;
        lexer.skip_blank();
        if let Some((text, _)) = open.first()
            && (lexer.pos.line != line || lexer.peek().is_none())
        {
            if error.is_none() {
                error = Some(unended(*text));
            }
            open.clear();
        }
        let (pos, start) = (lexer.pos, lexer.offset);
        let Some(first) = lexer.peek() else {
            tokens.push(Token {
                kind: TokenKind::End,
                pos,
                range: start..start,
                last_line: pos.line,
            });
            return Scan {
                tokens,
                comments: lexer.comments,
                error,
            };
        };
        let kind = if first.is_ascii_digit() {
            lexer.number(pos)
        } else if first == '"' {
            lexer.text(pos)
        } else if first == '\'' {
            lexer.byte(pos)
        } else if first == '`' {
            lexer.raw(pos)
        } else if first.is_ascii_alphabetic() || first == '_' {
            Ok(lexer.word())
        } else if let Some((text, 0)) = open.last()
            && first == '}'
        {
            lexer.text_rest(*text)
        } else {
            lexer.symbol(first, pos)
        };
        match kind {
            Ok(kind) => {
                match &kind {
                    TokenKind::TextStart(_) => open.push((pos, 0)),
                    TokenKind::TextEnd(_) => {
                        open.pop();
                    }
                    TokenKind::LeftBrace => {
                        if let Some((_, depth)) = open.last_mut() {
                            *depth += 1;
                        }
                    }
                    TokenKind::RightBrace => {
                        if let Some((_, depth)) = open.last_mut() {
                            *depth -= 1;
                        }
                    }
                    _ => {}
                }
                tokens.push(Token {
                    kind,
                    pos,
                    range: start..lexer.offset,
                    last_line: lexer.pos.line,
                });
            }
            Err(found) => {
                if error.is_none() {
                    error = Some(found);
                }
            }
        }
    }
}

/// The error for a text that starts at `pos` and has no `"` at its end on
/// its line.
fn unended(pos: Pos) -> Error {
    Error::at(
        pos,
        "this text has no `\"` at its end, a text ends on its line",
    )
}

/// The word of the language a text is, if it is one.
fn keyword(text: &str) -> Option<TokenKind> {
    Some(match text {
        "if" => TokenKind::If,
        "else" => TokenKind::Else,
        "self" => TokenKind::SelfValue,
        "while" => TokenKind::While,
        "for" => TokenKind::For,
        "break" => TokenKind::Break,
        "continue" => TokenKind::Continue,
        "return" => TokenKind::Return,
        "true" => TokenKind::True,
        "false" => TokenKind::False,
        "and" => TokenKind::And,
        "or" => TokenKind::Or,
        "not" => TokenKind::Not,
        "xor" => TokenKind::Xor,
        "shl" => TokenKind::Shl,
        "shr" => TokenKind::Shr,
        "in" => TokenKind::In,
        "import" => TokenKind::Import,
        "static" => TokenKind::Static,
        "fn" => TokenKind::Fn,
        "struct" => TokenKind::Struct,
        "enum" => TokenKind::Enum,
        "impl" => TokenKind::Impl,
        "const" => TokenKind::Const,
        "let" => TokenKind::Let,
        "mut" => TokenKind::Mut,
        "match" => TokenKind::Match,
        _ => return None,
    })
}

/// The text is a name a program can give to something of its own.
pub fn is_name(text: &str) -> bool {
    let mut chars = text.chars();
    let starts = chars
        .next()
        .is_some_and(|first| first.is_ascii_alphabetic() || first == '_');
    starts && chars.all(|c| c.is_ascii_alphanumeric() || c == '_') && keyword(text).is_none()
}

struct Lexer {
    chars: Vec<char>,
    at: usize,
    /// The byte of the source the next char starts at.
    offset: usize,
    pos: Pos,
    comments: Vec<Range<usize>>,
}

impl Lexer {
    fn peek(&self) -> Option<char> {
        self.chars.get(self.at).copied()
    }

    fn peek_next(&self) -> Option<char> {
        self.chars.get(self.at + 1).copied()
    }

    fn bump(&mut self) {
        let Some(c) = self.peek() else {
            return;
        };
        self.at += 1;
        self.offset += c.len_utf8();
        if c == '\n' {
            self.pos.line += 1;
            self.pos.column = 1;
        } else {
            self.pos.column += 1;
        }
    }

    /// Steps over the next char when it is `wanted`.
    fn eat(&mut self, wanted: char) -> bool {
        let found = self.peek() == Some(wanted);
        if found {
            self.bump();
        }
        found
    }

    fn skip_blank(&mut self) {
        loop {
            match self.peek() {
                Some(c) if c.is_whitespace() => self.bump(),
                Some('/') if self.peek_next() == Some('/') => {
                    let start = self.offset;
                    while self.peek().is_some_and(|c| c != '\n') {
                        self.bump();
                    }
                    self.comments.push(start..self.offset);
                }
                _ => return,
            }
        }
    }

    fn digits(&mut self, text: &mut String) {
        while let Some(digit) = self.peek().filter(char::is_ascii_digit) {
            text.push(digit);
            self.bump();
        }
    }

    fn number(&mut self, pos: Pos) -> Result<TokenKind, Error> {
        let mut text = String::new();
        self.digits(&mut text);
        // Digits alone are a whole number.
        let mut whole = true;
        if self.peek() == Some('.') && self.peek_next().is_some_and(|c| c.is_ascii_digit()) {
            whole = false;
            text.push('.');
            self.bump();
            self.digits(&mut text);
        }
        if matches!(self.peek(), Some('e' | 'E')) && self.exponent_follows() {
            whole = false;
            text.push('e');
            self.bump();
            if let Some(sign @ ('+' | '-')) = self.peek() {
                text.push(sign);
                self.bump();
            }
            self.digits(&mut text);
        }
        let number = text
            .parse()
            .map_err(|error| Error::at(pos, format!("`{text}` is not a number: {error}")))?;
        // `4i` is an imaginary number. In `4in` the `i` starts a name.
        let names = |c: char| c.is_ascii_alphanumeric() || c == '_';
        if self.peek() == Some('i') && !self.peek_next().is_some_and(names) {
            self.bump();
            return Ok(TokenKind::Imaginary(number));
        }
        if !whole {
            return Ok(TokenKind::Number(number));
        }
        // Digits that no whole number type holds are a real number.
        Ok(text
            .parse()
            .map_or(TokenKind::Number(number), TokenKind::Whole))
    }

    fn exponent_follows(&self) -> bool {
        match self.peek_next() {
            Some('+' | '-') => self
                .chars
                .get(self.at + 2)
                .is_some_and(char::is_ascii_digit),
            Some(c) => c.is_ascii_digit(),
            None => false,
        }
    }

    /// A text in quotes, from its `"` on, up to its end or to the `{` of
    /// its first value.
    fn text(&mut self, pos: Pos) -> Result<TokenKind, Error> {
        self.bump();
        let (text, opens) = self.letters(pos)?;
        Ok(if opens {
            TokenKind::TextStart(text)
        } else {
            TokenKind::Text(text)
        })
    }

    /// A raw text in backticks, from its first backtick on. It has no
    /// escapes and no values, and it can go over lines. The spaces in
    /// front of the line of its closing backtick are cut from each line
    /// after the first, and a line of spaces alone is empty.
    fn raw(&mut self, pos: Pos) -> Result<TokenKind, Error> {
        self.bump();
        let mut letters = String::new();
        loop {
            match self.peek() {
                None => {
                    return Err(Error::at(pos, "this raw text has no backtick at its end"));
                }
                Some('`') => break,
                Some(c) => {
                    letters.push(c);
                    self.bump();
                }
            }
        }
        self.bump();
        let lines: Vec<&str> = letters.split('\n').collect();
        let count = lines.len();
        if count == 1 {
            return Ok(TokenKind::Text(letters));
        }
        let last = lines[count - 1];
        let cut = &last[..last.len() - last.trim_start_matches([' ', '\t']).len()];
        let mut text = lines[0].to_string();
        for (at, line) in lines.iter().enumerate().skip(1) {
            text.push('\n');
            let blank = line.trim_start_matches([' ', '\t']).is_empty();
            if blank && at + 1 < count {
                continue;
            }
            let Some(kept) = line.strip_prefix(cut) else {
                let pos = Pos {
                    line: pos.line + at,
                    column: 1,
                    ..pos
                };
                return Err(Error::at(
                    pos,
                    "this line of a raw text has less in front of it than the line of its closing backtick",
                ));
            };
            text.push_str(kept);
        }
        Ok(TokenKind::Text(text))
    }

    /// A letter of 1 byte in `'`, like `'{'`, which is its byte. A `\`
    /// starts an escape: `\'` or one of a text.
    fn byte(&mut self, pos: Pos) -> Result<TokenKind, Error> {
        const HOLDS: &str = "a `'` holds 1 letter and ends with `'` on its line";
        self.bump();
        let letter = match self.peek() {
            None | Some('\n' | '\'') => return Err(Error::at(pos, HOLDS)),
            Some('\\') => {
                let at = self.pos;
                self.bump();
                match self.peek() {
                    Some('\'') => '\'',
                    Some('"') => '"',
                    Some('\\') => '\\',
                    Some('{') => '{',
                    Some('n') => '\n',
                    Some('t') => '\t',
                    _ => {
                        return Err(Error::at(
                            at,
                            "a letter in `'` knows the escapes `\\'`, `\\\"`, `\\\\`, `\\{`, `\\n` and `\\t`",
                        ));
                    }
                }
            }
            Some(letter) => letter,
        };
        self.bump();
        if !self.eat('\'') {
            return Err(Error::at(pos, HOLDS));
        }
        let Some(byte) = u8::try_from(letter).ok().filter(u8::is_ascii) else {
            return Err(Error::at(
                pos,
                format!(
                    "a letter in `'` is 1 byte, but `{letter}` has {} bytes",
                    letter.len_utf8()
                ),
            ));
        };
        Ok(TokenKind::Byte(byte))
    }

    /// The piece of a text from the `}` behind a value on, up to its end or
    /// to the `{` of its next value. `pos` is where the text starts.
    fn text_rest(&mut self, pos: Pos) -> Result<TokenKind, Error> {
        self.bump();
        let (text, opens) = self.letters(pos)?;
        Ok(if opens {
            TokenKind::TextMiddle(text)
        } else {
            TokenKind::TextEnd(text)
        })
    }

    /// The letters of a text up to its `"`, or up to a `{` that starts a
    /// value, which gives true. It ends on its line. A `\` starts an
    /// escape: `\"`, `\\`, `\{`, `\n` or `\t`. `pos` is where the text
    /// starts.
    fn letters(&mut self, pos: Pos) -> Result<(String, bool), Error> {
        let mut text = String::new();
        loop {
            let at = self.pos;
            match self.peek() {
                None | Some('\n') => return Err(unended(pos)),
                Some(end @ ('"' | '{')) => {
                    self.bump();
                    return Ok((text, end == '{'));
                }
                Some('\\') => {
                    self.bump();
                    let escaped = match self.peek() {
                        Some('"') => '"',
                        Some('\\') => '\\',
                        Some('{') => '{',
                        Some('n') => '\n',
                        Some('t') => '\t',
                        _ => {
                            return Err(Error::at(
                                at,
                                "a text knows the escapes `\\\"`, `\\\\`, `\\{`, `\\n` and `\\t`",
                            ));
                        }
                    };
                    self.bump();
                    text.push(escaped);
                }
                Some(c) => {
                    self.bump();
                    text.push(c);
                }
            }
        }
    }

    fn word(&mut self) -> TokenKind {
        let mut text = String::new();
        while let Some(c) = self
            .peek()
            .filter(|c| c.is_ascii_alphanumeric() || *c == '_')
        {
            text.push(c);
            self.bump();
        }
        keyword(&text).unwrap_or(TokenKind::Ident(text))
    }

    fn symbol(&mut self, first: char, pos: Pos) -> Result<TokenKind, Error> {
        self.bump();
        Ok(match first {
            '(' => TokenKind::LeftParen,
            ')' => TokenKind::RightParen,
            '{' => TokenKind::LeftBrace,
            '}' => TokenKind::RightBrace,
            '[' => TokenKind::LeftBracket,
            ']' => TokenKind::RightBracket,
            '?' => TokenKind::Question,
            '&' => TokenKind::Ampersand,
            ',' => TokenKind::Comma,
            ':' => TokenKind::Colon,
            ';' => TokenKind::Semicolon,
            '.' if self.eat('.') => {
                if self.eat('=') {
                    TokenKind::DotDotEqual
                } else {
                    TokenKind::DotDot
                }
            }
            '.' => TokenKind::Dot,
            '=' if self.eat('=') => TokenKind::EqualEqual,
            '=' if self.eat('>') => TokenKind::FatArrow,
            '=' => TokenKind::Equals,
            '!' if self.eat('=') => TokenKind::NotEqual,
            '!' => TokenKind::Exclamation,
            '<' if self.eat('=') => TokenKind::LessEqual,
            '<' => TokenKind::Less,
            '>' if self.eat('=') => TokenKind::GreaterEqual,
            '>' => TokenKind::Greater,
            '+' if self.eat('=') => TokenKind::PlusEquals,
            '+' if self.eat('+') => TokenKind::PlusPlus,
            '+' => TokenKind::Plus,
            '*' => TokenKind::Star,
            '/' => TokenKind::Slash,
            '%' => TokenKind::Percent,
            '^' => TokenKind::Caret,
            '-' if self.eat('>') => TokenKind::Arrow,
            '-' => TokenKind::Minus,
            _ => return Err(Error::at(pos, format!("unexpected character `{first}`"))),
        })
    }
}

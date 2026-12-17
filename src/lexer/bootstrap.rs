use std::ops::Range;

use super::{Error, Origin, Pos, Scan, Token, TokenKind};
use crate::script;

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
        } else if first == '`' || first == '#' {
            let begin = lexer.at;
            while lexer.eat('#') {}
            if lexer.peek() == Some('`') {
                lexer.raw(pos, lexer.at - begin)
            } else {
                Err(Error::at(pos, "unexpected character `#`"))
            }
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
    fn raw(&mut self, pos: Pos, hashes: usize) -> Result<TokenKind, Error> {
        self.bump();
        let mut letters = String::new();
        loop {
            match self.peek() {
                None => {
                    if hashes > 0 {
                        let closing = "#".repeat(hashes);
                        return Err(Error::at(pos, format!("expected `{closing} at the end of the raw text")));
                    }
                    return Err(Error::at(pos, "this raw text has no backtick at its end"));
                }
                Some('`') if self.closes_raw(hashes) => break,
                Some(c) => {
                    letters.push(c);
                    self.bump();
                }
            }
        }
        for _ in 0..=hashes {
            self.bump();
        }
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
            if blank && at + 1 < count && (hashes == 0 || !line.starts_with(cut)) {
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

    fn closes_raw(&self, hashes: usize) -> bool {
        self.chars[self.at + 1..]
            .get(..hashes)
            .is_some_and(|suffix| suffix.iter().all(|&c| c == '#'))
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

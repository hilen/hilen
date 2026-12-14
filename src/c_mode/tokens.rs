//! The tokens of a line of C, for the steps that change the C of a
//! function after it is written.

/// Words of C in front of a `(` that is no call.
const KEYWORDS: &[&str] = &[
    "if", "while", "for", "switch", "return", "sizeof", "alignof", "typeof", "case",
];

/// Operators of more than 1 letter, the longest first.
const LONG_MARKS: &[&str] = &[
    "<<=", ">>=", "->", "&&", "||", "==", "!=", "<=", ">=", "<<", ">>", "++", "--", "+=", "-=",
    "*=", "/=", "%=", "&=", "|=", "^=",
];

#[derive(Clone, Copy, PartialEq, Eq)]
pub(super) enum Kind {
    Word,
    Number,
    Quoted,
    Mark,
}

#[derive(Clone, Copy)]
pub(super) struct Token {
    pub(super) kind: Kind,
    pub(super) start: usize,
    pub(super) end: usize,
}

pub(super) fn piece<'t>(text: &'t str, token: &Token) -> &'t str {
    &text[token.start..token.end]
}

/// The words, numbers, texts in quotes and operators of a line of C.
pub(super) fn tokens(text: &str) -> Vec<Token> {
    let bytes = text.as_bytes();
    let word = |byte: u8| byte.is_ascii_alphanumeric() || byte == b'_' || !byte.is_ascii();
    let mut out = Vec::new();
    let mut at = 0;
    while at < bytes.len() {
        let byte = bytes[at];
        let start = at;
        let kind = if byte.is_ascii_whitespace() {
            at += 1;
            continue;
        } else if byte == b'"' || byte == b'\'' {
            at += 1;
            while at < bytes.len() && bytes[at] != byte {
                at += if bytes[at] == b'\\' { 2 } else { 1 };
            }
            at = (at + 1).min(bytes.len());
            Kind::Quoted
        } else if byte.is_ascii_digit() {
            while at < bytes.len() && (word(bytes[at]) || bytes[at] == b'.') {
                at += 1;
            }
            Kind::Number
        } else if word(byte) {
            while at < bytes.len() && word(bytes[at]) {
                at += 1;
            }
            Kind::Word
        } else {
            at += LONG_MARKS
                .iter()
                .find(|mark| bytes[at..].starts_with(mark.as_bytes()))
                .map_or(1, |mark| mark.len());
            Kind::Mark
        };
        out.push(Token {
            kind,
            start,
            end: at,
        });
    }
    out
}

/// Whether the `(` at `index` calls a function. `closed` is the last group
/// in `( )` with its first and last token and whether it called one. A
/// group of only type names is a cast, and a `(` behind it is no call.
pub(super) fn calls(
    text: &str,
    tokens: &[Token],
    index: usize,
    closed: Option<(usize, usize, bool)>,
) -> bool {
    let Some(before) = index.checked_sub(1).map(|at| &tokens[at]) else {
        return false;
    };
    match (before.kind, piece(text, before)) {
        (Kind::Word, word) => !KEYWORDS.contains(&word),
        (Kind::Mark, "]") => true,
        (Kind::Mark, ")") => match closed {
            Some((start, end, call)) if end + 1 == index => {
                let group = &tokens[start + 1..end];
                let cast = !group.is_empty()
                    && group
                        .iter()
                        .all(|token| token.kind == Kind::Word || piece(text, token) == "*");
                call || !cast
            }
            _ => true,
        },
        _ => false,
    }
}

/// Whether the token before `index` ends a value, so a `*` or `&` at
/// `index` is an operator between 2 values.
pub(super) fn value_before(text: &str, tokens: &[Token], index: usize) -> bool {
    let Some(before) = index.checked_sub(1).map(|at| &tokens[at]) else {
        return false;
    };
    match before.kind {
        Kind::Word => !KEYWORDS.contains(&piece(text, before)),
        Kind::Number | Kind::Quoted => true,
        Kind::Mark => matches!(piece(text, before), ")" | "]"),
    }
}

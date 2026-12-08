//! Math, the language of the `math` compiler. The engine reads it itself:
//! what a piece is comes from the rules here, not from a syntax file.

use super::{Parsed, Token};
use crate::ui::CodeScope;

/// The word a markdown code block names the language with.
pub(super) const NAME: &str = "math";
/// What follows the last dot in the name of a file of Math.
const ENDING: &str = "math";
/// The words of the language. No word starts a function or a struct, the
/// first letter of a name tells them apart.
const KEYWORDS: [&str; 6] = ["impl", "let", "var", "if", "else", "self"];
/// The word a constant is declared with.
const DECLARES: &str = "let";

/// The file is one of Math, by its name or its path.
pub(super) fn reads_file(file_name: &str) -> bool {
    let name = file_name.rsplit(['/', '\\']).next().unwrap_or(file_name);
    name.rsplit_once('.')
        .is_some_and(|(_, ending)| ending.eq_ignore_ascii_case(ENDING))
}

/// The tokens and the scopes of `code`, whole lines. No piece of Math goes
/// over a line break, so nothing is kept from one call to the next.
pub(super) fn parse(code: &str) -> Parsed {
    let mut parsed = Parsed {
        tokens: Vec::new(),
        scopes: Vec::new(),
    };
    let mut start = 0;
    for line in code.split_inclusive('\n') {
        parse_line(line, start, &mut parsed);
        start += line.len();
    }
    parsed
}

/// `line` starts at the byte `start` of the code.
fn parse_line(line: &str, start: usize, parsed: &mut Parsed) {
    let text = line.strip_suffix('\n').unwrap_or(line);
    let bytes = text.as_bytes();
    let mut at = 0;
    // No piece of the line was read yet. A name here with a `{` or a `->`
    // behind it is the head of a function that takes no value, like
    // `main {`.
    let mut head = true;
    // The word before was `let`. A name in capitals behind it is a
    // constant, also one of 1 letter like `I`.
    let mut declares = false;
    while let Some(&byte) = bytes.get(at) {
        if byte == b'/' && bytes.get(at + 1) == Some(&b'/') {
            // The color goes to the break of the line when it has one,
            // like the comments of the other languages.
            parsed.tokens.push((start + at..start + line.len(), Token::Comment));
            // The scope holds the break, also the one a last line would
            // have, see `CodeRuns`.
            parsed.scopes.push((start + at..start + text.len() + 1, CodeScope::Comment));
            return;
        }
        if byte.is_ascii_digit() {
            let end = number_end(bytes, at);
            parsed.tokens.push((start + at..start + end, Token::Number));
            (head, declares) = (false, false);
            at = end;
        } else if byte.is_ascii_alphabetic() || byte == b'_' {
            let end = at + count(&bytes[at..], is_name_byte);
            let word = &text[at..end];
            let rest = &bytes[end..];
            let token = if KEYWORDS.contains(&word) {
                Some(Token::Keyword)
            } else if byte.is_ascii_uppercase() {
                Some(capital(word, declares))
            } else if is_called(rest) || (head && heads_function(rest)) {
                Some(Token::Function)
            } else {
                // A parameter has no color here, only the language server
                // knows it from a name that means nothing.
                None
            };
            if let Some(token) = token {
                parsed.tokens.push((start + at..start + end, token));
            }
            (head, declares) = (false, word == DECLARES);
            at = end;
        } else {
            if !byte.is_ascii_whitespace() {
                (head, declares) = (false, false);
            }
            at += 1;
        }
    }
}

fn is_name_byte(byte: u8) -> bool {
    byte.is_ascii_alphanumeric() || byte == b'_'
}

/// What a name with a capital first letter is. A constant stands in
/// capitals, like `TAU`, any other such name is a struct. A name of 1
/// capital letter can be both, like `R` and `I`: it is a constant only
/// right behind `let`, as `declared` says.
fn capital(word: &str, declared: bool) -> Token {
    let capitals = word
        .bytes()
        .all(|byte| byte.is_ascii_uppercase() || byte.is_ascii_digit() || byte == b'_');
    if capitals && (declared || word.len() > 1) {
        Token::Constant
    } else {
        Token::Type
    }
}

/// How many bytes at the start of `bytes` pass `test`.
fn count(bytes: &[u8], test: impl Fn(u8) -> bool) -> usize {
    bytes.iter().take_while(|byte| test(**byte)).count()
}

/// The bytes behind the room at the start of `rest`.
fn after_room(rest: &[u8]) -> &[u8] {
    &rest[count(rest, |byte| byte == b' ' || byte == b'\t')..]
}

/// What follows a name is a `(`, with or without room before it.
fn is_called(rest: &[u8]) -> bool {
    after_room(rest).first() == Some(&b'(')
}

/// What follows a name is the body of a function or its `->`.
fn heads_function(rest: &[u8]) -> bool {
    let rest = after_room(rest);
    rest.first() == Some(&b'{') || rest.starts_with(b"->")
}

/// Where the number that starts at `start` ends: digits, then a dot with
/// digits, then an exponent like `e-7`, then the `i` of an imaginary
/// number like `4i`. In `4in` the `i` starts a name.
fn number_end(bytes: &[u8], start: usize) -> usize {
    let digits = |at: usize| at + count(&bytes[at..], |byte| byte.is_ascii_digit());
    let digit_at = |at: usize| bytes.get(at).is_some_and(u8::is_ascii_digit);
    let mut end = digits(start);
    if bytes.get(end) == Some(&b'.') && digit_at(end + 1) {
        end = digits(end + 1);
    }
    if matches!(bytes.get(end), Some(b'e' | b'E')) {
        let sign = usize::from(matches!(bytes.get(end + 1), Some(b'+' | b'-')));
        if digit_at(end + 1 + sign) {
            end = digits(end + 1 + sign);
        }
    }
    if bytes.get(end) == Some(&b'i') && !bytes.get(end + 1).copied().is_some_and(is_name_byte) {
        end += 1;
    }
    end
}

#[cfg(test)]
mod tests {
    use super::{
        super::{CodeHighlighter, Token, syntax_for_file, syntaxes},
        NAME, parse, reads_file,
    };
    use crate::ui::{CodeScope, MarkdownStyle};

    fn kinds(code: &str) -> Vec<(&str, Token)> {
        parse(code)
            .tokens
            .into_iter()
            .map(|(range, token)| (&code[range], token))
            .collect()
    }

    #[test]
    fn math_code_gets_its_kinds() {
        let code = r"// The area.
let TAU = 2 * PI;
Point { x: R }
area(width: R, height: R) -> R {
    width * 1.5e-7
}
main {
    let z = 3 + 4i;
    if z.r < TAU { print (area(3, 4.25)); } else { self.move_by(1); }
}";
        assert_eq!(
            kinds(code),
            [
                ("// The area.\n", Token::Comment),
                ("let", Token::Keyword),
                ("TAU", Token::Constant),
                ("2", Token::Number),
                ("PI", Token::Constant),
                ("Point", Token::Type),
                ("R", Token::Type),
                ("area", Token::Function),
                ("R", Token::Type),
                ("R", Token::Type),
                ("R", Token::Type),
                ("1.5e-7", Token::Number),
                ("main", Token::Function),
                ("let", Token::Keyword),
                ("3", Token::Number),
                ("4i", Token::Number),
                ("if", Token::Keyword),
                ("TAU", Token::Constant),
                ("print", Token::Function),
                ("area", Token::Function),
                ("3", Token::Number),
                ("4.25", Token::Number),
                ("else", Token::Keyword),
                ("self", Token::Keyword),
                ("move_by", Token::Function),
                ("1", Token::Number),
            ]
        );
    }

    #[test]
    fn a_name_is_a_function_before_a_bracket_or_as_the_head_of_a_line() {
        assert_eq!(kinds("width * height + x2"), []);
        assert_eq!(kinds("main {"), [("main", Token::Function)]);
        assert_eq!(
            kinds("    length -> R {"),
            [("length", Token::Function), ("R", Token::Type)]
        );
        // The `{` is not typed yet.
        assert_eq!(kinds("    next"), []);
        // A name in front of the block of an `if` heads no line.
        assert_eq!(kinds("if x < limit {"), [("if", Token::Keyword)]);
        assert_eq!(kinds("else {"), [("else", Token::Keyword)]);
        // The words of the language before it lost them are plain names.
        assert_eq!(kinds("fn struct"), []);
    }

    #[test]
    fn a_capital_first_letter_is_a_type_and_capitals_are_a_constant() {
        assert_eq!(
            kinds("Point C PI MAX_2 I"),
            [
                ("Point", Token::Type),
                ("C", Token::Type),
                ("PI", Token::Constant),
                ("MAX_2", Token::Constant),
                ("I", Token::Type),
            ]
        );
        // 1 capital letter is a constant right behind `let`.
        assert_eq!(
            kinds("let I = 1i;"),
            [
                ("let", Token::Keyword),
                ("I", Token::Constant),
                ("1i", Token::Number)
            ]
        );
    }

    #[test]
    fn a_number_ends_where_a_name_starts() {
        // A number ends where a letter that is no exponent starts, and
        // an `i` belongs to it only with no name behind it.
        assert_eq!(
            kinds("2x 3e 4i 4in"),
            [
                ("2", Token::Number),
                ("3", Token::Number),
                ("4i", Token::Number),
                ("4", Token::Number)
            ]
        );
    }

    #[test]
    fn a_comment_holds_the_break_of_its_line() {
        assert_eq!(parse("x // да\ny").scopes, [(2..10, CodeScope::Comment)]);
        // The break a last line would have, 1 byte past the code.
        assert_eq!(parse("// a").scopes, [(0..5, CodeScope::Comment)]);
        assert_eq!(kinds("x // a"), [("// a", Token::Comment)]);
        assert_eq!(parse("main {}").scopes, []);
    }

    #[test]
    fn the_ending_and_the_name_of_a_block_pick_math() {
        assert!(reads_file("examples/area.math"));
        assert!(reads_file(r"C:\work\AREA.MATH"));
        assert!(!reads_file("math"));
        assert!(!reads_file("math.rs"));

        let style = MarkdownStyle::DEFAULT;
        let mut by_file = CodeHighlighter::for_file_styled("examples/area.math", &style).unwrap();
        let mut by_name = CodeHighlighter::for_language_styled(NAME, &style).unwrap();
        let expected = [(0..3, Token::Keyword), (4..5, Token::Constant)];
        assert_eq!(by_file.parse("let A = x;").tokens, expected);
        assert_eq!(by_name.parse("let A = x;").tokens, expected);
        // A reset has nothing to forget and breaks nothing.
        by_file.reset();
        assert_eq!(by_file.parse("let A = x;").tokens, expected);
    }

    #[test]
    fn no_language_of_the_set_reads_math() {
        assert!(syntax_for_file("a.math").is_none());
        assert!(syntaxes().find_syntax_by_token(NAME).is_none());
    }
}

//! Math, the language of the `math` compiler. The engine reads it itself:
//! what a piece is comes from the rules here, not from a syntax file.

use super::{Parsed, Token};
use crate::ui::CodeScope;

/// The word a markdown code block names the language with.
pub(super) const NAME: &str = "math";
/// What follows the last dot in the name of a file of Math.
const ENDING: &str = "math";
const KEYWORD: &str = "fn";
const TYPE: &str = "Real";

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
    // The word before was `fn`, so the next one names a function, also
    // while its `(` is not typed yet.
    let mut names_function = false;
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
            names_function = false;
            at = end;
        } else if byte.is_ascii_alphabetic() || byte == b'_' {
            let end = at + count(&bytes[at..], |byte| byte.is_ascii_alphanumeric() || byte == b'_');
            let word = &text[at..end];
            let token = match word {
                KEYWORD => Some(Token::Keyword),
                TYPE => Some(Token::Type),
                _ if names_function || is_called(&bytes[end..]) => Some(Token::Function),
                // A parameter has no color here, only the language server
                // knows it from a name that means nothing.
                _ => None,
            };
            if let Some(token) = token {
                parsed.tokens.push((start + at..start + end, token));
            }
            names_function = word == KEYWORD;
            at = end;
        } else {
            names_function &= byte.is_ascii_whitespace();
            at += 1;
        }
    }
}

/// How many bytes at the start of `bytes` pass `test`.
fn count(bytes: &[u8], test: impl Fn(u8) -> bool) -> usize {
    bytes.iter().take_while(|byte| test(**byte)).count()
}

/// What follows a name is a `(`, with or without room before it.
fn is_called(rest: &[u8]) -> bool {
    rest.get(count(rest, |byte| byte == b' ' || byte == b'\t')) == Some(&b'(')
}

/// Where the number that starts at `start` ends: digits, then a dot with
/// digits, then an exponent like `e-7`.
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
fn area(width: Real, height: Real) -> Real {
    width * 1.5e-7
}
fn main() {
    print (area(3, 4.25));
}";
        assert_eq!(
            kinds(code),
            [
                ("// The area.\n", Token::Comment),
                ("fn", Token::Keyword),
                ("area", Token::Function),
                ("Real", Token::Type),
                ("Real", Token::Type),
                ("Real", Token::Type),
                ("1.5e-7", Token::Number),
                ("fn", Token::Keyword),
                ("main", Token::Function),
                ("print", Token::Function),
                ("area", Token::Function),
                ("3", Token::Number),
                ("4.25", Token::Number),
            ]
        );
    }

    #[test]
    fn a_name_is_a_function_only_after_fn_or_before_a_bracket() {
        assert_eq!(kinds("width * height + x2"), []);
        // The `(` is not typed yet.
        assert_eq!(
            kinds("fn are"),
            [("fn", Token::Keyword), ("are", Token::Function)]
        );
        assert_eq!(kinds("fn (x)"), [("fn", Token::Keyword)]);
        // A number ends where a letter that is no exponent starts.
        assert_eq!(kinds("2x 3e"), [("2", Token::Number), ("3", Token::Number)]);
    }

    #[test]
    fn a_comment_holds_the_break_of_its_line() {
        assert_eq!(parse("x // да\ny").scopes, [(2..10, CodeScope::Comment)]);
        // The break a last line would have, 1 byte past the code.
        assert_eq!(parse("// a").scopes, [(0..5, CodeScope::Comment)]);
        assert_eq!(kinds("x // a"), [("// a", Token::Comment)]);
        assert_eq!(parse("fn f() {}").scopes, []);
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
        let expected = [(0..2, Token::Keyword), (3..4, Token::Function)];
        assert_eq!(by_file.parse("fn f() {}").tokens, expected);
        assert_eq!(by_name.parse("fn f() {}").tokens, expected);
        // A reset has nothing to forget and breaks nothing.
        by_file.reset();
        assert_eq!(by_file.parse("fn f() {}").tokens, expected);
    }

    #[test]
    fn no_language_of_the_set_reads_math() {
        assert!(syntax_for_file("a.math").is_none());
        assert!(syntaxes().find_syntax_by_token(NAME).is_none());
    }
}

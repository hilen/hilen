//! The formatter. `hl fmt` reads a program on stdin and prints it in the
//! form the language has for it.
//!
//! A line break can end a value, so only a new function can split a line.

use std::{iter::once, ops::Range};

use crate::{
    ast::Program,
    error::{Error, Origin},
    lexer::{Scan, Token, TokenKind, scan},
    parser::{Notes, parse},
};

/// 1 step of the indent.
const INDENT: &str = "    ";

/// Why a text got no format.
#[derive(Debug)]
pub enum Refused {
    /// The text does not parse.
    Unparsed(Error),
    /// The formatted text would not read as the same code. That is a fault
    /// of the formatter, which gives no text then.
    Changed,
}

/// The code and the comment of 1 line of the source.
#[derive(Clone, Default)]
struct Line {
    separate: bool,
    /// The tokens of the line, by their place in the list.
    tokens: Range<usize>,
    /// The bytes of the `//` comment the line ends with.
    comment: Option<Range<usize>>,
    /// A raw text of a line above goes over this line, so its code and
    /// its comment belong to the line the raw text starts on.
    inside: bool,
}

pub fn format(source: &str) -> Result<String, Refused> {
    let Scan {
        tokens,
        comments,
        error,
    } = scan(source, Origin::Program);
    if let Some(error) = error {
        return Err(Refused::Unparsed(error));
    }
    let notes =
        parse(source, tokens.clone(), &mut Program::default()).map_err(Refused::Unparsed)?;
    let layout = Layout {
        source,
        tokens: &tokens,
        notes: &notes,
    };
    let mut lines = lines(source, &tokens, &comments);
    separate_functions(&mut lines, &tokens, &notes, source);
    let text = layout.text(&lines);
    if reads_the_same(source, &tokens, &notes, &comments, &text) {
        Ok(text)
    } else {
        Err(Refused::Changed)
    }
}

/// The tokens and the comment of every line of the source, also of the
/// empty ones.
fn lines(source: &str, tokens: &[Token], comments: &[Range<usize>]) -> Vec<Line> {
    let starts: Vec<usize> = once(0)
        .chain(source.match_indices('\n').map(|(at, _)| at + 1))
        .collect();
    let mut lines = vec![Line::default(); starts.len()];
    // The line each line of the source belongs to.
    let mut home: Vec<usize> = (0..starts.len()).collect();
    for token in tokens {
        for line in token.pos.line..token.last_line {
            home[line] = home[token.pos.line - 1];
            lines[line].inside = true;
        }
    }
    for (at, token) in tokens.iter().enumerate() {
        if token.kind == TokenKind::End {
            continue;
        }
        let line = &mut lines[home[token.pos.line - 1]];
        if line.tokens.is_empty() {
            line.tokens.start = at;
        }
        line.tokens.end = at + 1;
    }
    for comment in comments {
        let line = starts.partition_point(|start| *start <= comment.start) - 1;
        lines[home[line]].comment = Some(comment.clone());
    }
    lines
}

fn separate_functions(lines: &mut Vec<Line>, tokens: &[Token], notes: &Notes, source: &str) {
    for &head in notes.function_heads.iter().rev() {
        let mut at = tokens[head].pos.line - 1;
        while lines[at].inside {
            at -= 1;
        }
        if lines[at].tokens.start < head {
            let line = &mut lines[at];
            let next = Line {
                tokens: head..line.tokens.end,
                comment: line.comment.take(),
                separate: true,
                inside: false,
            };
            line.tokens.end = head;
            lines.insert(at + 1, next);
            continue;
        }
        while at > 0
            && lines[at - 1].tokens.is_empty()
            && let Some(comment) = &lines[at - 1].comment
            && source[comment.clone()].starts_with("//")
        {
            at -= 1;
        }
        lines[at].separate = true;
    }
}

fn opens(kind: &TokenKind) -> bool {
    matches!(
        kind,
        TokenKind::LeftBrace | TokenKind::LeftParen | TokenKind::LeftBracket
    )
}

fn closes(kind: &TokenKind) -> bool {
    matches!(
        kind,
        TokenKind::RightBrace | TokenKind::RightParen | TokenKind::RightBracket
    )
}

/// A value goes on behind this token, so the line after it starts nothing
/// new.
fn continues(kind: &TokenKind) -> bool {
    matches!(
        kind,
        TokenKind::Plus
            | TokenKind::Minus
            | TokenKind::Star
            | TokenKind::Slash
            | TokenKind::Percent
            | TokenKind::Caret
            | TokenKind::Equals
            | TokenKind::PlusEquals
            | TokenKind::EqualEqual
            | TokenKind::NotEqual
            | TokenKind::Less
            | TokenKind::LessEqual
            | TokenKind::Greater
            | TokenKind::GreaterEqual
            | TokenKind::Arrow
            | TokenKind::Dot
            | TokenKind::DotDot
            | TokenKind::DotDotEqual
            | TokenKind::And
            | TokenKind::Or
            | TokenKind::Not
            | TokenKind::Xor
            | TokenKind::Shl
            | TokenKind::Shr
    )
}

/// A raw text over lines, with the indent of the line it starts on in
/// place of the spaces in front of its last line. That indent is cut from
/// its lines, so the text stays the same.
fn raw(source: &str, indent: &str, text: &mut String) {
    let lines: Vec<&str> = source.split('\n').collect();
    let last = lines[lines.len() - 1];
    let cut = last.len() - last.trim_start_matches([' ', '\t']).len();
    text.push_str(lines[0]);
    for (at, line) in lines.iter().enumerate().skip(1) {
        text.push('\n');
        let blank = line.trim_start_matches([' ', '\t']).is_empty();
        if blank && at + 1 < lines.len() && (!source.starts_with('#') || line.len() <= cut) {
            continue;
        }
        text.push_str(indent);
        text.push_str(line.get(cut..).unwrap_or_default());
    }
}

/// At most 1 empty line stands between 2 lines, and none at the start of
/// the file.
fn empty_line(wanted: bool, text: &mut String) {
    if wanted && !text.is_empty() {
        text.push('\n');
    }
}

struct Layout<'a> {
    source: &'a str,
    tokens: &'a [Token],
    notes: &'a Notes,
}

impl Layout<'_> {
    fn text(&self, lines: &[Line]) -> String {
        let mut text = String::new();
        // How many brackets are open in front of the line.
        let mut depth = 0_usize;
        // An empty line stands in front of the line.
        let mut empty = false;
        // The line before ends with a bracket that opens.
        let mut opened = false;
        // The line before ends in the middle of a value.
        let mut goes_on = false;
        for line in lines {
            if line.inside {
                continue;
            }
            empty |= line.separate;
            let code = &self.tokens[line.tokens.clone()];
            let Some(last) = code.last() else {
                if line.comment.is_none() {
                    empty = true;
                    continue;
                }
                empty_line(empty && !opened, &mut text);
                empty = false;
                opened = false;
                text.push_str(&INDENT.repeat(depth));
                self.comment(line, &mut text);
                text.push('\n');
                continue;
            };
            let closers = code.iter().take_while(|token| closes(&token.kind)).count();
            empty_line(empty && !opened && closers == 0, &mut text);
            empty = false;
            let level = depth.saturating_sub(closers) + usize::from(goes_on && closers == 0);
            text.push_str(&INDENT.repeat(level));
            self.code(line, level, &mut text);
            self.comment(line, &mut text);
            text.push('\n');
            let before = depth;
            for token in code {
                if opens(&token.kind) {
                    depth += 1;
                } else if closes(&token.kind) {
                    depth = depth.saturating_sub(1);
                }
            }
            opened = opens(&last.kind);
            // The `>` of a type ends it, where the one of `a > b` has a
            // value behind it.
            let ends_type = last.kind == TokenKind::Greater && self.bracket(line.tokens.end - 1);
            // A line that opens a bracket is indented by it already.
            goes_on = depth <= before && continues(&last.kind) && !ends_type;
        }
        text
    }

    /// The tokens of a line with the spaces between them. `level` is the
    /// indent of the line.
    fn code(&self, line: &Line, level: usize, text: &mut String) {
        for at in line.tokens.clone() {
            if at > line.tokens.start && self.gap(at - 1, at) {
                text.push(' ');
            }
            let token = &self.tokens[at];
            // A `>=` that ends a type is its `>` and a `=`.
            if token.kind == TokenKind::GreaterEqual && self.bracket(at) {
                text.push_str("> =");
            } else if token.last_line > token.pos.line {
                raw(
                    &self.source[token.range.clone()],
                    &INDENT.repeat(level),
                    text,
                );
            } else {
                text.push_str(&self.source[token.range.clone()]);
            }
        }
    }

    /// The comment of a line. Behind code it keeps the spaces in front of
    /// it as typed, so a row of comments that stand under each other stays
    /// one.
    fn comment(&self, line: &Line, text: &mut String) {
        let Some(comment) = &line.comment else {
            return;
        };
        if let Some(last) = line.tokens.clone().last() {
            let end = self.tokens[last].range.end;
            let typed = self.source[end..comment.start].chars().count();
            text.push_str(&" ".repeat(typed.max(1)));
        }
        text.push_str(self.source[comment.clone()].trim_end());
    }

    /// A space stands between the tokens at `left` and `right` of the
    /// list, which are neighbors on a line.
    fn gap(&self, left: usize, right: usize) -> bool {
        if self.power(left) || self.power(right) || self.noted(&self.notes.negations, left) {
            return false;
        }
        // The `< >` of a type stands right at the 2 names it is between.
        let opens_type = self.tokens[left].kind == TokenKind::Less && self.bracket(left);
        if opens_type || self.bracket(right) {
            return false;
        }
        // The `(` of a call with its `T` written stands right at the `>`,
        // like `zero<F64>()`.
        if self.bracket(left) && self.tokens[right].kind == TokenKind::LeftParen {
            return false;
        }
        // The `[` of an index stands right at its value, like `xs[0]`. Any
        // other `[` starts a value of its own.
        if self.noted(&self.notes.index_brackets, right) {
            return false;
        }
        // The head of a function made in place stands right at its `fn`,
        // like `fn[step](a: F64)`.
        if self.noted(&self.notes.lambda_heads, right) {
            return false;
        }
        if self.noted(&self.notes.header_tokens, right) {
            return false;
        }
        // The name `[]=` of a method is 1 word.
        if self.tokens[left].kind == TokenKind::RightBracket
            && self.tokens[right].kind == TokenKind::Equals
            && left > 0
            && self.noted(&self.notes.operator_names, left - 1)
        {
            return false;
        }
        match (&self.tokens[left].kind, &self.tokens[right].kind) {
            // A value in the braces of a text stands right at them, like
            // `"total {sum}"`.
            (TokenKind::TextStart(_) | TokenKind::TextMiddle(_), _)
            | (_, TokenKind::TextMiddle(_) | TokenKind::TextEnd(_)) => false,
            // The `..` of a hidden body in an export, `{ .. }` and
            // `{ self = .. }`. The `..` of a range stands right at its 2
            // ends, like `1..n`, and never at these places.
            (TokenKind::LeftBrace | TokenKind::Equals, TokenKind::DotDot)
            | (TokenKind::DotDot, TokenKind::RightBrace | TokenKind::Mut) => true,
            (
                _,
                TokenKind::RightParen
                | TokenKind::Comma
                | TokenKind::Semicolon
                | TokenKind::Colon
                | TokenKind::Dot
                | TokenKind::DotDot
                | TokenKind::DotDotEqual
                | TokenKind::PlusPlus
                | TokenKind::RightBracket
                | TokenKind::Question
                | TokenKind::Exclamation,
            )
            | (
                TokenKind::LeftParen
                | TokenKind::LeftBracket
                | TokenKind::Dot
                | TokenKind::DotDot
                | TokenKind::DotDotEqual,
                _,
            )
            | (TokenKind::LeftBrace, TokenKind::RightBrace) => false,
            // A `(` right behind a name holds what a call or a function
            // takes. The `(` that starts the value of an arm keeps its
            // space, right at the case it would hold names.
            (before, TokenKind::LeftParen) => {
                !matches!(before, TokenKind::Ident(_)) || self.noted(&self.notes.arm_parens, right)
            }
            _ => true,
        }
    }

    /// The token is a `^` that stands right at its 2 values, like the one
    /// of `a^2`. As the name of a method it is a word like any other. And
    /// behind a `}` it has a space on both sides, `C { r: 1 i: 0 }^a` is
    /// hard to read.
    fn power(&self, at: usize) -> bool {
        self.tokens[at].kind == TokenKind::Caret
            && !self.noted(&self.notes.operator_names, at)
            && (at == 0 || self.tokens[at - 1].kind != TokenKind::RightBrace)
    }

    /// The token is a `<` or a `>` around the type of a template struct,
    /// like the 2 of `Pair<F64>`.
    fn bracket(&self, at: usize) -> bool {
        self.noted(&self.notes.type_brackets, at)
    }

    /// The parser noted the token at `at`. It notes them in their order.
    fn noted(&self, places: &[usize], at: usize) -> bool {
        places.binary_search(&at).is_ok()
    }
}

fn reads_the_same(
    source: &str,
    tokens: &[Token],
    notes: &Notes,
    comments: &[Range<usize>],
    text: &str,
) -> bool {
    let after = scan(text, Origin::Program);
    let new_line = |tokens: &[Token], at: usize| {
        at > 0
            && tokens[at].kind != TokenKind::End
            && tokens[at - 1].last_line < tokens[at].pos.line
    };
    let mut before = Vec::new();
    for (at, token) in tokens.iter().enumerate() {
        let starts =
            new_line(tokens, at) || (at > 0 && notes.function_heads.binary_search(&at).is_ok());
        if token.kind == TokenKind::GreaterEqual && notes.type_brackets.binary_search(&at).is_ok() {
            before.push((TokenKind::Greater, starts));
            before.push((TokenKind::Equals, false));
        } else {
            before.push((token.kind.clone(), starts));
        }
    }
    after.error.is_none()
        && before.len() == after.tokens.len()
        && before.iter().enumerate().all(|(at, (kind, starts))| {
            *kind == after.tokens[at].kind && *starts == new_line(&after.tokens, at)
        })
        && comments.len() == after.comments.len()
        && comments
            .iter()
            .zip(&after.comments)
            .all(|(old, new)| source[old.clone()].trim_end() == text[new.clone()].trim_end())
}

#[cfg(test)]
mod tests {
    use std::{
        fs::{read_dir, read_to_string},
        path::{Path, PathBuf},
    };

    use super::*;
    use crate::{export, library::FILES};

    fn formatted(source: &str) -> String {
        format(source).unwrap()
    }

    #[test]
    fn a_child_struct_keeps_its_parent() {
        assert_eq!(
            formatted("Dog:Animal{breed:Text}\n"),
            "Dog: Animal { breed: Text }\n"
        );
        assert_eq!(
            formatted("Cat : geo.Animal {\nlives:I64\n}\n"),
            "Cat: geo.Animal {\n    lives: I64\n}\n"
        );
    }

    #[test]
    fn the_spaces_of_a_line_follow_its_operators() {
        assert_eq!(formatted("f F64=a^2+3*a\n"), "f F64 = a^2 + 3 * a\n");
        assert_eq!(
            formatted("area( width:F64 ,height :F64 )->F64{width*height}\n"),
            "area(width: F64, height: F64) -> F64 { width * height }\n"
        );
        assert_eq!(
            formatted("main{print (f( 1,2 ) . x)}\n"),
            "main { print(f(1, 2).x) }\n"
        );
        assert_eq!(
            formatted("main{p=Point{x:1 y:2}\nq=Empty{ }\n}\n"),
            "main { p = Point { x: 1 y: 2 }\n    q = Empty {}\n}\n"
        );
        assert_eq!(
            formatted("main{if a<=1{stepped ;}else{print(1)}}\n"),
            "main { if a <= 1 { stepped; } else { print(1) } }\n"
        );
        assert_eq!(
            formatted("main{x=1\nx+=2\nx ++\n}\n"),
            "main { x = 1\n    x += 2\n    x++\n}\n"
        );
    }

    #[test]
    fn a_value_in_the_braces_of_a_text_stands_right_at_them() {
        assert_eq!(
            formatted("main{print(\"a {  x+1 } b {f( 2 )}\\{ c\")}\n"),
            "main { print(\"a {x + 1} b {f(2)}\\{ c\") }\n"
        );
        assert_eq!(
            formatted("main{print(\"{ Point{x:1 y:2} }{\"in\"}\")}\n"),
            "main { print(\"{Point { x: 1 y: 2 }}{\"in\"}\") }\n"
        );
    }

    #[test]
    fn a_power_has_no_spaces_and_a_minus_in_front_of_a_value_none_behind_it() {
        assert_eq!(
            formatted("main{x= - a - - b\nprint(2 ^ - 1 + (1+2) ^ (3))}\n"),
            "main { x = -a - -b\n    print(2^-1 + (1 + 2)^(3)) }\n"
        );
        // Behind a `}` a power keeps its spaces.
        assert_eq!(
            formatted("main{print(C{r:1 i:0}^a)}\n"),
            "main { print(C { r: 1 i: 0 } ^ a) }\n"
        );
    }

    #[test]
    fn the_angle_brackets_of_a_type_stand_at_its_names() {
        assert_eq!(
            formatted("Line{from:Pair< Pair <F64> > to:Pair}\n"),
            "Line { from: Pair<Pair<F64>> to: Pair }\n"
        );
        assert_eq!(
            formatted("scale( p:Pair < T > ,k:F64 )->Pair<T>{p}\n"),
            "scale(p: Pair<T>, k: F64) -> Pair<T> { p }\n"
        );
        // A `>=` behind a type is its `>` and a `=`.
        assert_eq!(
            formatted("total Pair<F64>=a.first\nmain{x:Pair<Pair<F64>>=p\n}\n"),
            "total Pair<F64> = a.first\n\nmain { x: Pair<Pair<F64>> = p\n}\n"
        );
        // The `>` of a type ends its line, the one of a condition has a
        // value behind it.
        assert_eq!(
            formatted(
                "Line {\nfrom: Pair<F64>\nto: Pair<F64>\n}\nmain {\nif a >\nb { print(a) }\n}\n"
            ),
            "Line {\n    from: Pair<F64>\n    to: Pair<F64>\n}\n\nmain {\n    if a >\n        b { print(a) }\n}\n"
        );
    }

    #[test]
    fn a_list_stands_in_its_brackets_and_an_index_at_its_value() {
        assert_eq!(
            formatted(
                "main{xs:[F64]=[ 3 1  -4 ]\nd:[Ip:F64?]=[ : ]\nprint(xs[0]+xs[ 1 ])\nfor x in xs{print(x)}\n}\n"
            ),
            "main { xs: [F64] = [3 1 -4]
    d: [Ip: F64?] = [:]
    print(xs[0] + xs[1])
    for x in xs { print(x) }
}
"
        );
        // A list that goes over lines is indented by its `[`.
        assert_eq!(
            formatted("main{\ngrid=[\n[1 0]\n[0 1]\n]\n}\n"),
            "main {\n    grid = [\n        [1 0]\n        [0 1]\n    ]\n}\n"
        );
    }

    #[test]
    fn a_question_mark_and_an_exclamation_stand_at_their_value() {
        assert_eq!(
            formatted("main{x=f(1)!\ny=g(x)? +1\nprint(xs![0].count ==x! ,y)}\n"),
            "main { x = f(1)!\n    y = g(x)? + 1\n    print(xs![0].count == x!, y) }\n"
        );
    }

    #[test]
    fn a_range_stands_at_its_ends_and_a_word_of_logic_has_spaces() {
        assert_eq!(
            formatted("main{for i=1 ..= 3{print(i)}}\n"),
            "main { for i = 1..=3 { print(i) } }\n"
        );
        assert_eq!(
            formatted(
                "main{for i=1 .. n-1{if not done and(i>0 or i<=-1){break}\ncontinue}\nwhile 0<=x<1{x+=1}\n}\n"
            ),
            "main { for i = 1..n - 1 { if not done and (i > 0 or i <= -1) { break }
        continue }
    while 0 <= x < 1 { x += 1 }
}
"
        );
        // A line that ends with a word of logic goes on in the next one.
        assert_eq!(
            formatted("main{\nok=a>0 and\nb<1\n}\n"),
            "main {\n    ok = a > 0 and\n        b < 1\n}\n"
        );
    }

    #[test]
    fn a_hidden_body_of_an_export_keeps_its_spaces() {
        assert_eq!(
            formatted(
                "area(w:F64,h:F64)->F64{..}
P{
move F64->F64{self=..}
}
"
            ),
            "area(w: F64, h: F64) -> F64 { .. }
P {
    move F64 -> F64 { self = .. }
}
"
        );
        // A type and a struct value can have their library in front.
        assert_eq!(
            formatted(
                "f(p:geo . Point,k:F64)->geo.Point=geo.Point{x:k y:geo.TAU}
"
            ),
            "f(p: geo.Point, k: F64) -> geo.Point = geo.Point { x: k y: geo.TAU }
"
        );
    }

    #[test]
    fn an_operator_that_names_a_method_is_a_word() {
        let source = "V{x:F64 y:F64}\nV{\n+V=V{x:x+a.x y:y+a.y}\n-=V{x:-x y:-y}\n^F64=self\n}\n";
        assert_eq!(
            formatted(source),
            "V { x: F64 y: F64 }
V {
    + V = V { x: x + a.x y: y + a.y }

    - = V { x: -x y: -y }

    ^ F64 = self
}
"
        );
    }

    /// `Dot (1 + 1) * 2` is the case `Dot` with a value. With no space it
    /// would be the case with a name for its value.
    #[test]
    fn an_arm_keeps_the_space_in_front_of_a_value_in_brackets() {
        let source = "Shape {\nCircle( F64 )\nRect(F64   F64)\n  Dot\n}\n\nmain {\ns = Shape.Rect(3   -4)\nx = s {\nCircle(r)   r\nDot (1+1)*2\n_ 0\n}\n}\n";
        assert_eq!(
            formatted(source),
            "Shape {
    Circle(F64)
    Rect(F64 F64)
    Dot
}

main {
    s = Shape.Rect(3 -4)
    x = s {
        Circle(r) r
        Dot (1 + 1) * 2
        _ 0
    }
}
"
        );
    }

    #[test]
    fn the_brackets_set_the_indent_and_the_empty_lines_shrink() {
        let source = "\n\nmain {\n\nx = (1 +\n2)\n        if x > 1 {\nprint(x)\n\n}\n\n\n    y = x +\n    1\n\n}";
        assert_eq!(
            formatted(source),
            "main {
    x = (1 +
        2)
    if x > 1 {
        print(x)
    }

    y = x +
        1
}
"
        );
    }

    #[test]
    fn a_comment_stays_with_the_spaces_in_front_of_it() {
        let source = "// top  \nmain { // start\n  x = 1   // one\n        // alone\n\n  print(x)// out\n}\n";
        assert_eq!(
            formatted(source),
            "// top
main { // start
    x = 1   // one
    // alone

    print(x) // out
}
"
        );
    }

    #[test]
    fn the_lines_stay_as_typed() {
        let source = "Counter { count: F64 }

Counter {
    bump { count = count + 1 }

    next { count = count + 1 count }
}
";
        assert_eq!(formatted(source), source);
        assert_eq!(formatted(""), "");
    }

    #[test]
    fn a_text_that_does_not_parse_gets_no_format() {
        let Err(Refused::Unparsed(error)) = format("main {\n    print(1 +)\n}\n") else {
            panic!("a broken formula was formatted");
        };
        assert_eq!(
            error.describe("<stdin>"),
            "<stdin>:2:14: expected a number, a name or `(`, found `)`"
        );
        let Err(Refused::Unparsed(error)) = format("main {\n    x = 1 $\n}\n") else {
            panic!("an unknown character was formatted");
        };
        assert_eq!(
            error.describe("<stdin>"),
            "<stdin>:2:11: unexpected character `$`"
        );
    }

    /// The `.hl` files in a folder and in the folders below it.
    fn sources(folder: &Path, found: &mut Vec<PathBuf>) {
        for entry in read_dir(folder).unwrap() {
            let path = entry.unwrap().path();
            if path.is_dir() {
                sources(&path, found);
            } else if path.extension().is_some_and(|ending| ending == "hl") {
                found.push(path);
            }
        }
    }

    /// Every file of Hilen this repo has is formatted, and a second format
    /// changes nothing.
    #[test]
    fn the_standard_library_and_the_examples_are_formatted() {
        let root = Path::new(env!("CARGO_MANIFEST_DIR"));
        for folder in ["std", "tests/sources", "examples"] {
            let mut paths = Vec::new();
            sources(&root.join(folder), &mut paths);
            match folder {
                "std" => assert_eq!(paths.len(), FILES.len() + 1),
                "tests/sources" => assert_eq!(paths.len(), 17),
                _ => {}
            }
            for path in paths {
                let text = read_to_string(&path).unwrap();
                // `export.hl` is a list of names, which `hl fmt` writes
                // as such.
                let format = |text: &str| {
                    if path.ends_with(export::FILE) {
                        export::format(text).unwrap()
                    } else {
                        formatted(text)
                    }
                };
                let once = format(&text);
                assert_eq!(format(&once), once, "{}", path.display());
                // The examples and the sources of the tests are as the
                // formatter leaves them. The standard library keeps its
                // comments in columns by hand.
                if folder != "std" {
                    assert_eq!(once, text, "{}", path.display());
                }
            }
        }
    }
}

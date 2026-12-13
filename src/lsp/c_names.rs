//! Where a text of C declares a name, for the jumps and the hovers in the C
//! of a file and in `runtime.h`. Both texts come from math, so each
//! declaration has a known form: outside a function it starts at the start
//! of its line, and in a function each local has a line of its own.

use std::ops::Range;

/// Where a name is declared: the bytes of the name there, and the C a
/// hover shows of it.
#[derive(Debug, PartialEq, Eq)]
pub(super) struct Declared {
    pub(super) name: Range<usize>,
    pub(super) shown: String,
}

/// The words of C that no declaration starts with.
const STATEMENTS: &[&str] = &[
    "return", "if", "else", "while", "for", "do", "switch", "case", "goto", "break", "continue",
    "default", "sizeof",
];

#[derive(Clone, Copy)]
struct Line<'a> {
    start: usize,
    text: &'a str,
}

impl Line<'_> {
    /// The line starts with code, not with a space, a `}` or a comment.
    fn at_top(&self) -> bool {
        self.text
            .chars()
            .next()
            .is_some_and(|first| first.is_alphabetic() || first == '_')
    }
}

fn lines_of(text: &str) -> Vec<Line<'_>> {
    let mut start = 0;
    text.split_inclusive('\n')
        .map(|raw| {
            let line = Line {
                start,
                text: raw.trim_end_matches(['\n', '\r']),
            };
            start += raw.len();
            line
        })
        .collect()
}

fn is_letter(letter: char) -> bool {
    letter.is_alphanumeric() || letter == '_'
}

/// The names in `text`, each with its bytes.
fn words(text: &str) -> Vec<(Range<usize>, &str)> {
    let mut found = Vec::new();
    let mut start = None;
    for (at, letter) in text.char_indices().chain([(text.len(), ' ')]) {
        match (start, is_letter(letter)) {
            (None, true) => start = Some(at),
            (Some(from), false) => {
                let word = &text[from..at];
                if !word.starts_with(|first: char| first.is_ascii_digit()) {
                    found.push((from..at, word));
                }
                start = None;
            }
            _ => {}
        }
    }
    found
}

/// The bytes of the name of C at `byte`, also when `byte` is right behind
/// it.
pub(super) fn word_at(text: &str, byte: usize) -> Option<Range<usize>> {
    let start = text
        .get(..byte)?
        .char_indices()
        .rev()
        .take_while(|(_, letter)| is_letter(*letter))
        .last()
        .map_or(byte, |(at, _)| at);
    let end = text[byte..]
        .char_indices()
        .find(|(_, letter)| !is_letter(*letter))
        .map_or(text.len(), |(at, _)| byte + at);
    let word = &text[start..end];
    (!word.is_empty() && !word.starts_with(|first: char| first.is_ascii_digit()))
        .then_some(start..end)
}

/// The declaration of the name `name` that the text uses at the byte
/// `at`: a parameter or a local of the function around `at`, else a
/// declaration outside the functions. A definition wins over a
/// declaration that only names the thing, like the head of a function
/// above its code.
pub(super) fn declared(text: &str, name: &str, at: usize) -> Option<Declared> {
    let lines = lines_of(text);
    if let Some(found) = local(&lines, name, at) {
        return Some(found);
    }
    let mut named = None;
    let mut row = 0;
    while row < lines.len() {
        let line = lines[row];
        let block = block_end(&lines, row);
        if line.at_top()
            && let Some((bytes, defines)) = top_name(&lines, row, block)
            && &text[bytes.clone()] == name
        {
            let found = Declared {
                name: bytes,
                shown: shown(&lines, row, block),
            };
            if defines {
                return Some(found);
            }
            named.get_or_insert(found);
        }
        row = block + 1;
    }
    named
}

/// The last row of the item that starts at `row`: the row of the `}` that
/// closes a line ending with `{`, else `row` itself.
fn block_end(lines: &[Line], row: usize) -> usize {
    let line = lines[row];
    if !line.at_top() || !line.text.ends_with('{') {
        return row;
    }
    lines[row + 1..]
        .iter()
        .position(|line| line.text.starts_with('}'))
        .map_or(lines.len() - 1, |found| row + 1 + found)
}

/// The name an item outside the functions declares, as bytes of the text,
/// and whether the item defines it.
fn top_name(lines: &[Line], row: usize, end: usize) -> Option<(Range<usize>, bool)> {
    let line = lines[row];
    let text = line.text;
    let place = |bytes: Range<usize>| line.start + bytes.start..line.start + bytes.end;
    let found = words(text);
    let first = found.first().map(|(_, word)| *word)?;
    if first == "_Static_assert" {
        return None;
    }
    if first == "typedef" {
        // `typedef struct { } name;` names the type on the line of its `}`.
        if text.ends_with('{') {
            let close = lines[end];
            let (bytes, _) = words(close.text).into_iter().next()?;
            return Some((close.start + bytes.start..close.start + bytes.end, true));
        }
        // A type of a function names itself in `(*name)`.
        if let Some(open) = text.find("(*") {
            let (bytes, _) = words(&text[open..]).into_iter().next()?;
            return Some((place(open + bytes.start..open + bytes.end), true));
        }
        let (bytes, _) = found.last()?;
        // `typedef struct Point Point;` only names a struct defined below.
        let defines = !(found.len() == 4 && found[1].1 == "struct");
        return Some((place(bytes.clone()), defines));
    }
    if first == "struct" && found.len() >= 2 {
        return Some((place(found[1].0.clone()), text.ends_with('{')));
    }
    let paren = text.find('(');
    let equals = text.find('=');
    if let Some(equals) = equals.filter(|equals| paren.is_none_or(|paren| *equals < paren)) {
        let before = text[..equals].find('[').unwrap_or(equals);
        let (bytes, _) = found.iter().rev().find(|(bytes, _)| bytes.end <= before)?;
        return Some((place(bytes.clone()), true));
    }
    let paren = paren?;
    let (bytes, _) = found.iter().rev().find(|(bytes, _)| bytes.end <= paren)?;
    Some((place(bytes.clone()), text.ends_with('{')))
}

/// The C a hover shows of the item from `row` to `end`: the comment right
/// above it, then its lines, a function with no code.
fn shown(lines: &[Line], row: usize, end: usize) -> String {
    let line = lines[row];
    let head =
        line.text.contains('(') && !line.text.contains('=') && !line.text.starts_with("typedef");
    let mut parts: Vec<&str> = comment_above(lines, row);
    if head {
        parts.push(line.text.trim_end_matches(['{', ';', ' ']));
    } else {
        parts.extend(lines[row..=end].iter().map(|line| line.text));
    }
    parts.join("\n")
}

/// The lines of the comment right above `row`, in their order.
fn comment_above<'a>(lines: &[Line<'a>], row: usize) -> Vec<&'a str> {
    let mut first = row;
    let mut open = false;
    while first > 0 {
        let text = lines[first - 1].text.trim_start();
        if open || text.ends_with("*/") {
            open = !text.starts_with("/*");
            first -= 1;
        } else if text.starts_with("//") {
            first -= 1;
        } else {
            break;
        }
    }
    lines[first..row].iter().map(|line| line.text).collect()
}

/// A parameter or a local named `name` of the function whose code holds
/// the byte `at`.
fn local(lines: &[Line], name: &str, at: usize) -> Option<Declared> {
    let mut row = 0;
    while row < lines.len() {
        let end = block_end(lines, row);
        let line = lines[row];
        let last = lines[end];
        let function = line.at_top() && line.text.ends_with('{') && line.text.contains('(');
        if function && (line.start..last.start + last.text.len()).contains(&at) {
            let body = &lines[row + 1..end.max(row + 1)];
            return parameter(line, name)
                .or_else(|| body.iter().find_map(|line| declares(*line, name)));
        }
        row = end + 1;
    }
    None
}

/// The parameter `name` in the head of a function.
fn parameter(head: Line, name: &str) -> Option<Declared> {
    let open = head.text.find('(')?;
    let close = head.text.rfind(')')?;
    let mut from = open + 1;
    for part in head.text[open + 1..close].split(',') {
        let found = words(part);
        if found.len() >= 2
            && let Some((bytes, word)) = found.last()
            && *word == name
        {
            let start = head.start + from + bytes.start;
            return Some(Declared {
                name: start..start + word.len(),
                shown: part.trim().to_string(),
            });
        }
        from += part.len() + 1;
    }
    None
}

/// The local `name` when `line` declares it, like `double *at = ...;`. A
/// declaration is a type, then the name, then `=`, `;` or `[`.
fn declares(line: Line, name: &str) -> Option<Declared> {
    let text = line.text;
    let code = text.trim_start();
    let indent = text.len() - code.len();
    let end = code.find(['=', ';', '[', '(', ':'])?;
    if !matches!(code.as_bytes()[end], b'=' | b';' | b'[') {
        return None;
    }
    let found = words(&code[..end]);
    let (bytes, word) = found.last()?;
    let typed = found.len() >= 2 && !STATEMENTS.contains(&found[0].1);
    let only_words = code[..end]
        .chars()
        .all(|letter| is_letter(letter) || letter == '*' || letter.is_whitespace());
    if *word != name || !typed || !only_words {
        return None;
    }
    let start = line.start + indent + bytes.start;
    Some(Declared {
        name: start..start + word.len(),
        shown: code[..bytes.end].to_string(),
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    const C: &str = r#"#include "runtime.h"

typedef struct Point Point;

struct Point {
    double x;
    double y;
};

static math_rt_text *shout(math_rt_text *a);
Point math_fn_geo_origin(void);

static const math_rt_type table_Text_list = {
    .size = 8,
};

static math_rt_text *shout(math_rt_text *a) {
    math_rt_text *joined = math_rt_join(a, "!");
    return joined;
}

static void math_main(void) {
    math_rt_text *word = NULL;
    Point p = {0};
    word = shout(word);
    math_rt_release(names, &table_Text_list);
}
"#;

    fn at(text: &str, what: &str, nth: usize) -> usize {
        text.match_indices(what).nth(nth).map(|(at, _)| at).unwrap()
    }

    fn line_of(text: &str, byte: usize) -> &str {
        let start = text[..byte].rfind('\n').map_or(0, |at| at + 1);
        let end = text[byte..].find('\n').map_or(text.len(), |at| byte + at);
        &text[start..end]
    }

    #[test]
    fn each_name_of_c_finds_where_it_is_declared() {
        let use_of = |name: &str, nth: usize| {
            let byte = at(C, name, nth);
            let found = declared(C, name, byte).unwrap_or_else(|| panic!("{name}"));
            assert_eq!(&C[found.name.clone()], name);
            (line_of(C, found.name.start), found.shown)
        };
        // A function jumps to its code, not to its head above it.
        let (line, shown) = use_of("shout", 2);
        assert_eq!(line, "static math_rt_text *shout(math_rt_text *a) {");
        assert_eq!(shown, "static math_rt_text *shout(math_rt_text *a)");
        // A struct shows its fields.
        let (line, shown) = use_of("Point", 3);
        assert_eq!(line, "struct Point {");
        assert!(shown.contains("double y;"), "{shown}");
        let (line, _) = use_of("table_Text_list", 1);
        assert_eq!(line, "static const math_rt_type table_Text_list = {");
        // A function of another unit has only its head.
        let (line, shown) = use_of("math_fn_geo_origin", 0);
        assert_eq!(line, "Point math_fn_geo_origin(void);");
        assert_eq!(shown, "Point math_fn_geo_origin(void)");
        // A local and a parameter, each in its own function.
        let (line, shown) = use_of("word", 1);
        assert_eq!(line, "    math_rt_text *word = NULL;");
        assert_eq!(shown, "math_rt_text *word");
        let found = declared(C, "a", at(C, "join(a", 0) + 5).unwrap();
        assert_eq!(&C[found.name.clone()], "a");
        assert_eq!(
            line_of(C, found.name.start),
            "static math_rt_text *shout(math_rt_text *a) {"
        );
        assert_eq!(found.shown, "math_rt_text *a");
        assert_eq!(declared(C, "word", at(C, "joined", 1)), None);
    }

    #[test]
    fn the_runtime_shows_a_function_with_its_comment() {
        let text = "/* Says what went wrong\n   and stops. */\nvoid math_rt_fail(const char *message);\n\ntypedef struct {\n    int64_t count;\n} math_rt_list;\n";
        let found = declared(text, "math_rt_fail", usize::MAX).unwrap();
        assert_eq!(
            found.shown,
            "/* Says what went wrong\n   and stops. */\nvoid math_rt_fail(const char *message)"
        );
        let found = declared(text, "math_rt_list", usize::MAX).unwrap();
        assert_eq!(line_of(text, found.name.start), "} math_rt_list;");
        assert!(found.shown.contains("int64_t count;"), "{}", found.shown);
        assert_eq!(word_at("a math_rt_list *b", 7), Some(2..14));
        assert_eq!(word_at("a math_rt_list *b", 14), Some(2..14));
        assert_eq!(word_at("x = 25;", 5), None);
    }
}

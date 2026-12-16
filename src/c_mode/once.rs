//! A C local that only holds what a call gives, what a place holds or a
//! cast goes back into the line that reads it, when that is the next line
//! and the only one. The call
//! then runs inside that line, so the line must compute nothing that C
//! could run in another order than the call: no other call beside the ones
//! that take its value or only compute a number, no read through an
//! address, and nothing that decides whether the call runs. The `self` of a
//! method that changes its struct is an address, but only that method
//! changes the struct while it runs, so a read through it counts as a read
//! of a local.

use std::{
    collections::{HashMap, HashSet},
    ops::Range,
};

use super::{
    emit::{Given, Node},
    helpers::TABLE,
    names::Names,
    tokens::{Kind, Token, calls, piece, tokens, value_before},
};

/// The name each local of a call is made from.
pub(super) const GIVEN: &str = "given";

/// Operators that give a place a new value.
const WRITES: &[&str] = &[
    "=", "+=", "-=", "*=", "/=", "%=", "&=", "|=", "^=", "<<=", ">>=", "++", "--",
];

/// Operators that decide whether the value behind them runs.
const CHOICES: &[&str] = &["?", ":", "&&", "||"];

/// The functions of the C library that only compute a number from their
/// values. Hilen reads no `errno`, so the order of their calls never shows.
pub(super) const PURE: &[&str] = &[
    "sin", "cos", "tan", "asin", "acos", "atan", "atan2", "sinh", "cosh", "tanh", "exp", "log",
    "log2", "log10", "sqrt", "floor", "ceil", "round", "trunc", "pow",
];

/// Puts each call a local of `Frame::given` or `Frame::temp` holds into the
/// line that reads the local, where it can. The locals that stay are named
/// again in order, each from its own base.
/// `pointers` are the C names of the `self` of a method that changes its
/// struct.
pub(super) fn fold(
    nodes: &mut Vec<Node>,
    names: &mut Names,
    pointers: &[String],
    pure: &HashSet<String>,
) {
    let mut all = Vec::new();
    givens(nodes, &mut all);
    if all.is_empty() {
        return;
    }
    let mut counts: HashMap<String, usize> =
        all.iter().map(|(name, _)| (name.clone(), 0)).collect();
    count(nodes, &mut counts);
    fold_block(nodes, &counts, pointers, pure);
    let mut kept = Vec::new();
    givens(nodes, &mut kept);
    for (name, _) in &all {
        names.give_up(name);
    }
    let renamed: HashMap<String, String> = kept
        .into_iter()
        .filter_map(|(old, base)| {
            let new = names.local(&base);
            (new != old).then_some((old, new))
        })
        .collect();
    if !renamed.is_empty() {
        rename(nodes, &renamed);
    }
}

/// The name and the base of the name of each local of a call.
fn givens(nodes: &[Node], out: &mut Vec<(String, String)>) {
    for node in nodes {
        match node {
            Node::Line {
                given: Some(given), ..
            } => out.push((given.name.clone(), given.base.clone())),
            Node::Line { .. } => {}
            Node::Nest { arms, .. } => {
                for (_, inner) in arms {
                    givens(inner, out);
                }
            }
        }
    }
}

/// How often each name of `counts` stands in the lines.
fn count(nodes: &[Node], counts: &mut HashMap<String, usize>) {
    for node in nodes {
        match node {
            Node::Line { text, .. } => count_in(text, counts),
            Node::Nest { arms, .. } => {
                for (head, inner) in arms {
                    count_in(head, counts);
                    count(inner, counts);
                }
            }
        }
    }
}

fn count_in(text: &str, counts: &mut HashMap<String, usize>) {
    for token in tokens(text) {
        if token.kind == Kind::Word
            && let Some(count) = counts.get_mut(piece(text, &token))
        {
            *count += 1;
        }
    }
}

fn fold_block(
    nodes: &mut Vec<Node>,
    counts: &HashMap<String, usize>,
    pointers: &[String],
    pure: &HashSet<String>,
) {
    for node in nodes.iter_mut() {
        if let Node::Nest { arms, .. } = node {
            for (_, inner) in arms {
                fold_block(inner, counts, pointers, pure);
            }
        }
    }
    for at in (0..nodes.len().saturating_sub(1)).rev() {
        let Node::Line {
            given: Some(given),
            mark,
            ..
        } = &nodes[at]
        else {
            continue;
        };
        // Its own line and the one that reads it.
        if counts.get(&given.name) != Some(&2) {
            continue;
        }
        let (given, mark) = (given.clone(), *mark);
        let folded = match &mut nodes[at + 1] {
            Node::Line {
                text, mark: next, ..
            } => fold_into(text, next, &given, mark, (pointers, pure)),
            Node::Nest {
                arms, mark: next, ..
            } => arms
                .first_mut()
                .is_some_and(|(head, _)| fold_into(head, next, &given, mark, (pointers, pure))),
        };
        if folded {
            nodes.remove(at);
        }
    }
}

/// Puts the call into `text`, the line behind its local. A line that
/// stands for another line of the source takes no call.
fn fold_into(
    text: &mut String,
    next: &mut Option<usize>,
    given: &Given,
    mark: Option<usize>,
    (pointers, pure): (&[String], &HashSet<String>),
) -> bool {
    if mark.is_some() && next.is_some() && mark != *next {
        return false;
    }
    let Some(folded) = put_back(text, given, pointers, pure) else {
        return false;
    };
    *text = folded;
    if next.is_none() {
        *next = mark;
    }
    true
}

/// The text with the call of `given` in the place of its local, or None
/// when the call cannot run there in the same order. A call of a method
/// that changes its struct goes only into a line that does not name that
/// struct.
fn put_back(
    text: &str,
    given: &Given,
    pointers: &[String],
    pure: &HashSet<String>,
) -> Option<String> {
    let name = given.name.as_str();
    let tokens = tokens(text);
    let part = &tokens[first_part(text, &tokens)?];
    let at = part
        .iter()
        .position(|token| token.kind == Kind::Word && piece(text, token) == name)?;
    let value = match &given.cast {
        // A field or an element of the value needs the cast in `( )`.
        Some(cast)
            if part
                .get(at + 1)
                .is_some_and(|next| matches!(piece(text, next), "->" | "." | "[")) =>
        {
            format!("(({cast}){})", given.value)
        }
        Some(cast) => format!("({cast}){}", given.value),
        // A field behind a read through a pointer needs it in `( )`.
        None if is_deref(&given.value) && !given.value.starts_with('(') => {
            format!("({})", given.value)
        }
        None => given.value.clone(),
    };
    let value = value.as_str();
    // An element written by the line, `*at = value;`, is found while C
    // computes the value, in either order, so the value must not name the
    // list.
    let assign = part
        .iter()
        .position(|token| piece(text, token) == "=")
        .filter(|equals| {
            given.cast.is_some()
                && at < *equals
                && !part[equals + 1..].iter().any(|token| {
                    token.kind == Kind::Word && handed(value).contains(&piece(text, token))
                })
        });
    match &given.changes {
        Some(changed) => {
            let named = tokens
                .iter()
                .any(|token| token.kind == Kind::Word && piece(text, token) == changed);
            if named {
                return None;
            }
        }
        None if takes_address(value) && !given.lookup && assign.is_none() => return None,
        None => {}
    }
    // A call that hands on the address itself could change the struct.
    let rules = Rules {
        pointers: pointers
            .iter()
            .map(String::as_str)
            .filter(|pointer| !hands_on(value, pointer))
            .collect(),
        assign,
        // A value with no call in it only reads.
        lookup: given.lookup || callees(value).is_empty(),
        pure,
        stops: callees(value)
            .into_iter()
            .all(|callee| callee.is_some_and(|name| free(name, pure) || stops_only(name))),
    };
    if !in_order(text, part, at, &rules) {
        return None;
    }
    let token = part[at];
    Some(format!(
        "{}{value}{}",
        &text[..token.start],
        &text[token.end..]
    ))
}

/// What a line may do around the call that goes into it.
struct Rules<'a> {
    /// The `self` of a method that changes its struct, which only that
    /// method changes while it runs.
    pointers: Vec<&'a str>,
    /// The `=` whose target holds the call.
    assign: Option<usize>,
    /// The call only reads, like the lookup of an element.
    lookup: bool,
    /// The C names of the pure functions of the program.
    pure: &'a HashSet<String>,
    /// The call only stops the program or computes, so it can run before
    /// or after another call of the line that only stops it.
    stops: bool,
}

/// A call of `name` changes nothing and cannot stop the program, so it can
/// run before or after any other call.
fn free(name: &str, pure: &HashSet<String>) -> bool {
    PURE.contains(&name) || pure.contains(name)
}

/// A call of `name` changes nothing and can only stop the program, like
/// the lookup of an element or a checked step of a whole number. The lookup
/// of an element of an array to write it may copy the array first, which
/// keeps every value, so no read sees it.
fn stops_only(name: &str) -> bool {
    const CLASSES: &[&str] = &[
        "int8", "int16", "int32", "int64", "uint8", "uint16", "uint32", "uint64", "int128",
        "uint128",
    ];
    const STEPS: &[&str] = &[
        "add",
        "sub",
        "mul",
        "div",
        "rem",
        "shl",
        "shr",
        "from_double",
        "from_int128",
        "from_uint128",
    ];
    matches!(
        name,
        "Array_index" | "Array_index_mut" | "Dictionary_index" | "Text_part_view"
    ) || name
        .split_once('_')
        .is_some_and(|(class, step)| CLASSES.contains(&class) && STEPS.contains(&step))
}

/// The function each call of the value calls, None for a call of a
/// function pointer.
fn callees(value: &str) -> Vec<Option<&str>> {
    let tokens = tokens(value);
    let mut found = Vec::new();
    let mut closed = None;
    let mut open: Vec<(usize, bool)> = Vec::new();
    for (index, token) in tokens.iter().enumerate() {
        match piece(value, token) {
            "(" => {
                let call = calls(value, &tokens, index, closed);
                if call {
                    let before = &tokens[index - 1];
                    found.push((before.kind == Kind::Word).then(|| piece(value, before)));
                }
                open.push((index, call));
            }
            ")" => {
                if let Some((start, call)) = open.pop() {
                    closed = Some((start, index, call));
                }
            }
            _ => {}
        }
    }
    found
}

/// The tokens of a line that run before the rest of it: the condition of
/// an `if`, else the whole line. None for a head that runs more than once.
fn first_part(text: &str, tokens: &[Token]) -> Option<Range<usize>> {
    match piece(text, tokens.first()?) {
        "if" => {
            let mut depth = 0_usize;
            for (index, token) in tokens.iter().enumerate().skip(1) {
                match piece(text, token) {
                    "(" => depth += 1,
                    ")" if depth == 1 => return Some(2..index),
                    ")" => depth = depth.checked_sub(1)?,
                    _ if depth == 0 => return None,
                    _ => {}
                }
            }
            None
        }
        "while" | "for" | "switch" | "else" | "do" | "case" | "default" | "goto" => None,
        _ => Some(0..tokens.len()),
    }
}

/// Whether a call at the token `at` runs in the same order as on the line
/// above: it is only read there, it always runs, and the only calls of the
/// part are the ones that take its value or are `PURE`. A read through an
/// address could run before the call, so it may stand only where `rules`
/// allow it or where it reads what the call gives.
fn in_order(text: &str, part: &[Token], at: usize, rules: &Rules) -> bool {
    let at_piece = |index: usize| piece(text, &part[index]);
    if at > 0 {
        let before = at_piece(at - 1);
        if before == "++" || before == "--" || (before == "&" && !value_before(text, part, at - 1))
        {
            return false;
        }
    }
    // The `=` of `{ .x = 1 }` gives a field of a new value its value.
    let initializer = |index: usize| {
        index >= 3
            && part[index - 1].kind == Kind::Word
            && at_piece(index - 2) == "."
            && matches!(at_piece(index - 3), "{" | ",")
    };
    let assigned = |index: usize| {
        rules.assign == Some(index)
            || (at_piece(index) == "=" && inside_group(text, part, at, index))
    };
    let writes = (at + 1..part.len())
        .any(|index| WRITES.contains(&at_piece(index)) && !initializer(index) && !assigned(index));
    let choices = part[..at]
        .iter()
        .any(|token| CHOICES.contains(&piece(text, token)));
    if writes || choices {
        return false;
    }
    let mut open: Vec<(usize, bool)> = Vec::new();
    let mut closed = None;
    for index in 0..part.len() {
        match at_piece(index) {
            "(" => open.push((index, calls(text, part, index, closed))),
            ")" => {
                let Some((start, call)) = open.pop() else {
                    return false;
                };
                let callee = start
                    .checked_sub(1)
                    .filter(|before| part[*before].kind == Kind::Word)
                    .map(at_piece);
                let free = callee.is_some_and(|name| free(name, rules.pure));
                let stops = rules.stops && callee.is_some_and(stops_only);
                if call && !(start < at && at < index) && !free && !stops {
                    return false;
                }
                closed = Some((start, index, call));
            }
            "->" | "[" | "*"
                if reads_through(text, part, index)
                    && !rules.lookup
                    && !allowed_read(text, part, at, index, rules) =>
            {
                return false;
            }
            _ => {}
        }
    }
    open.is_empty()
}

/// The token at `index` reads through an address: `->`, `[` or a `*` with
/// no value in front of it.
fn reads_through(text: &str, part: &[Token], index: usize) -> bool {
    match piece(text, &part[index]) {
        "->" | "[" => true,
        "*" => {
            !value_before(text, part, index)
                || (piece(text, &part[index - 1]) == ")"
                    && part[index - 1].end == part[index].start)
        }
        _ => false,
    }
}

/// A read through an address at `index` that cannot run before the call at
/// `at`: one through `self`, a place the line writes through a pointer of
/// a local, or one that reads what the call gives.
fn allowed_read(text: &str, part: &[Token], at: usize, index: usize, rules: &Rules) -> bool {
    let at_piece = |index: usize| piece(text, &part[index]);
    let word = |index: Option<usize>| {
        index
            .and_then(|index| part.get(index))
            .filter(|token| token.kind == Kind::Word)
            .map(|token| piece(text, token))
    };
    let pointer =
        |index: Option<usize>| word(index).is_some_and(|word| rules.pointers.contains(&word));
    // The place a line writes through a pointer of a local, like `*value`
    // or `self->at`, is no read. The call cannot move the pointer, it gets
    // no address of it.
    let target = (0..at).find(|index| at_piece(*index) == "=").unwrap_or(0);
    match at_piece(index) {
        // The table of a function value is a constant.
        "->" if index >= 2 && at_piece(index - 1) == "type" && at_piece(index - 2) == "." => true,
        "->" | "[" => {
            pointer(index.checked_sub(1))
                || (index < target && word(index.checked_sub(1)).is_some())
                || index == at + 1
                || (at_piece(index - 1) == ")"
                    && group_start(text, part, index - 1)
                        .is_some_and(|start| start < at && at < index))
        }
        "*" => {
            pointer(Some(index + 1))
                || (index < target && word(Some(index + 1)).is_some())
                || (index < target && operand_call(text, part, index + 1))
                || index + 1 == at
                || operand_holds(text, part, index + 1, at)
        }
        _ => false,
    }
}

/// The `(` that the `)` at `close` ends.
fn group_start(text: &str, part: &[Token], close: usize) -> Option<usize> {
    let mut depth = 0_usize;
    for index in (0..=close).rev() {
        match piece(text, &part[index]) {
            ")" => depth += 1,
            "(" => {
                depth -= 1;
                if depth == 0 {
                    return Some(index);
                }
            }
            _ => {}
        }
    }
    None
}

/// The `)` that ends the `(` at `open`.
fn group_end(text: &str, part: &[Token], open: usize) -> Option<usize> {
    let mut depth = 0_usize;
    for (index, token) in part.iter().enumerate().skip(open) {
        match piece(text, token) {
            "(" => depth += 1,
            ")" => {
                depth -= 1;
                if depth == 0 {
                    return Some(index);
                }
            }
            _ => {}
        }
    }
    None
}

/// The operand that starts at `first`, a cast in front of it included,
/// holds the token `at`: a group in `( )` or a call.
fn operand_holds(text: &str, part: &[Token], first: usize, at: usize) -> bool {
    let mut first = first;
    if part
        .get(first)
        .is_some_and(|token| piece(text, token) == "(")
        && let Some(end) = group_end(text, part, first)
    {
        if first < at && at < end {
            return true;
        }
        let cast = part[first + 1..end]
            .iter()
            .all(|token| token.kind == Kind::Word || piece(text, token) == "*");
        if !cast {
            return false;
        }
        first = end + 1;
    }
    let call = part
        .get(first)
        .is_some_and(|token| token.kind == Kind::Word)
        && part
            .get(first + 1)
            .is_some_and(|token| piece(text, token) == "(");
    call && group_end(text, part, first + 1).is_some_and(|end| first < at && at < end)
}

/// The operand that starts at `first` is a call, a cast in front of it
/// included, like the `(int64_t *)Array_index_mut(..)` of a place that a
/// line writes. The call rule judges the call itself.
fn operand_call(text: &str, part: &[Token], first: usize) -> bool {
    let mut first = first;
    if part
        .get(first)
        .is_some_and(|token| piece(text, token) == "(")
        && let Some(end) = group_end(text, part, first)
    {
        let cast = part[first + 1..end]
            .iter()
            .all(|token| token.kind == Kind::Word || piece(text, token) == "*");
        if !cast {
            return false;
        }
        first = end + 1;
    }
    part.get(first)
        .is_some_and(|token| token.kind == Kind::Word)
        && part
            .get(first + 1)
            .is_some_and(|token| piece(text, token) == "(")
}

/// The token `at` stands among the values of a call that ends before
/// `index`, like the index of an element that `=` at `index` writes.
fn inside_group(text: &str, part: &[Token], at: usize, index: usize) -> bool {
    (0..at).rev().any(|open| {
        piece(text, &part[open]) == "("
            && calls(text, part, open, None)
            && group_end(text, part, open).is_some_and(|end| at < end && end < index)
    })
}

/// The value is 1 call of a function, like `f(x, g(y))`.
pub(super) fn is_call(value: &str) -> bool {
    let tokens = tokens(value);
    if tokens.len() < 3 || piece(value, &tokens[1]) != "(" || !calls(value, &tokens, 1, None) {
        return false;
    }
    let mut depth = 0_usize;
    for (index, token) in tokens.iter().enumerate().skip(1) {
        match piece(value, token) {
            "(" => depth += 1,
            ")" => {
                depth -= 1;
                if depth == 0 {
                    return index + 1 == tokens.len();
                }
            }
            _ => {}
        }
    }
    false
}

/// The value reads through a pointer of a local, like `*at` or `(*at)`.
pub(super) fn is_deref(value: &str) -> bool {
    let inner = value
        .strip_prefix('(')
        .and_then(|value| value.strip_suffix(')'))
        .unwrap_or(value);
    inner.strip_prefix('*').is_some_and(|name| {
        !name.is_empty()
            && name
                .chars()
                .all(|letter| letter.is_ascii_alphanumeric() || letter == '_')
    })
}

/// The value is a cast of 1 group in `( )`, like `(uint32_t)(a == b)`,
/// which C reads as 1 value wherever it stands.
pub(super) fn is_cast(value: &str) -> bool {
    let tokens = tokens(value);
    let Some(close) = tokens.iter().position(|token| piece(value, token) == ")") else {
        return false;
    };
    let type_name = tokens[1..close]
        .iter()
        .all(|token| token.kind == Kind::Word || piece(value, token) == "*");
    if piece(value, &tokens[0]) != "(" || close < 2 || !type_name {
        return false;
    }
    if tokens.get(close + 1).map(|token| piece(value, token)) != Some("(") {
        return false;
    }
    let mut depth = 0_usize;
    for (index, token) in tokens.iter().enumerate().skip(close + 1) {
        match piece(value, token) {
            "(" => depth += 1,
            ")" => {
                depth -= 1;
                if depth == 0 {
                    return index + 1 == tokens.len();
                }
            }
            _ => {}
        }
    }
    false
}

/// The names whose address the value hands on, like the `v` of `&v`.
fn handed(value: &str) -> Vec<&str> {
    let tokens = tokens(value);
    (1..tokens.len())
        .filter(|index| {
            piece(value, &tokens[index - 1]) == "&" && tokens[*index].kind == Kind::Word
        })
        .map(|index| piece(value, &tokens[index]))
        .collect()
}

/// The call hands on the address `pointer` itself, not a read through it.
fn hands_on(value: &str, pointer: &str) -> bool {
    let tokens = tokens(value);
    (0..tokens.len()).any(|index| {
        let piece_at = |at: usize| tokens.get(at).map(|token| piece(value, token));
        tokens[index].kind == Kind::Word
            && piece(value, &tokens[index]) == pointer
            && piece_at(index + 1) != Some("->")
            && !(index > 0
                && piece_at(index - 1) == Some("*")
                && !value_before(value, &tokens, index - 1))
    })
}

/// The call hands on the address of a value, which can change it. The
/// address a function value gives the code it holds is the value itself,
/// which the code only reads, and a table of a list type is a constant.
fn takes_address(value: &str) -> bool {
    let tokens = tokens(value);
    (0..tokens.len()).any(|index| {
        let itself = index >= 4
            && ["->", "code", ")", "("]
                .iter()
                .zip(&tokens[index - 4..index])
                .all(|(word, token)| piece(value, token) == *word);
        let table = tokens
            .get(index + 1)
            .is_some_and(|next| piece(value, next).starts_with(TABLE));
        piece(value, &tokens[index]) == "&"
            && !value_before(value, &tokens, index)
            && !itself
            && !table
    })
}

pub(super) fn rename(nodes: &mut [Node], renamed: &HashMap<String, String>) {
    for node in nodes {
        match node {
            Node::Line { text, .. } => *text = renamed_text(text, renamed),
            Node::Nest { arms, .. } => {
                for (head, inner) in arms {
                    *head = renamed_text(head, renamed);
                    rename(inner, renamed);
                }
            }
        }
    }
}

/// The text with each local of `renamed` named anew. A word behind `.` or
/// `->` is a field, never a local.
fn renamed_text(text: &str, renamed: &HashMap<String, String>) -> String {
    let mut out = String::with_capacity(text.len());
    let mut last = 0;
    let tokens = tokens(text);
    for (index, token) in tokens.iter().enumerate() {
        let field = index > 0 && matches!(piece(text, &tokens[index - 1]), "." | "->");
        if token.kind != Kind::Word || field {
            continue;
        }
        if let Some(new) = renamed.get(piece(text, token)) {
            out.push_str(&text[last..token.start]);
            out.push_str(new);
            last = token.end;
        }
    }
    out.push_str(&text[last..]);
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    fn call(text: &str, value: &str, changes: Option<&str>) -> Option<String> {
        in_method(text, value, changes, &[])
    }

    fn in_method(
        text: &str,
        value: &str,
        changes: Option<&str>,
        pointers: &[&str],
    ) -> Option<String> {
        let given = Given {
            name: "given".to_string(),
            value: value.to_string(),
            changes: changes.map(str::to_string),
            base: GIVEN.to_string(),
            cast: None,
            lookup: false,
        };
        let pointers: Vec<String> = pointers.iter().map(|name| (*name).to_string()).collect();
        put_back(text, &given, &pointers, &HashSet::new())
    }

    fn back(text: &str) -> Option<String> {
        call(text, "f(x)", None)
    }

    #[test]
    fn a_call_goes_into_the_call_that_takes_it() {
        assert_eq!(
            back("show(1.0, given);").as_deref(),
            Some("show(1.0, f(x));")
        );
        assert_eq!(back("y = (a * given);").as_deref(), Some("y = (a * f(x));"));
        assert_eq!(back("return given;").as_deref(), Some("return f(x);"));
        assert_eq!(
            back("print(given ? \"a(b)\" : \"c\");").as_deref(),
            Some("print(f(x) ? \"a(b)\" : \"c\");")
        );
        assert_eq!(
            back("if (!given) break;").as_deref(),
            Some("if (!f(x)) break;")
        );
        assert_eq!(
            back("x = (int64_t)((uint64_t *)given);").as_deref(),
            Some("x = (int64_t)((uint64_t *)f(x));")
        );
        // A function value gives the code it holds its own address.
        assert_eq!(
            call("show(given);", "((code)f.type->code)(&f, x)", None).as_deref(),
            Some("show(((code)f.type->code)(&f, x));")
        );
    }

    #[test]
    fn a_call_stays_where_c_could_run_it_in_another_order() {
        // Another call, which C could run first.
        assert_eq!(back("show(g(), given);"), None);
        assert_eq!(back("show(given, g());"), None);
        // A read through an address, which the call could change.
        assert_eq!(back("show(list->size, given);"), None);
        assert_eq!(back("show(items[0], given);"), None);
        assert_eq!(back("show((*item), given);"), None);
        // A value that runs only sometimes.
        assert_eq!(back("show(a && given);"), None);
        assert_eq!(back("show(a ? given : 0);"), None);
        // A place, not a value.
        assert_eq!(back("given = 1;"), None);
        assert_eq!(back("ckd_add(&given, a, b);"), None);
        // A test that runs again and again.
        assert_eq!(back("while (given)"), None);
        // The rest of an `if` runs after its condition.
        assert_eq!(back("if (a) hilen_fail(given);"), None);
        assert_eq!(call("show(given);", "g(&a)", None), None);
        assert_eq!(
            call("Array v = given;", "Array_new(0, &table_F64_list)", None).as_deref(),
            Some("Array v = Array_new(0, &table_F64_list);")
        );
    }

    /// Only the method itself changes the struct behind its `self`, so a
    /// read through it is the read of a local. A call that gets the
    /// address itself could change it.
    #[test]
    fn a_read_through_self_is_a_read_of_a_local() {
        let self_ = &["self"];
        assert_eq!(
            in_method("self->at = given;", "int64_add(self->at, 1)", None, self_).as_deref(),
            Some("self->at = int64_add(self->at, 1);")
        );
        assert_eq!(
            in_method("holds = given < (*self).at;", "f(x)", None, self_).as_deref(),
            Some("holds = f(x) < (*self).at;")
        );
        assert_eq!(
            in_method("x = given + self->y;", "f(self)", None, self_),
            None
        );
        assert_eq!(
            in_method("x = given + other->y;", "f(x)", None, self_),
            None
        );
    }

    /// The address of an element goes into the line that reads the element,
    /// cast to the type of the element.
    #[test]
    fn an_element_is_read_where_it_is_found() {
        let given = Given {
            name: "at".to_string(),
            value: "Array_index(&v, i, &table_F64_list)".to_string(),
            changes: None,
            base: "at".to_string(),
            cast: Some("double *".to_string()),
            lookup: true,
        };
        assert_eq!(
            put_back("double item = *at;", &given, &[], &HashSet::new()).as_deref(),
            Some("double item = *(double *)Array_index(&v, i, &table_F64_list);")
        );
        assert_eq!(
            put_back("(*at) = 1.0;", &given, &[], &HashSet::new()).as_deref(),
            Some("(*(double *)Array_index(&v, i, &table_F64_list)) = 1.0;")
        );
        let found = Given {
            value: "Array_index_mut(&v, i, &table_F64_list)".to_string(),
            lookup: false,
            ..given
        };
        assert_eq!(
            put_back("(*at) = v.count;", &found, &[], &HashSet::new()),
            None
        );
    }

    /// A read through the address a call gives runs after the call, so the
    /// call that gives its index or the lookup itself go into the line.
    #[test]
    fn a_read_of_what_the_call_gives_runs_after_it() {
        assert_eq!(
            back("int64_t item = *(int64_t *)Array_index(&places, given, &table_I64_list);")
                .as_deref(),
            Some("int64_t item = *(int64_t *)Array_index(&places, f(x), &table_I64_list);")
        );
        assert_eq!(
            back("(*(int64_t *)Array_index_mut(&count, given, &table_I64_list)) = r;").as_deref(),
            Some("(*(int64_t *)Array_index_mut(&count, f(x), &table_I64_list)) = r;")
        );
        assert_eq!(back("x = *(int64_t *)g(y) + given;"), None);
        let lookup = Given {
            name: "at".to_string(),
            value: "Array_index(&self->bodies, j, &table_Body_list)".to_string(),
            changes: None,
            base: "at".to_string(),
            cast: Some("Body *".to_string()),
            lookup: true,
        };
        assert_eq!(
            put_back(
                "double dx = other->x - at->x;",
                &lookup,
                &[],
                &HashSet::new()
            )
            .as_deref(),
            Some(
                "double dx = other->x - ((Body *)Array_index(&self->bodies, j, &table_Body_list))->x;"
            )
        );
    }

    #[test]
    fn an_element_read_and_a_function_value_go_into_the_line() {
        assert!(is_deref("*at") && is_deref("(*at)") && !is_deref("*a.b"));
        let item = Given {
            name: "item".to_string(),
            value: "*at".to_string(),
            changes: None,
            base: "item".to_string(),
            cast: None,
            lookup: false,
        };
        assert_eq!(
            put_back("x = item.y;", &item, &[], &HashSet::new()).as_deref(),
            Some("x = (*at).y;")
        );
        assert_eq!(
            back("return ((closure_fn_F64_to_F64)f.type->code)(&f, given);").as_deref(),
            Some("return ((closure_fn_F64_to_F64)f.type->code)(&f, f(x));")
        );
    }

    /// Calls that can only stop the program run in either order, and so do
    /// reads. A call of a Hilen function keeps its order.
    #[test]
    fn calls_that_only_stop_run_in_either_order() {
        assert_eq!(
            call(
                "(*(int64_t *)Array_index_mut(&count, r, &table_I64_list)) = given;",
                "int64_sub(n, 1)",
                None
            )
            .as_deref(),
            Some("(*(int64_t *)Array_index_mut(&count, r, &table_I64_list)) = int64_sub(n, 1);")
        );
        assert_eq!(
            call(
                "x = given * (*(double *)Array_index(&v, i, &table_F64_list));",
                "*at",
                None
            )
            .as_deref(),
            Some("x = (*at) * (*(double *)Array_index(&v, i, &table_F64_list));")
        );
        assert_eq!(
            call("x = given + int64_add(a, 1);", "hilen_fn_f(a)", None),
            None
        );
    }

    #[test]
    fn a_cast_of_a_group_is_1_value() {
        assert!(is_cast("(uint32_t)((*(Node *)a->value).left == nullptr)"));
        assert!(!is_cast("(uint32_t)(a) + b"));
        assert!(!is_cast("(a + b)"));
        assert!(!is_cast("f(x)"));
    }

    /// A place written through a pointer of a local is no read.
    #[test]
    fn a_place_written_through_a_pointer_is_no_read() {
        assert_eq!(back("*value = given;").as_deref(), Some("*value = f(x);"));
        assert_eq!(
            back("item->at = given;").as_deref(),
            Some("item->at = f(x);")
        );
        assert_eq!(back("x = given + *value;"), None);
    }

    /// The `=` of a field of a new struct value is no write.
    #[test]
    fn a_field_of_a_new_value_is_no_write() {
        assert_eq!(
            back("return (Time){ .stamp = given, .zone = self.zone };").as_deref(),
            Some("return (Time){ .stamp = f(x), .zone = self.zone };")
        );
        assert_eq!(back("given; p.x = 1;"), None);
    }

    /// A function of the C library that only computes a number can run
    /// before or after the call.
    #[test]
    fn a_pure_call_keeps_no_call_apart() {
        assert_eq!(
            back("double d = given + sqrt(8.0);").as_deref(),
            Some("double d = f(x) + sqrt(8.0);")
        );
        assert_eq!(back("double d = given + g(8.0);"), None);
    }

    /// A method that changes its struct gets its address. Its call goes
    /// into a line that does not name the struct, and stays in front of
    /// one that reads it.
    #[test]
    fn a_changing_call_goes_where_its_struct_is_not_read() {
        let grow = "Point_grow(&p, 1.0)";
        assert_eq!(
            call("double k = given;", grow, Some("p")).as_deref(),
            Some("double k = Point_grow(&p, 1.0);")
        );
        assert_eq!(call("double k = given + p.x;", grow, Some("p")), None);
        assert_eq!(
            call(
                "double k = given + self->x;",
                "Point_grow(self, 1.0)",
                Some("self")
            ),
            None
        );
    }

    #[test]
    fn a_word_is_a_whole_word() {
        assert_eq!(back("show(given_2);"), None);
        assert_eq!(back("show(\"given\");"), None);
    }
}

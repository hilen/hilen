//! A C local that only holds what a call gives goes back into the line
//! that reads it, when that is the next line and the only one. The call
//! then runs inside that line, so the line must compute nothing that C
//! could run in another order than the call: no other call beside the ones
//! that take its value, no read through an address, and nothing that
//! decides whether the call runs.

use std::{collections::HashMap, ops::Range};

use super::{
    emit::{Given, Node},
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

/// Puts each call a local of `Frame::given` holds into the line that reads
/// the local, where it can. The locals that stay are named again in order.
pub(super) fn fold(nodes: &mut Vec<Node>, names: &mut Names) {
    let mut all = Vec::new();
    givens(nodes, &mut all);
    if all.is_empty() {
        return;
    }
    let mut counts: HashMap<String, usize> = all.iter().map(|name| (name.clone(), 0)).collect();
    count(nodes, &mut counts);
    fold_block(nodes, &counts);
    let mut kept = Vec::new();
    givens(nodes, &mut kept);
    for name in &all {
        names.give_up(name);
    }
    let renamed: HashMap<String, String> = kept
        .into_iter()
        .filter_map(|old| {
            let new = names.local(GIVEN);
            (new != old).then_some((old, new))
        })
        .collect();
    if !renamed.is_empty() {
        rename(nodes, &renamed);
    }
}

fn givens(nodes: &[Node], out: &mut Vec<String>) {
    for node in nodes {
        match node {
            Node::Line {
                given: Some(given), ..
            } => out.push(given.name.clone()),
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

fn fold_block(nodes: &mut Vec<Node>, counts: &HashMap<String, usize>) {
    for node in nodes.iter_mut() {
        if let Node::Nest { arms, .. } = node {
            for (_, inner) in arms {
                fold_block(inner, counts);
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
            } => fold_into(text, next, &given, mark),
            Node::Nest {
                arms, mark: next, ..
            } => arms
                .first_mut()
                .is_some_and(|(head, _)| fold_into(head, next, &given, mark)),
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
) -> bool {
    if mark.is_some() && next.is_some() && mark != *next {
        return false;
    }
    let Some(folded) = put_back(text, &given.name, &given.value) else {
        return false;
    };
    *text = folded;
    if next.is_none() {
        *next = mark;
    }
    true
}

/// The text with the call `value` in the place of the local `name`, or
/// None when the call cannot run there in the same order.
fn put_back(text: &str, name: &str, value: &str) -> Option<String> {
    if takes_address(value) {
        return None;
    }
    let tokens = tokens(text);
    let part = &tokens[first_part(text, &tokens)?];
    let at = part
        .iter()
        .position(|token| token.kind == Kind::Word && piece(text, token) == name)?;
    if !in_order(text, part, at) {
        return None;
    }
    let token = part[at];
    Some(format!(
        "{}{value}{}",
        &text[..token.start],
        &text[token.end..]
    ))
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
/// part are the ones that take its value.
fn in_order(text: &str, part: &[Token], at: usize) -> bool {
    let at_piece = |index: usize| piece(text, &part[index]);
    if at > 0 {
        let before = at_piece(at - 1);
        if before == "++" || before == "--" || (before == "&" && !value_before(text, part, at - 1))
        {
            return false;
        }
    }
    if part[at + 1..]
        .iter()
        .any(|token| WRITES.contains(&piece(text, token)))
        || part[..at]
            .iter()
            .any(|token| CHOICES.contains(&piece(text, token)))
    {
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
                if call && !(start < at && at < index) {
                    return false;
                }
                closed = Some((start, index, call));
            }
            "->" | "[" => return false,
            "*" if !value_before(text, part, index)
                || (at_piece(index - 1) == ")" && part[index - 1].end == part[index].start) =>
            {
                return false;
            }
            _ => {}
        }
    }
    open.is_empty()
}

/// The call hands on the address of a value, which can change it. The
/// address a function value gives the code it holds is the value itself,
/// which the code only reads.
fn takes_address(value: &str) -> bool {
    let tokens = tokens(value);
    (0..tokens.len()).any(|index| {
        let itself = index >= 4
            && ["->", "code", ")", "("]
                .iter()
                .zip(&tokens[index - 4..index])
                .all(|(word, token)| piece(value, token) == *word);
        piece(value, &tokens[index]) == "&" && !value_before(value, &tokens, index) && !itself
    })
}

fn rename(nodes: &mut [Node], renamed: &HashMap<String, String>) {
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

fn renamed_text(text: &str, renamed: &HashMap<String, String>) -> String {
    let mut out = String::with_capacity(text.len());
    let mut last = 0;
    for token in tokens(text) {
        if token.kind != Kind::Word {
            continue;
        }
        if let Some(new) = renamed.get(piece(text, &token)) {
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

    fn back(text: &str) -> Option<String> {
        put_back(text, "given", "f(x)")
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
            put_back("show(given);", "given", "((code)f.type->code)(&f, x)").as_deref(),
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
        assert_eq!(back("if (a) math_fail(given);"), None);
        assert_eq!(put_back("show(given);", "given", "g(&a)"), None);
    }

    #[test]
    fn a_word_is_a_whole_word() {
        assert_eq!(back("show(given_2);"), None);
        assert_eq!(back("show(\"given\");"), None);
    }
}

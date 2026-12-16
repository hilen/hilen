//! A move, `T moved = x; x = (T){};`, copies the value and leaves zeros in
//! `x`, so the drops of `x` behind it free nothing. When the rest of the
//! block only drops a whole local `x` and then leaves the function, the
//! copy, the zeros and those drops go, and the code reads `x` itself. A copy
//! read once, right after the zeros, is read from `x` before the zeros.

use std::collections::HashMap;

use super::{declared::names, emit::Node, once::rename};

/// Undoes each move of a whole local whose local only waits for its drops
/// behind it. `nodes` are the lines of a whole function.
pub(super) fn forward_moves(nodes: &mut Vec<Node>) {
    block(nodes, true);
}

fn block(nodes: &mut Vec<Node>, top: bool) {
    for node in nodes.iter_mut() {
        if let Node::Nest { arms, .. } = node {
            for (_, inner) in arms {
                block(inner, false);
            }
        }
    }
    let mut at = 0;
    while at + 1 < nodes.len() {
        let Some((copy, from)) = moved(&nodes[at], &nodes[at + 1]) else {
            at += 1;
            continue;
        };
        let rest = &nodes[at + 2..];
        if !is_name(&from) || !leaves(rest, top) || !only_dropped(rest, &from) {
            if let Some(last) = read_next(nodes, at, &copy, &from) {
                let decl = nodes.remove(at);
                let zero = nodes.remove(at);
                nodes.insert(last - 1, zero);
                rename(&mut nodes[at..last - 1], &HashMap::from([(copy, from)]));
                if let (Node::Line { mark: next, .. }, Some(mark)) = (&mut nodes[at], mark(&decl))
                    && next.is_none()
                {
                    *next = Some(mark);
                }
            }
            at += 1;
            continue;
        }
        let marks: Vec<Option<usize>> = nodes.drain(at..at + 2).map(|node| mark(&node)).collect();
        let mut tail = nodes.split_off(at);
        tail.retain(|node| match node {
            Node::Line { text, .. } => !(drops(text, &from) || zeroes(text, &from)),
            Node::Nest { .. } => true,
        });
        nodes.append(&mut tail);
        if let Some(Node::Line { mark: next, .. }) = nodes.get_mut(at)
            && next.is_none()
        {
            *next = marks.into_iter().flatten().next();
        }
        rename(&mut nodes[at..], &HashMap::from([(copy, from)]));
    }
}

fn mark(node: &Node) -> Option<usize> {
    match node {
        Node::Line { mark, .. } | Node::Nest { mark, .. } => *mark,
    }
}

/// The copy and the place of `T copy = from;` followed by `from = (T){};`
/// or `from = nullptr;`.
fn moved(line: &Node, next: &Node) -> Option<(String, String)> {
    let (Node::Line { text, .. }, Node::Line { text: zero, .. }) = (line, next) else {
        return None;
    };
    let (declared, from) = text.strip_suffix(';')?.split_once(" = ")?;
    let copy = declared.rsplit([' ', '*']).next()?;
    if !is_name(copy) || copy == declared || !zeroes(zero, from) {
        return None;
    }
    Some((copy.to_string(), from.to_string()))
}

/// The lines behind the zeros of the move at `at` that read the copy, up
/// to the last one that does. They name no local of the place and no line
/// behind them reads the copy, so they can read the place before the zeros.
/// The place of that last line, None when no such run of lines is there.
fn read_next(nodes: &[Node], at: usize, copy: &str, from: &str) -> Option<usize> {
    let root: String = from
        .chars()
        .take_while(|letter| letter.is_ascii_alphanumeric() || *letter == '_')
        .collect();
    if root.is_empty() {
        return None;
    }
    let mut last = None;
    for (index, node) in nodes.iter().enumerate().skip(at + 2) {
        let Node::Line { text, .. } = node else {
            break;
        };
        if names(text, &root) {
            break;
        }
        if names(text, copy) {
            last = Some(index);
        }
    }
    last.filter(|last| !named(&nodes[last + 1..], copy))
}

/// The line gives `local` its zero again.
fn zeroes(text: &str, local: &str) -> bool {
    text.strip_prefix(local)
        .and_then(|rest| rest.strip_prefix(" = "))
        .is_some_and(|zero| zero == "nullptr;" || (zero.starts_with('(') && zero.ends_with("){};")))
}

/// The line drops `local`, like `Text_drop(x);` or `Array_drop(x, &table);`.
fn drops(text: &str, local: &str) -> bool {
    let Some((function, args)) = text
        .strip_suffix(");")
        .and_then(|call| call.split_once('('))
    else {
        return false;
    };
    is_name(function) && function.contains("drop") && args.split(", ").next() == Some(local)
}

/// The lines behind the move name `local` only to drop it or zero it, and
/// never in a nested block.
fn only_dropped(rest: &[Node], local: &str) -> bool {
    rest.iter().all(|node| match node {
        Node::Line { text, .. } => !names(text, local) || drops(text, local) || zeroes(text, local),
        Node::Nest { .. } => !named(std::slice::from_ref(node), local),
    })
}

fn named(nodes: &[Node], local: &str) -> bool {
    nodes.iter().any(|node| match node {
        Node::Line { text, .. } => names(text, local),
        Node::Nest { arms, .. } => arms
            .iter()
            .any(|(head, inner)| names(head, local) || named(inner, local)),
    })
}

/// The lines behind the move run to the end of the function: the block is
/// the function itself, or it ends with a `return`. No line jumps away to
/// code that could still drop the local.
fn leaves(rest: &[Node], top: bool) -> bool {
    let ends =
        top || matches!(rest.last(), Some(Node::Line { text, .. }) if text.starts_with("return"));
    ends && !jumps(rest)
}

fn jumps(nodes: &[Node]) -> bool {
    nodes.iter().any(|node| match node {
        Node::Line { text, .. } => {
            text == "break;" || text == "continue;" || text.starts_with("goto ")
        }
        Node::Nest { arms, .. } => arms.iter().any(|(_, inner)| jumps(inner)),
    })
}

fn is_name(text: &str) -> bool {
    !text.is_empty()
        && !text.starts_with(|first: char| first.is_ascii_digit())
        && text
            .chars()
            .all(|letter| letter.is_ascii_alphanumeric() || letter == '_')
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::c_mode::emit::Effect;

    fn line(text: &str) -> Node {
        Node::Line {
            text: text.to_string(),
            effect: Effect::default(),
            mark: None,
            given: None,
        }
    }

    fn texts(nodes: &[Node]) -> Vec<String> {
        nodes
            .iter()
            .map(|node| match node {
                Node::Line { text, .. } => text.clone(),
                Node::Nest { arms, .. } => format!("{} {{..}}", arms[0].0),
            })
            .collect()
    }

    fn forwarded(lines: &[&str]) -> Vec<String> {
        let mut nodes: Vec<Node> = lines.iter().map(|text| line(text)).collect();
        forward_moves(&mut nodes);
        texts(&nodes)
    }

    #[test]
    fn a_local_that_moves_at_its_end_is_read_where_it_is() {
        assert_eq!(
            forwarded(&[
                "Array moved = out;",
                "out = (Array){};",
                "Array_drop(out, &table_F64_list);",
                "return moved;",
            ]),
            ["return out;"]
        );
        assert_eq!(
            forwarded(&[
                "Text moved = a;",
                "a = (Text){};",
                "Text_drop(a);",
                "return (File){ .name = moved, .alive = true };",
            ]),
            ["return (File){ .name = a, .alive = true };"]
        );
    }

    /// A field with the name of the copy is no read of it.
    #[test]
    fn a_field_with_the_name_of_the_copy_stays() {
        assert_eq!(
            forwarded(&[
                "Heap *moved = h;",
                "h = nullptr;",
                "other->moved = 1;",
                "return moved;",
            ]),
            ["other->moved = 1;", "return h;"]
        );
    }

    /// A copy read once right behind the zeros reads the place itself.
    #[test]
    fn a_copy_read_once_reads_the_place() {
        let mut nodes = vec![Node::Nest {
            arms: vec![(
                "if (a) {".to_string(),
                vec![
                    line("File moved = f;"),
                    line("f = (File){};"),
                    line("File taken = moved;"),
                    line("drop_File(taken);"),
                ],
            )],
            effect: Effect::default(),
            mark: None,
            end: None,
        }];
        forward_moves(&mut nodes);
        let Node::Nest { arms, .. } = &nodes[0] else {
            panic!("the nest is gone");
        };
        assert_eq!(
            texts(&arms[0].1),
            ["File taken = f;", "f = (File){};", "drop_File(taken);"]
        );
        assert_eq!(
            forwarded(&[
                "Text moved = value.as.Ok.value_0;",
                "value.as.Ok.value_0 = (Text){};",
                "Text_drop(moved);",
                "drop_Result_Text(value);",
            ]),
            [
                "Text_drop(value.as.Ok.value_0);",
                "value.as.Ok.value_0 = (Text){};",
                "drop_Result_Text(value);",
            ]
        );
    }

    /// A copy read on 2 lines reads the place on both, and the zeros come
    /// behind them.
    #[test]
    fn a_copy_read_on_2_lines_reads_the_place() {
        assert_eq!(
            forwarded(&[
                "Text moved = value.as.Ok.value_0;",
                "value.as.Ok.value_0 = (Text){};",
                "Text_add_assign(&made, moved.view);",
                "Text_drop(moved);",
                "drop_Result_Text(value);",
            ]),
            [
                "Text_add_assign(&made, value.as.Ok.value_0.view);",
                "Text_drop(value.as.Ok.value_0);",
                "value.as.Ok.value_0 = (Text){};",
                "drop_Result_Text(value);",
            ]
        );
    }

    /// A local that is read again, or given a new value, keeps its move.
    #[test]
    fn a_local_read_after_its_move_keeps_it() {
        let read = [
            "Text moved = a;",
            "a = (Text){};",
            "a = make();",
            "return moved;",
        ];
        assert_eq!(forwarded(&read), read);
    }

    /// In a block that does not leave the function, a later drop of the
    /// local could free the value that moved, so its zeros stay.
    #[test]
    fn a_move_in_a_block_that_goes_on_stays() {
        let mut nodes = vec![Node::Nest {
            arms: vec![(
                "if (a) {".to_string(),
                vec![
                    line("File moved = f;"),
                    line("f = (File){};"),
                    line("keep(moved);"),
                ],
            )],
            effect: Effect::default(),
            mark: None,
            end: None,
        }];
        forward_moves(&mut nodes);
        let Node::Nest { arms, .. } = &nodes[0] else {
            panic!("the nest is gone");
        };
        assert_eq!(texts(&arms[0].1), ["keep(f);", "f = (File){};"]);
    }
}

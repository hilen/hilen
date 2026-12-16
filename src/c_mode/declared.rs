//! A local of Hilen is declared at the top of its function, with a zero.
//! When the first line that names it gives it its value, and every later
//! line that names it stands in the same block of C or deeper in it, the
//! declaration moves to that line: `double r = value.as.Circle.value_0;`. A
//! local that gets its first value in a branch and is read behind it keeps
//! its declaration at the top.

use super::{
    emit::{Node, declare},
    texts::VIEW,
    tokens::{Kind, piece, tokens},
};

/// A place in the tree of lines: the block, as the node and the arm of
/// each `Nest` on the way, and the node in it.
#[derive(Clone, PartialEq, Eq)]
struct At {
    block: Vec<(usize, usize)>,
    node: usize,
}

/// Moves the declaration of each local of `declared`, its C name and its
/// C type, to the line that gives it its first value, where it can.
pub(super) fn declare_late(nodes: &mut Vec<Node>, declared: &[(String, String)]) {
    for (name, c_type) in declared {
        let zero = format!("{} = ", declare(c_type, name));
        let Some(top) = nodes.iter().position(
            |node| matches!(node, Node::Line { text, mark: None, .. } if text.starts_with(&zero)),
        ) else {
            continue;
        };
        let mut found = Vec::new();
        names_in(nodes, &mut Vec::new(), name, top, &mut found);
        let Some((first, rest)) = found.split_first() else {
            continue;
        };
        if !gives_first(nodes, first, name) || !inside(first, rest) || !no_label(nodes, first, rest)
        {
            continue;
        }
        if let Some(Node::Line { text, .. }) = line_at_mut(nodes, first) {
            let given = &text[name.len()..];
            // The type of a view in quotes is the one the declaration names.
            let cast = format!(" = ({VIEW}){{");
            let given = match given.strip_prefix(&cast) {
                Some(rest) if c_type == VIEW => format!(" = {{{rest}"),
                _ => given.to_string(),
            };
            *text = format!("{}{given}", declare(c_type, name));
        }
        nodes.remove(top);
    }
}

/// Each place where a line or a head names `name`, in the order of the C,
/// but for the declaration at `top`.
fn names_in(
    nodes: &[Node],
    block: &mut Vec<(usize, usize)>,
    name: &str,
    top: usize,
    found: &mut Vec<At>,
) {
    for (at, node) in nodes.iter().enumerate() {
        if block.is_empty() && at == top {
            continue;
        }
        let here = At {
            block: block.clone(),
            node: at,
        };
        match node {
            Node::Line { text, .. } => {
                if names(text, name) {
                    found.push(here);
                }
            }
            Node::Nest { arms, .. } => {
                for (arm, (head, inner)) in arms.iter().enumerate() {
                    if names(head, name) {
                        found.push(here.clone());
                    }
                    block.push((at, arm));
                    names_in(inner, block, name, top, found);
                    block.pop();
                }
            }
        }
    }
}

/// The text names the local `name`. A word behind `.` or `->` is a field.
pub(super) fn names(text: &str, name: &str) -> bool {
    times(text, name) > 0
}

/// How often the text names the local `name`.
pub(super) fn times(text: &str, name: &str) -> usize {
    let words = tokens(text);
    (0..words.len())
        .filter(|index| {
            let field = *index > 0 && matches!(piece(text, &words[index - 1]), "." | "->");
            words[*index].kind == Kind::Word && !field && piece(text, &words[*index]) == name
        })
        .count()
}

/// The line at `first` is `name = value;`, whose value does not read
/// `name`.
fn gives_first(nodes: &[Node], first: &At, name: &str) -> bool {
    let Some(Node::Line { text, .. }) = line_at(nodes, first) else {
        return false;
    };
    let words = tokens(text);
    let [start, equals, value @ .., end] = words.as_slice() else {
        return false;
    };
    piece(text, start) == name
        && start.start == 0
        && piece(text, equals) == "="
        && piece(text, end) == ";"
        && !value
            .iter()
            .any(|token| token.kind == Kind::Word && piece(text, token) == name)
}

/// Each place of `rest` stands in the block of `first` behind it, or in a
/// block inside a node behind it.
fn inside(first: &At, rest: &[At]) -> bool {
    let depth = first.block.len();
    rest.iter().all(|at| {
        if at.block.len() < depth || at.block[..depth] != first.block[..] {
            return false;
        }
        let node = at.block.get(depth).map_or(at.node, |&(node, _)| node);
        node > first.node
    })
}

/// No label stands in the block of `first` between it and the last place
/// of `rest`: a jump to it could pass the declaration.
fn no_label(nodes: &[Node], first: &At, rest: &[At]) -> bool {
    let depth = first.block.len();
    let last = rest
        .iter()
        .map(|at| at.block.get(depth).map_or(at.node, |&(node, _)| node))
        .max()
        .unwrap_or(first.node);
    let Some(block) = block_at(nodes, &first.block) else {
        return false;
    };
    block[first.node..=last.min(block.len() - 1)].iter().all(|node| {
        !matches!(node, Node::Line { text, .. } if text.ends_with(':') || text.ends_with(": ;"))
    })
}

fn block_at<'n>(nodes: &'n [Node], path: &[(usize, usize)]) -> Option<&'n [Node]> {
    let Some(((node, arm), rest)) = path.split_first() else {
        return Some(nodes);
    };
    let Node::Nest { arms, .. } = nodes.get(*node)? else {
        return None;
    };
    block_at(&arms.get(*arm)?.1, rest)
}

fn line_at<'n>(nodes: &'n [Node], at: &At) -> Option<&'n Node> {
    block_at(nodes, &at.block)?.get(at.node)
}

fn line_at_mut<'n>(nodes: &'n mut [Node], at: &At) -> Option<&'n mut Node> {
    let mut block = nodes;
    for (node, arm) in &at.block {
        let Node::Nest { arms, .. } = block.get_mut(*node)? else {
            return None;
        };
        block = &mut arms.get_mut(*arm)?.1;
    }
    block.get_mut(at.node)
}

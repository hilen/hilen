//! A dropped local gets its zero again, so a later drop of it frees
//! nothing. At the top level of a function no line jumps back, so a zero
//! that no later line reads is never read at all.

use super::{declared::names, emit::Node};

/// Removes each line of `zeros` at the top level of `nodes` whose local no
/// later line names.
pub(super) fn drop_unread_zeros(nodes: &mut Vec<Node>, zeros: &[String]) {
    let mut at = 0;
    while at < nodes.len() {
        let unread = match &nodes[at] {
            Node::Line { text, .. } if zeros.contains(text) => text
                .split_once(" = ")
                .is_some_and(|(name, _)| !named_in(&nodes[at + 1..], name)),
            _ => false,
        };
        if unread {
            nodes.remove(at);
        } else {
            at += 1;
        }
    }
}

fn named_in(nodes: &[Node], name: &str) -> bool {
    nodes.iter().any(|node| match node {
        Node::Line { text, .. } => names(text, name),
        Node::Nest { arms, .. } => arms
            .iter()
            .any(|(head, inner)| names(head, name) || named_in(inner, name)),
    })
}

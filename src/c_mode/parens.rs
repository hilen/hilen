//! A value that stands alone in a line of C loses the `( )` around it: an
//! argument of a call, the value of `return` and the right side of `=`.
//! Inside other code the `( )` of a value keep the order of its operators.

use super::{
    emit::Node,
    tokens::{Token, calls, piece, tokens},
};

pub(super) fn trim(nodes: &mut [Node]) {
    for node in nodes {
        match node {
            Node::Line { text, .. } => {
                if let Some(bare) = bare(text) {
                    *text = bare;
                }
            }
            Node::Nest { arms, .. } => {
                for (_, inner) in arms {
                    trim(inner);
                }
            }
        }
    }
}

/// The line with no `( )` around a value that stands alone, or None when
/// it has none.
pub(super) fn bare(text: &str) -> Option<String> {
    let tokens = tokens(text);
    let mut open: Vec<(usize, bool)> = Vec::new();
    let mut closed = None;
    let mut gone = Vec::new();
    for index in 0..tokens.len() {
        match piece(text, &tokens[index]) {
            "(" => open.push((index, calls(text, &tokens, index, closed))),
            ")" => {
                let (start, call) = open.pop()?;
                closed = Some((start, index, call));
                if !call && alone(text, &tokens, (start, index), open.last()) {
                    gone.extend([tokens[start].start, tokens[index].start]);
                }
            }
            _ => {}
        }
    }
    if gone.is_empty() {
        return None;
    }
    Some(
        text.char_indices()
            .filter(|(at, _)| !gone.contains(at))
            .map(|(_, letter)| letter)
            .collect(),
    )
}

/// Whether the group from the token `start` to the token `end` is a value
/// that stands alone, with no `,` of its own. `outer` is the group around
/// it and whether that one is a call.
fn alone(
    text: &str,
    tokens: &[Token],
    (start, end): (usize, usize),
    outer: Option<&(usize, bool)>,
) -> bool {
    let before = start.checked_sub(1).map(|at| piece(text, &tokens[at]));
    let after = tokens.get(end + 1).map(|token| piece(text, token));
    let whole = match outer {
        Some((_, true)) => matches!(before, Some("(" | ",")) && matches!(after, Some(")" | ",")),
        Some((_, false)) => false,
        None => {
            matches!(before, Some("return" | "=")) && after == Some(";") && end + 2 == tokens.len()
        }
    };
    let mut depth = 0_usize;
    whole
        && tokens[start + 1..end]
            .iter()
            .all(|token| match piece(text, token) {
                "(" | "{" | "[" => {
                    depth += 1;
                    true
                }
                ")" | "}" | "]" => {
                    depth = depth.saturating_sub(1);
                    true
                }
                "," => depth > 0,
                _ => true,
            })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_value_that_stands_alone_has_no_parens() {
        assert_eq!(
            bare("show(1.0, factorial((a - 1.0)));").as_deref(),
            Some("show(1.0, factorial(a - 1.0));")
        );
        assert_eq!(
            bare("return (2.0 * a);").as_deref(),
            Some("return 2.0 * a;")
        );
        assert_eq!(
            bare("chosen = (a * f((b + 1.0), c));").as_deref(),
            Some("chosen = a * f(b + 1.0, c);")
        );
        assert_eq!(
            bare("if (x) y = ((code)f->type->code)(f, (a + b));").as_deref(),
            Some("if (x) y = ((code)f->type->code)(f, a + b);")
        );
    }

    #[test]
    fn parens_that_order_operators_stay() {
        assert_eq!(bare("x = (a + b) * c;"), None);
        assert_eq!(bare("f((double)a, (int64_t)(a % b));"), None);
        assert_eq!(bare("f((Point){ .x = 1, .y = 2 });"), None);
        assert_eq!(bare("f((uint64_t *)&x);"), None);
        assert_eq!(bare("if ((a + b) > c) math_fail(\"(x)\");"), None);
        assert_eq!(bare("x = (a ? b : c) + 1;"), None);
    }
}

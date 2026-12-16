//! A value that stands alone in a line of C loses the `( )` around it: an
//! argument of a call, the value of `return` and the right side of `=`.
//! Inside other code the `( )` of a value keep the order of its operators.

use super::{
    emit::Node,
    tokens::{Kind, Token, calls, piece, tokens},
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
                for (head, inner) in arms {
                    if head.contains("(*")
                        && let Some(short) = bare(head)
                    {
                        *head = short;
                    }
                    trim(inner);
                }
            }
        }
    }
}

fn pointer_field(text: &str, tokens: &[Token], start: usize, end: usize) -> bool {
    if end < start + 3
        || piece(text, &tokens[start + 1]) != "*"
        || tokens
            .get(end + 1)
            .is_none_or(|next| piece(text, next) != ".")
    {
        return false;
    }
    // In (*a + b).x the dot belongs to the sum.
    let mut depth = 0;
    for token in &tokens[start + 2..end] {
        match piece(text, token) {
            "(" | "[" => depth += 1,
            ")" | "]" => depth -= 1,
            "." | "->" => {}
            _ if depth == 0 && token.kind != Kind::Word => return false,
            _ => {}
        }
    }
    true
}

pub(super) fn bare(text: &str) -> Option<String> {
    let tokens = tokens(text);
    let mut open: Vec<(usize, bool)> = Vec::new();
    let mut closed = None;
    let mut edits = Vec::new();
    for index in 0..tokens.len() {
        match piece(text, &tokens[index]) {
            "(" => open.push((index, calls(text, &tokens, index, closed))),
            ")" => {
                let (start, call) = open.pop()?;
                closed = Some((start, index, call));
                if call {
                    continue;
                }
                if pointer_field(text, &tokens, start, index) {
                    let pointer = &text[tokens[start + 2].start..tokens[index].start];
                    if pointer.starts_with('(') && !pointer.starts_with("(*") {
                        edits.push((start + 1, ""));
                    } else {
                        edits.extend([(start, ""), (start + 1, ""), (index, "")]);
                    }
                    edits.push((index + 1, "->"));
                } else if alone(text, &tokens, (start, index), open.last()) {
                    edits.extend([(start, ""), (index, "")]);
                }
            }
            _ => {}
        }
    }
    if edits.is_empty() {
        return None;
    }
    edits.sort_unstable_by_key(|&(index, _)| index);
    let mut out = String::with_capacity(text.len());
    let mut from = 0;
    for (index, replacement) in edits {
        let token = tokens[index];
        out.push_str(&text[from..token.start]);
        out.push_str(replacement);
        from = token.end;
    }
    out.push_str(&text[from..]);
    Some(out)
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
    // A macro splits arguments at commas inside braces too.
    let macro_arg = matches!(outer, Some((at, true)) if *at > 0
        && piece(text, &tokens[*at - 1]).starts_with("atomic_"));
    let mut depth = 0_usize;
    whole
        && tokens[start + 1..end]
            .iter()
            .all(|token| match piece(text, token) {
                "{" | "}" | "[" | "]" if macro_arg => true,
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
    fn fields_through_pointers_use_arrows() {
        assert_eq!(
            bare("if ((*value).tag == (*other).tag)").as_deref(),
            Some("if (value->tag == other->tag)")
        );
        assert_eq!(
            bare("return (*(Point *)find(i)).x;").as_deref(),
            Some("return ((Point *)find(i))->x;")
        );
        assert_eq!(
            bare("x = (*(*node).next).data;").as_deref(),
            Some("x = node->next->data;")
        );
        assert_eq!(bare(r#"show("(*value).tag", copy(*value).tag);"#), None);
        assert_eq!(bare("return (*a + b).x;"), None);
    }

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
        assert_eq!(bare("if ((a + b) > c) hilen_fail(\"(x)\");"), None);
        assert_eq!(bare("x = (a ? b : c) + 1;"), None);
    }
}

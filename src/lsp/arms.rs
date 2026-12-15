//! The arms a match gets when a line starts between its braces while they
//! hold nothing, like right behind `season {`: 1 arm for each case of the
//! enum of the value, and `_` for each value of a case. An arm runs an
//! empty block, or gives `0` when the match gives a value.

use lsp_types::{DocumentOnTypeFormattingParams, FormattingOptions, TextEdit};

use super::{Server, index::Case};
use crate::ast::ANY_CASE;

/// The char an editor sends when a line starts.
pub(super) const NEW_LINE: &str = "\n";

impl Server {
    /// The arms of the empty match the new line of `params` starts in.
    /// None when the line starts anywhere else.
    pub(super) fn arms(&self, params: &DocumentOnTypeFormattingParams) -> Option<Vec<TextEdit>> {
        if params.ch != NEW_LINE {
            return None;
        }
        let place = &params.text_document_position;
        let view = self.view(&place.text_document.uri)?;
        let text = view.text;
        let byte = view.lines.byte(place.position);
        let open = text.get(..byte)?.trim_end().len().checked_sub(1)?;
        let rest = text.get(byte..)?;
        let close = byte + rest.len() - rest.trim_start().len();
        if text.get(open..=open) != Some("{") || text.get(close..=close) != Some("}") {
            return None;
        }
        // A `}` at the indent of the line of the `{` is the one of the
        // match, not the end of a block around it.
        let indent = indent_of(text, open);
        if text.get(line_start(text, close)..close) != Some(indent) {
            return None;
        }
        let found = view
            .index
            .empty_matches
            .iter()
            .find(|found| found.open == open)?;
        let known = view.known();
        let (_, item) = known.structure(found.value.owner()?)?;
        if item.cases.is_empty() {
            return None;
        }
        let inner = format!("{indent}{}", step(&params.options));
        let mut arms = String::new();
        for case in &item.cases {
            arms.push('\n');
            arms.push_str(&inner);
            arms.push_str(&arm(case, found.gives));
        }
        arms.push('\n');
        arms.push_str(indent);
        let range = view.lines.range(&(open + 1..close));
        Some(vec![TextEdit::new(range, arms)])
    }
}

/// The arm of a case with nothing written yet, like `Rect(_ _) {}`, or
/// like `Rect(_ _) 0` when the match gives a value.
fn arm(case: &Case, gives: bool) -> String {
    let body = if gives { "0" } else { "{}" };
    if case.data.is_empty() {
        return format!("{} {body}", case.name);
    }
    let values = vec![ANY_CASE; case.data.len()].join(" ");
    format!("{}({values}) {body}", case.name)
}

/// 1 step of indent as the editor writes it.
fn step(options: &FormattingOptions) -> String {
    if options.insert_spaces {
        (0..options.tab_size).map(|_| ' ').collect()
    } else {
        "\t".to_string()
    }
}

fn line_start(text: &str, byte: usize) -> usize {
    text[..byte].rfind('\n').map_or(0, |at| at + 1)
}

/// The blanks at the start of the line the byte is on.
fn indent_of(text: &str, byte: usize) -> &str {
    let line = &text[line_start(text, byte)..byte];
    &line[..line.len() - line.trim_start().len()]
}

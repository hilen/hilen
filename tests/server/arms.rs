//! A new line between the braces of a match with no arm yet writes an arm
//! for each case of the enum of the value.

use std::str::FromStr;

use lsp_types::{
    DidChangeTextDocumentParams, DidOpenTextDocumentParams, DocumentOnTypeFormattingParams,
    FormattingOptions, Position, TextDocumentContentChangeEvent, TextDocumentIdentifier,
    TextDocumentItem, TextDocumentPositionParams, TextEdit, Uri, VersionedTextDocumentIdentifier,
    notification::{DidChangeTextDocument, DidOpenTextDocument},
    request::OnTypeFormatting,
};

use super::Editor;

const ENUMS: &str = "Season {
    Winter
    Spring
}

Shape {
    Circle(F64)
    Rect(F64 F64)
}

";

/// The body right after an Enter between the braces of each match, see
/// `indented`. The one behind `size =` gives a value.
const TYPED: &str = "main {
    season = Season.Winter
    season {

    }
    shape = Shape.Circle(1)
    shape {

    }
    size = shape {

    }
    found: I64? = 7
    found {

    }
}
";

const FILLED: &str = "main {
    season = Season.Winter
    season {
        Winter {}
        Spring {}
    }
    shape = Shape.Circle(1)
    shape {
        Circle(_) {}
        Rect(_ _) {}
    }
    size = shape {
        Circle(_) 0
        Rect(_ _) 0
    }
    found: I64? = 7
    found {
        Some(_) {}
        None {}
    }
}
";

/// A block that is no match of an enum: the one of an `if`, and one
/// behind a number.
const OTHERS: &str = "main {
    count = 3
    count {

    }
    if count > 2 {

    }
}
";

/// The text with the indent of an arm on each blank line, the way the
/// editor leaves the line it started.
fn indented(text: &str) -> String {
    text.replace("\n\n", "\n        \n")
}

fn open(editor: &mut Editor, text: &str) -> TextDocumentIdentifier {
    let uri = Uri::from_str("file:///project/main.hl").unwrap();
    editor.tell::<DidOpenTextDocument>(DidOpenTextDocumentParams {
        text_document: TextDocumentItem::new(uri.clone(), "hilen".to_string(), 1, text.to_string()),
    });
    // A match with no arm is a mistake of the text.
    assert!(!editor.problems().diagnostics.is_empty());
    TextDocumentIdentifier::new(uri)
}

/// What the server writes for an Enter that left the cursor on `line`,
/// behind 8 spaces.
fn entered(editor: &mut Editor, file: &TextDocumentIdentifier, line: u32) -> Vec<TextEdit> {
    editor
        .ask::<OnTypeFormatting>(DocumentOnTypeFormattingParams {
            text_document_position: TextDocumentPositionParams::new(
                file.clone(),
                Position::new(line, 8),
            ),
            ch: "\n".to_string(),
            options: FormattingOptions {
                tab_size: 4,
                insert_spaces: true,
                ..FormattingOptions::default()
            },
        })
        .unwrap_or_default()
}

/// The text with the edits of 1 answer in it. Each char of the text is 1
/// byte.
fn apply(text: &str, edits: &[TextEdit]) -> String {
    let byte = |at: Position| {
        let lines = text.split_inclusive('\n').take(at.line as usize);
        lines.map(str::len).sum::<usize>() + at.character as usize
    };
    let mut changed = text.to_string();
    for edit in edits.iter().rev() {
        changed.replace_range(byte(edit.range.start)..byte(edit.range.end), &edit.new_text);
    }
    changed
}

#[test]
fn a_new_line_in_an_empty_match_writes_an_arm_for_each_case() {
    let mut editor = Editor::start();
    let typed = format!("{ENUMS}{}", indented(TYPED));
    let file = open(&mut editor, &typed);
    // From the last match up, so the lines of the ones above stay.
    let mut filled = typed.clone();
    for line in [24, 20, 17, 13] {
        filled = apply(&filled, &entered(&mut editor, &file, line));
    }
    assert_eq!(filled, format!("{ENUMS}{FILLED}"));

    editor.tell::<DidChangeTextDocument>(DidChangeTextDocumentParams {
        text_document: VersionedTextDocumentIdentifier::new(file.uri.clone(), 2),
        content_changes: vec![TextDocumentContentChangeEvent {
            range: None,
            range_length: None,
            text: filled,
        }],
    });
    assert!(editor.problems().diagnostics.is_empty());
    editor.end();
}

#[test]
fn a_new_line_in_another_block_writes_nothing() {
    let mut editor = Editor::start();
    let file = open(&mut editor, &indented(OTHERS));
    assert!(entered(&mut editor, &file, 3).is_empty());
    assert!(entered(&mut editor, &file, 6).is_empty());
    editor.end();
}

//! The run buttons of an editor: a lens on each function that takes no
//! value and on each test, with the words of `math run`.

use std::str::FromStr;

use lsp_types::{
    CodeLens, CodeLensParams, DidChangeTextDocumentParams, DidOpenTextDocumentParams, Position,
    Range, TextDocumentContentChangeEvent, TextDocumentIdentifier, TextDocumentItem, Uri,
    VersionedTextDocumentIdentifier,
    notification::{DidChangeTextDocument, DidOpenTextDocument},
    request::CodeLensRequest,
};
use serde_json::from_value;

use super::{Editor, SOURCE};

fn lenses(editor: &mut Editor, file: &TextDocumentIdentifier) -> Vec<CodeLens> {
    editor
        .ask::<CodeLensRequest>(CodeLensParams {
            text_document: file.clone(),
            work_done_progress_params: Default::default(),
            partial_result_params: Default::default(),
        })
        .unwrap()
}

/// `main` runs with the file alone, any other function that takes no
/// value with its name behind the file, the words of `math run`.
#[test]
fn each_function_that_takes_no_value_has_a_lens_that_runs_it() {
    let mut editor = Editor::start();
    let uri = Uri::from_str("file:///project/main.math").unwrap();
    let file = TextDocumentIdentifier::new(uri.clone());
    editor.tell::<DidOpenTextDocument>(DidOpenTextDocumentParams {
        text_document: TextDocumentItem::new(
            uri.clone(),
            "math".to_string(),
            1,
            SOURCE.to_string(),
        ),
    });
    editor.problems();

    let [lens] = lenses(&mut editor, &file).try_into().unwrap();
    // The name of `main`, the first word of its line.
    assert_eq!(
        lens.range,
        Range::new(Position::new(5, 0), Position::new(5, 4))
    );
    let command = lens.command.unwrap();
    assert_eq!(command.command, "math.run");
    assert_eq!(command.title, "Run");
    let [argument] = command.arguments.unwrap().try_into().unwrap();
    assert_eq!(from_value::<Uri>(argument).unwrap(), uri);

    // `area` takes values, so it has none. A function renamed from
    // `main` runs by its name.
    editor.tell::<DidChangeTextDocument>(DidChangeTextDocumentParams {
        text_document: VersionedTextDocumentIdentifier::new(uri.clone(), 2),
        content_changes: vec![TextDocumentContentChangeEvent {
            range: Some(lens.range),
            range_length: None,
            text: "start".to_string(),
        }],
    });
    editor.problems();
    let [lens] = lenses(&mut editor, &file).try_into().unwrap();
    let [file_argument, name] = lens.command.unwrap().arguments.unwrap().try_into().unwrap();
    assert_eq!(from_value::<Uri>(file_argument).unwrap(), uri);
    assert_eq!(from_value::<String>(name).unwrap(), "start");
    editor.end();
}

/// A test runs by its name behind the file, also one named `main` in a file
/// with no function `main`.
#[test]
fn each_test_has_a_lens_that_runs_it() {
    let mut editor = Editor::start();
    let uri = Uri::from_str("file:///project/calc.math").unwrap();
    let file = TextDocumentIdentifier::new(uri.clone());
    let source = "test adds {\n    expect(1 + 1 == 2)\n}\n\ntest main {\n    expect(true)\n}\n";
    editor.tell::<DidOpenTextDocument>(DidOpenTextDocumentParams {
        text_document: TextDocumentItem::new(
            uri.clone(),
            "math".to_string(),
            1,
            source.to_string(),
        ),
    });
    editor.problems();
    let found: Vec<(Range, String)> = lenses(&mut editor, &file)
        .into_iter()
        .map(|lens| {
            let command = lens.command.unwrap();
            assert_eq!(command.command, "math.run");
            let [file_argument, name] = command.arguments.unwrap().try_into().unwrap();
            assert_eq!(from_value::<Uri>(file_argument).unwrap(), uri);
            (lens.range, from_value::<String>(name).unwrap())
        })
        .collect();
    assert_eq!(
        found,
        [
            (
                Range::new(Position::new(0, 5), Position::new(0, 9)),
                "adds".to_string()
            ),
            (
                Range::new(Position::new(4, 5), Position::new(4, 9)),
                "main".to_string()
            ),
        ]
    );
    editor.end();
}

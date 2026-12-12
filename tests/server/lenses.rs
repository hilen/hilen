//! The run buttons of an editor: a lens on each function that takes no
//! value and on each test, with the words of `math run`.

use std::str::FromStr;

use lsp_types::{
    CodeLens, CodeLensParams, DidChangeTextDocumentParams, DidOpenTextDocumentParams, Position,
    Range, SemanticTokensParams, SemanticTokensResult, TextDocumentContentChangeEvent,
    TextDocumentIdentifier, TextDocumentItem, Uri, VersionedTextDocumentIdentifier,
    notification::{DidChangeTextDocument, DidOpenTextDocument},
    request::{CodeLensRequest, SemanticTokensFullRequest},
};
use serde_json::from_value;

use super::{Editor, SOURCE};

pub fn lenses(editor: &mut Editor, file: &TextDocumentIdentifier) -> Vec<CodeLens> {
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

/// A raw text is read like any text, so the function it stands in keeps
/// its lens and each of its lines gets colors.
#[test]
fn a_file_with_raw_texts_keeps_its_lens_and_its_colors() {
    let source = "Point {\n    x: R\n}\n\nmain {\n    text = `{\"x\": 1}`\n    long = `[\n      1\n    ]`\n    p: Point = from_json(text)?\n    print(p)\n}\n";
    let mut editor = Editor::start();
    let uri = Uri::from_str("file:///project/main.math").unwrap();
    let file = TextDocumentIdentifier::new(uri.clone());
    editor.tell::<DidOpenTextDocument>(DidOpenTextDocumentParams {
        text_document: TextDocumentItem::new(uri, "math".to_string(), 1, source.to_string()),
    });
    let problems = editor.problems();
    assert!(
        problems.diagnostics.is_empty(),
        "{:?}",
        problems.diagnostics
    );
    let [lens] = lenses(&mut editor, &file).try_into().unwrap();
    assert_eq!(
        lens.range,
        Range::new(Position::new(4, 0), Position::new(4, 4))
    );
    let tokens = editor
        .ask::<SemanticTokensFullRequest>(SemanticTokensParams {
            text_document: file,
            work_done_progress_params: Default::default(),
            partial_result_params: Default::default(),
        })
        .unwrap();
    let SemanticTokensResult::Tokens(tokens) = tokens else {
        panic!("the whole list of tokens was due");
    };
    let mut line = 0;
    let mut colored = Vec::new();
    for token in &tokens.data {
        line += token.delta_line;
        colored.push(line);
    }
    colored.dedup();
    assert_eq!(colored, [0, 1, 4, 5, 6, 7, 8, 9, 10]);
    editor.end();
}

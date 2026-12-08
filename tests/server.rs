use std::{
    io::BufReader,
    process::{Child, ChildStdin, ChildStdout, Command, Stdio},
    str::FromStr,
};

use lsp_server::{Message, Notification, Request, RequestId, Response};
use lsp_types::{
    ClientCapabilities, CodeLens, CodeLensParams, CompletionItemKind, CompletionParams,
    CompletionResponse, DidChangeTextDocumentParams, DidCloseTextDocumentParams,
    DidOpenTextDocumentParams, GeneralClientCapabilities, GotoDefinitionParams,
    GotoDefinitionResponse, HoverContents, HoverParams, InitializeParams, InitializedParams,
    Location, MarkupContent, MarkupKind, Position, PositionEncodingKind, PublishDiagnosticsParams,
    Range, ReferenceContext, ReferenceParams, RenameParams, SemanticTokensParams,
    SemanticTokensResult, TextDocumentContentChangeEvent, TextDocumentIdentifier, TextDocumentItem,
    TextDocumentPositionParams, Uri, VersionedTextDocumentIdentifier,
    notification::{
        DidChangeTextDocument, DidCloseTextDocument, DidOpenTextDocument, Exit, Initialized,
        Notification as NotificationKind, PublishDiagnostics,
    },
    request::{
        CodeLensRequest, Completion, GotoDefinition, HoverRequest, Initialize, References, Rename,
        Request as RequestKind, SemanticTokensFullRequest, Shutdown,
    },
};
use serde_json::from_value;

/// `heigth` in the body is the mistake. The comment has chars of 2 bytes,
/// so a place after it tells bytes from chars.
const SOURCE: &str = "// да\nfn area(width: R, height: R) -> R {\n    width * heigth\n}\n\nfn main() {\n    print(area(3, 4));\n}\n";

/// The side of an editor: it starts `math lsp` and talks to it.
struct Editor {
    server: Child,
    input: ChildStdin,
    output: BufReader<ChildStdout>,
    asked: i32,
}

impl Editor {
    fn start() -> Self {
        let mut server = Command::new(env!("CARGO_BIN_EXE_math"))
            .arg("lsp")
            .stdin(Stdio::piped())
            .stdout(Stdio::piped())
            .spawn()
            .unwrap();
        let input = server.stdin.take().unwrap();
        let output = BufReader::new(server.stdout.take().unwrap());
        let mut editor = Self {
            server,
            input,
            output,
            asked: 0,
        };
        let result = editor.ask::<Initialize>(InitializeParams {
            capabilities: ClientCapabilities {
                general: Some(GeneralClientCapabilities {
                    position_encodings: Some(vec![
                        PositionEncodingKind::UTF8,
                        PositionEncodingKind::UTF16,
                    ]),
                    ..GeneralClientCapabilities::default()
                }),
                ..ClientCapabilities::default()
            },
            ..InitializeParams::default()
        });
        assert_eq!(
            result.capabilities.position_encoding,
            Some(PositionEncodingKind::UTF8)
        );
        editor.tell::<Initialized>(InitializedParams {});
        editor
    }

    fn tell<N: NotificationKind>(&mut self, params: N::Params) {
        Message::Notification(Notification::new(N::METHOD.to_string(), params))
            .write(&mut self.input)
            .unwrap();
    }

    fn answer<R: RequestKind>(&mut self, params: R::Params) -> Response {
        self.asked += 1;
        let id = RequestId::from(self.asked);
        Message::Request(Request::new(id.clone(), R::METHOD.to_string(), params))
            .write(&mut self.input)
            .unwrap();
        match Message::read(&mut self.output).unwrap() {
            Some(Message::Response(response)) if response.id == id => response,
            other => panic!("no answer to {}, this came: {other:?}", R::METHOD),
        }
    }

    fn ask<R: RequestKind>(&mut self, params: R::Params) -> R::Result {
        match self.answer::<R>(params).response_result {
            Ok(result) => from_value(result).unwrap(),
            Err(error) => panic!("{} was refused: {}", R::METHOD, error.message),
        }
    }

    /// The message of the error the server answers a request with.
    fn refused<R: RequestKind>(&mut self, params: R::Params) -> String {
        match self.answer::<R>(params).response_result {
            Ok(result) => panic!("{} was answered with {result}", R::METHOD),
            Err(error) => error.message,
        }
    }

    /// The problems the server sends after the text of a file changed.
    fn problems(&mut self) -> PublishDiagnosticsParams {
        match Message::read(&mut self.output).unwrap() {
            Some(Message::Notification(notice)) if notice.method == PublishDiagnostics::METHOD => {
                from_value(notice.params).unwrap()
            }
            other => panic!("no problems came, but {other:?}"),
        }
    }

    fn end(mut self) {
        self.ask::<Shutdown>(());
        self.tell::<Exit>(());
        assert!(self.server.wait().unwrap().success());
    }
}

fn rename(place: &TextDocumentPositionParams, new_name: &str) -> RenameParams {
    RenameParams {
        text_document_position: place.clone(),
        new_name: new_name.to_string(),
        work_done_progress_params: Default::default(),
    }
}

#[test]
fn an_editor_gets_problems_names_and_colors() {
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
    let problems = editor.problems();
    assert_eq!(problems.version, Some(1));
    let [problem] = problems.diagnostics.as_slice() else {
        panic!("1 problem was due: {:?}", problems.diagnostics);
    };
    assert_eq!(problem.message, "unknown variable `heigth`");
    let mistake = Range::new(Position::new(2, 12), Position::new(2, 18));
    assert_eq!(problem.range, mistake);

    // The edit of only the wrong word, the way codeloom sends a change.
    editor.tell::<DidChangeTextDocument>(DidChangeTextDocumentParams {
        text_document: VersionedTextDocumentIdentifier::new(uri.clone(), 2),
        content_changes: vec![TextDocumentContentChangeEvent {
            range: Some(mistake),
            range_length: None,
            text: "height".to_string(),
        }],
    });
    let problems = editor.problems();
    assert_eq!(problems.version, Some(2));
    assert!(
        problems.diagnostics.is_empty(),
        "{:?}",
        problems.diagnostics
    );

    // The cursor in the call of `area` in `main`.
    let call = TextDocumentPositionParams::new(file.clone(), Position::new(6, 11));
    let hover = editor
        .ask::<HoverRequest>(HoverParams {
            text_document_position_params: call.clone(),
            work_done_progress_params: Default::default(),
        })
        .unwrap();
    assert_eq!(
        hover.contents,
        HoverContents::Markup(MarkupContent {
            kind: MarkupKind::Markdown,
            value: "```math\nfn area(width: R, height: R) -> R\n```".to_string(),
        })
    );

    let defined = editor.ask::<GotoDefinition>(GotoDefinitionParams {
        text_document_position_params: call.clone(),
        work_done_progress_params: Default::default(),
        partial_result_params: Default::default(),
    });
    let name = Range::new(Position::new(1, 3), Position::new(1, 7));
    assert_eq!(
        defined,
        Some(GotoDefinitionResponse::Scalar(Location::new(
            uri.clone(),
            name
        )))
    );

    let uses = editor
        .ask::<References>(ReferenceParams {
            text_document_position: call.clone(),
            context: ReferenceContext {
                include_declaration: true,
            },
            work_done_progress_params: Default::default(),
            partial_result_params: Default::default(),
        })
        .unwrap();
    let places: Vec<_> = uses.iter().map(|location| location.range.start).collect();
    assert_eq!(places, [Position::new(1, 3), Position::new(6, 10)]);

    let edit = editor.ask::<Rename>(rename(&call, "surface")).unwrap();
    let edits = &edit.changes.unwrap()[&uri];
    assert_eq!(edits.len(), 2);
    assert!(edits.iter().all(|edit| edit.new_text == "surface"));
    assert_eq!(
        editor.refused::<Rename>(rename(&call, "2x")),
        "`2x` is not a name Math can use"
    );

    let offered = editor
        .ask::<Completion>(CompletionParams {
            text_document_position: call,
            context: None,
            work_done_progress_params: Default::default(),
            partial_result_params: Default::default(),
        })
        .unwrap();
    let CompletionResponse::Array(items) = offered else {
        panic!("a plain list was due");
    };
    let labels: Vec<_> = items.iter().map(|item| item.label.as_str()).collect();
    assert_eq!(
        labels,
        [
            "print", "fn", "struct", "impl", "let", "var", "R", "area", "main"
        ]
    );

    let tokens = editor
        .ask::<SemanticTokensFullRequest>(SemanticTokensParams {
            text_document: file.clone(),
            work_done_progress_params: Default::default(),
            partial_result_params: Default::default(),
        })
        .unwrap();
    let SemanticTokensResult::Tokens(tokens) = tokens else {
        panic!("the whole list of tokens was due");
    };
    let first: Vec<_> = tokens
        .data
        .iter()
        .take(3)
        .map(|token| {
            (
                token.delta_line,
                token.delta_start,
                token.length,
                token.token_type,
            )
        })
        .collect();
    // The comment of 7 bytes, then `fn` and `area` on the next line.
    assert_eq!(first, [(0, 0, 7, 5), (1, 0, 2, 0), (0, 3, 4, 3)]);

    editor.tell::<DidCloseTextDocument>(DidCloseTextDocumentParams {
        text_document: file,
    });
    assert!(editor.problems().diagnostics.is_empty());
    editor.end();
}

fn lenses(editor: &mut Editor, file: &TextDocumentIdentifier) -> Vec<CodeLens> {
    editor
        .ask::<CodeLensRequest>(CodeLensParams {
            text_document: file.clone(),
            work_done_progress_params: Default::default(),
            partial_result_params: Default::default(),
        })
        .unwrap()
}

#[test]
fn main_has_a_lens_that_runs_the_file() {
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
    // The name of `main` on the line of its `fn`.
    assert_eq!(
        lens.range,
        Range::new(Position::new(5, 3), Position::new(5, 7))
    );
    let command = lens.command.unwrap();
    assert_eq!(command.command, "math.run");
    assert_eq!(command.title, "Run");
    let [argument] = command.arguments.unwrap().try_into().unwrap();
    assert_eq!(from_value::<Uri>(argument).unwrap(), uri);

    // With `main` renamed the file is no program.
    editor.tell::<DidChangeTextDocument>(DidChangeTextDocumentParams {
        text_document: VersionedTextDocumentIdentifier::new(uri, 2),
        content_changes: vec![TextDocumentContentChangeEvent {
            range: Some(lens.range),
            range_length: None,
            text: "start".to_string(),
        }],
    });
    editor.problems();
    assert!(lenses(&mut editor, &file).is_empty());
    editor.end();
}

/// A struct with a method, and a `let` that holds one.
const POINT: &str = "struct Point { x: R, y: R }\n\nimpl Point {\n    fn sum() -> R { x + y }\n}\n\nfn main() {\n    let p = Point { x: 1, y: 2 };\n    print(p.sum() + p.x);\n}\n";

fn hover(editor: &mut Editor, place: &TextDocumentPositionParams) -> String {
    let hover = editor
        .ask::<HoverRequest>(HoverParams {
            text_document_position_params: place.clone(),
            work_done_progress_params: Default::default(),
        })
        .unwrap();
    match hover.contents {
        HoverContents::Markup(text) => text.value,
        other => panic!("a hover in markdown was due: {other:?}"),
    }
}

#[test]
fn an_editor_gets_what_stands_behind_a_dot() {
    let mut editor = Editor::start();
    let uri = Uri::from_str("file:///project/main.math").unwrap();
    let file = TextDocumentIdentifier::new(uri.clone());
    editor.tell::<DidOpenTextDocument>(DidOpenTextDocumentParams {
        text_document: TextDocumentItem::new(uri.clone(), "math".to_string(), 1, POINT.to_string()),
    });
    assert!(editor.problems().diagnostics.is_empty());
    let at = |line, character| {
        TextDocumentPositionParams::new(file.clone(), Position::new(line, character))
    };

    // Right behind the dot of `p.sum()`.
    let offered = editor
        .ask::<Completion>(CompletionParams {
            text_document_position: at(8, 12),
            context: None,
            work_done_progress_params: Default::default(),
            partial_result_params: Default::default(),
        })
        .unwrap();
    let CompletionResponse::Array(items) = offered else {
        panic!("a plain list was due");
    };
    let offers: Vec<_> = items
        .iter()
        .map(|item| (item.label.as_str(), item.kind.unwrap()))
        .collect();
    assert_eq!(
        offers,
        [
            ("x", CompletionItemKind::FIELD),
            ("y", CompletionItemKind::FIELD),
            ("sum", CompletionItemKind::METHOD)
        ]
    );

    // A built in type has no source, its hover says what it is in words.
    assert_eq!(
        hover(&mut editor, &at(0, 18)),
        "```math\nR\n```\n\nA built in real number, a 64 bit float."
    );
    // The `x` of `p.x`, the `p` in front of it and the `Point` of its value.
    assert_eq!(hover(&mut editor, &at(8, 22)), "```math\nx: R\n```");
    assert_eq!(hover(&mut editor, &at(8, 20)), "```math\nlet p: Point\n```");
    assert_eq!(
        hover(&mut editor, &at(7, 12)),
        "```math\nstruct Point { x: R, y: R }\n```"
    );

    // The call of `sum` leads to the method in the `impl` block.
    let defined = editor.ask::<GotoDefinition>(GotoDefinitionParams {
        text_document_position_params: at(8, 13),
        work_done_progress_params: Default::default(),
        partial_result_params: Default::default(),
    });
    let name = Range::new(Position::new(3, 7), Position::new(3, 10));
    assert_eq!(
        defined,
        Some(GotoDefinitionResponse::Scalar(Location::new(
            uri.clone(),
            name
        )))
    );

    // The field where it is defined, bare in the method, in the struct
    // value and behind the dot.
    let edit = editor.ask::<Rename>(rename(&at(8, 22), "left")).unwrap();
    let starts: Vec<_> = edit.changes.unwrap()[&uri]
        .iter()
        .map(|edit| edit.range.start)
        .collect();
    assert_eq!(
        starts,
        [
            Position::new(0, 15),
            Position::new(3, 20),
            Position::new(7, 20),
            Position::new(8, 22)
        ]
    );

    let tokens = editor
        .ask::<SemanticTokensFullRequest>(SemanticTokensParams {
            text_document: file.clone(),
            work_done_progress_params: Default::default(),
            partial_result_params: Default::default(),
        })
        .unwrap();
    let SemanticTokensResult::Tokens(tokens) = tokens else {
        panic!("the whole list of tokens was due");
    };
    // `struct` is a keyword, `Point` a type and `x` a field, which is the
    // last kind of the legend.
    let first: Vec<_> = tokens
        .data
        .iter()
        .take(3)
        .map(|token| (token.delta_start, token.length, token.token_type))
        .collect();
    assert_eq!(first, [(0, 6, 0), (7, 5, 2), (8, 1, 7)]);
    // The `p` of the `let` is a variable.
    assert!(tokens.data.iter().any(|token| token.token_type == 6));

    // A field the struct does not have is a problem at its name.
    let mistake = Range::new(Position::new(8, 22), Position::new(8, 23));
    editor.tell::<DidChangeTextDocument>(DidChangeTextDocumentParams {
        text_document: VersionedTextDocumentIdentifier::new(uri, 2),
        content_changes: vec![TextDocumentContentChangeEvent {
            range: Some(mistake),
            range_length: None,
            text: "z".to_string(),
        }],
    });
    let problems = editor.problems();
    let [problem] = problems.diagnostics.as_slice() else {
        panic!("1 problem was due: {:?}", problems.diagnostics);
    };
    assert_eq!(problem.message, "`Point` has no field `z`");
    assert_eq!(problem.range, mistake);
    editor.end();
}

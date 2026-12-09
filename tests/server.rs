use std::{
    fs::{create_dir_all, metadata, read_to_string, write},
    io::BufReader,
    path::Path,
    process::{Child, ChildStdin, ChildStdout, Command, Stdio},
    str::FromStr,
};

use lsp_server::{Message, Notification, Request, RequestId, Response};
use lsp_types::{
    ClientCapabilities, CodeLens, CodeLensParams, CompletionItemKind, CompletionParams,
    CompletionResponse, DidChangeTextDocumentParams, DidCloseTextDocumentParams,
    DidOpenTextDocumentParams, GeneralClientCapabilities, GotoDefinitionParams,
    GotoDefinitionResponse, HoverContents, HoverParams, InitializeParams, InitializedParams,
    InlayHint, InlayHintLabel, InlayHintParams, Location, MarkupContent, MarkupKind, OneOf,
    Position, PositionEncodingKind, PublishDiagnosticsParams, Range, ReferenceContext,
    ReferenceParams, RenameParams, SemanticTokensParams, SemanticTokensResult,
    TextDocumentContentChangeEvent, TextDocumentIdentifier, TextDocumentItem,
    TextDocumentPositionParams, Uri, VersionedTextDocumentIdentifier,
    notification::{
        DidChangeTextDocument, DidCloseTextDocument, DidOpenTextDocument, Exit, Initialized,
        Notification as NotificationKind, PublishDiagnostics,
    },
    request::{
        CodeLensRequest, Completion, GotoDefinition, HoverRequest, Initialize, InlayHintRequest,
        References, Rename, Request as RequestKind, SemanticTokensFullRequest, Shutdown,
    },
};
use serde_json::from_value;
use tempfile::{TempDir, tempdir};
use url::Url;

/// `heigth` in the body is the mistake. The comment has chars of 2 bytes,
/// so a place after it tells bytes from chars.
const SOURCE: &str = "// да\narea(width: R, height: R) {\n    width * heigth\n}\n\nmain {\n    print(area(3, 4))\n}\n";

/// The side of an editor: it starts `math lsp` and talks to it.
struct Editor {
    server: Child,
    input: ChildStdin,
    output: BufReader<ChildStdout>,
    asked: i32,
    /// The cache folder of the server, where it writes the copies of the
    /// standard library.
    cache: TempDir,
}

impl Editor {
    fn start() -> Self {
        let cache = tempdir().unwrap();
        let mut server = Command::new(env!("CARGO_BIN_EXE_math"))
            .arg("lsp")
            .env("XDG_CACHE_HOME", cache.path())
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
            cache,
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
        assert_eq!(
            result.capabilities.inlay_hint_provider,
            Some(OneOf::Left(true))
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
    assert_eq!(problem.message, "unknown name `heigth`");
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
            value: "```math\narea(width: R, height: R) -> R\n```".to_string(),
        })
    );

    let defined = editor.ask::<GotoDefinition>(GotoDefinitionParams {
        text_document_position_params: call.clone(),
        work_done_progress_params: Default::default(),
        partial_result_params: Default::default(),
    });
    let name = Range::new(Position::new(1, 0), Position::new(1, 4));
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
    assert_eq!(places, [Position::new(1, 0), Position::new(6, 10)]);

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
            "print", "if", "else", "R", "PI", "sin", "cos", "exp", "log", "atan2", "sqrt", "floor",
            "C", "I", "area", "main"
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
    // The comment of 7 bytes, then `area` and `width` on the next line.
    assert_eq!(first, [(0, 0, 7, 5), (1, 0, 4, 3), (0, 5, 5, 4)]);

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
const POINT: &str = "Point { x: R y: R }\n\nPoint {\n    sum { x + y }\n}\n\nmain {\n    p = Point { x: 1 y: 2 }\n    print(p.sum + p.x)\n}\n";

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

    // Right behind the dot of `p.sum`.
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
        hover(&mut editor, &at(0, 11)),
        "```math\nR\n```\n\nA built in real number, a 64 bit float."
    );
    // The `x` of `p.x`, the `p` in front of it and the `Point` of its value.
    assert_eq!(hover(&mut editor, &at(8, 20)), "```math\nx: R\n```");
    assert_eq!(hover(&mut editor, &at(8, 18)), "```math\np: Point\n```");
    assert_eq!(
        hover(&mut editor, &at(7, 8)),
        "```math\nPoint { x: R y: R }\n```"
    );
    // `sum` has no `()` and no `->`. Its hover says what it gives.
    assert_eq!(hover(&mut editor, &at(8, 13)), "```math\nsum -> R\n```");

    // The call of `sum` leads to the method in the block of methods.
    let defined = editor.ask::<GotoDefinition>(GotoDefinitionParams {
        text_document_position_params: at(8, 13),
        work_done_progress_params: Default::default(),
        partial_result_params: Default::default(),
    });
    let name = Range::new(Position::new(3, 4), Position::new(3, 7));
    assert_eq!(
        defined,
        Some(GotoDefinitionResponse::Scalar(Location::new(
            uri.clone(),
            name
        )))
    );

    // The field where it is defined, bare in the method, in the struct
    // value and behind the dot.
    let edit = editor.ask::<Rename>(rename(&at(8, 20), "left")).unwrap();
    let starts: Vec<_> = edit.changes.unwrap()[&uri]
        .iter()
        .map(|edit| edit.range.start)
        .collect();
    assert_eq!(
        starts,
        [
            Position::new(0, 8),
            Position::new(3, 10),
            Position::new(7, 16),
            Position::new(8, 20)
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
    // `Point` is a type, `x` a field and `R` a type again.
    let first: Vec<_> = tokens
        .data
        .iter()
        .take(3)
        .map(|token| (token.delta_start, token.length, token.token_type))
        .collect();
    assert_eq!(first, [(0, 5, 2), (8, 1, 7), (3, 1, 2)]);
    // The `p` of the `let` is a variable.
    assert!(tokens.data.iter().any(|token| token.token_type == 6));

    // A name the struct does not have is a problem at that name.
    let mistake = Range::new(Position::new(8, 20), Position::new(8, 21));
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
    assert_eq!(problem.message, "`Point` has no field and no method `z`");
    assert_eq!(problem.range, mistake);
    editor.end();
}

/// A program that uses the standard library and an `if`.
const CIRCLE: &str = "area R {\n    if a < 0 { 0 } else { PI * a^2 }\n}\n\nmain {\n    z = 3 + 4i\n    print(area(z.abs))\n}\n";

/// The hints of a whole file, each as its place and its text.
fn hints(editor: &mut Editor, file: &TextDocumentIdentifier) -> Vec<(Position, String)> {
    let found: Vec<InlayHint> = editor
        .ask::<InlayHintRequest>(InlayHintParams {
            text_document: file.clone(),
            range: Range::new(Position::new(0, 0), Position::new(999, 0)),
            work_done_progress_params: Default::default(),
        })
        .unwrap();
    found
        .into_iter()
        .map(|hint| {
            assert_eq!(hint.padding_left, Some(true));
            let InlayHintLabel::String(text) = hint.label else {
                panic!("a hint in 1 piece was due");
            };
            (hint.position, text)
        })
        .collect()
}

/// A function that leaves what it gives to its body gets a hint behind
/// its head. One with a `->` and one that gives nothing get none.
#[test]
fn a_function_with_no_written_result_gets_a_hint() {
    let mut editor = Editor::start();
    let uri = Uri::from_str("file:///project/main.math").unwrap();
    let file = TextDocumentIdentifier::new(uri.clone());
    let source = "Point { x: R y: R }\n\nPoint {\n    sum { x + y }\n    same -> Point { self }\n}\n\norigin {\n    Point { x: 0 y: 0 }\n}\n\nmain {\n    print(origin.sum)\n}\n";
    editor.tell::<DidOpenTextDocument>(DidOpenTextDocumentParams {
        text_document: TextDocumentItem::new(
            uri.clone(),
            "math".to_string(),
            1,
            source.to_string(),
        ),
    });
    assert!(editor.problems().diagnostics.is_empty());
    assert_eq!(
        hints(&mut editor, &file),
        [
            (Position::new(3, 7), "-> R".to_string()),
            (Position::new(7, 6), "-> Point".to_string())
        ]
    );

    // With a `;` behind its last value `sum` gives nothing, and its call
    // needs `()` then. The hint is gone and the compiler names the call.
    editor.tell::<DidChangeTextDocument>(DidChangeTextDocumentParams {
        text_document: VersionedTextDocumentIdentifier::new(uri, 2),
        content_changes: vec![TextDocumentContentChangeEvent {
            range: Some(Range::new(Position::new(3, 15), Position::new(3, 15))),
            range_length: None,
            text: ";".to_string(),
        }],
    });
    let problems = editor.problems();
    let [problem] = problems.diagnostics.as_slice() else {
        panic!("1 problem was due: {:?}", problems.diagnostics);
    };
    assert_eq!(
        problem.message,
        "`sum` gives no value, so it is called with `()`"
    );
    assert_eq!(
        problem.range,
        Range::new(Position::new(12, 17), Position::new(12, 20))
    );
    assert_eq!(
        hints(&mut editor, &file),
        [(Position::new(7, 6), "-> Point".to_string())]
    );
    editor.end();
}

/// The file a place is in and the text its range covers there.
fn target(editor: &mut Editor, place: &TextDocumentPositionParams) -> (Uri, String) {
    let defined = editor.ask::<GotoDefinition>(GotoDefinitionParams {
        text_document_position_params: place.clone(),
        work_done_progress_params: Default::default(),
        partial_result_params: Default::default(),
    });
    let Some(GotoDefinitionResponse::Scalar(location)) = defined else {
        panic!("1 place was due: {defined:?}");
    };
    let path = Url::parse(location.uri.as_str())
        .unwrap()
        .to_file_path()
        .unwrap();
    let text = read_to_string(path).unwrap();
    let range = location.range;
    assert_eq!(range.start.line, range.end.line);
    let line = text.lines().nth(range.start.line as usize).unwrap();
    let name = &line[range.start.character as usize..range.end.character as usize];
    (location.uri, name.to_string())
}

#[test]
fn a_name_of_the_standard_library_leads_to_its_copy_on_the_disk() {
    let mut editor = Editor::start();
    let uri = Uri::from_str("file:///project/main.math").unwrap();
    let file = TextDocumentIdentifier::new(uri.clone());
    editor.tell::<DidOpenTextDocument>(DidOpenTextDocumentParams {
        text_document: TextDocumentItem::new(
            uri.clone(),
            "math".to_string(),
            1,
            CIRCLE.to_string(),
        ),
    });
    assert!(editor.problems().diagnostics.is_empty());
    let at = |line, character| {
        TextDocumentPositionParams::new(file.clone(), Position::new(line, character))
    };
    let copies = editor.cache.path().join("math").join("std");

    // `PI` in `area`.
    let pi = at(1, 26);
    assert_eq!(
        hover(&mut editor, &pi),
        "```math\nPI = 3.141592653589793\n```"
    );
    let (consts, name) = target(&mut editor, &pi);
    assert_eq!(name, "PI");
    let consts_path = Url::parse(consts.as_str()).unwrap().to_file_path().unwrap();
    // The copies stand in a folder named by the text of the library, and
    // have no write permission.
    assert_eq!(consts_path.file_name().unwrap(), "consts.math");
    assert_eq!(consts_path.parent().unwrap().parent().unwrap(), copies);
    assert!(metadata(&consts_path).unwrap().permissions().readonly());
    // The method `abs` of `z`, which is a `C` by the `+` of the library.
    let (complex, name) = target(&mut editor, &at(6, 17));
    assert_eq!(name, "abs");
    let complex_path = Url::parse(complex.as_str())
        .unwrap()
        .to_file_path()
        .unwrap();
    assert_eq!(complex_path, consts_path.with_file_name("complex.math"));
    assert_eq!(hover(&mut editor, &at(6, 15)), "```math\nz: C\n```");

    // A name of the library is defined in another file.
    assert_eq!(
        editor.refused::<Rename>(rename(&pi, "TAU")),
        "only a name this file defines can be renamed"
    );

    // The `a` of `area R`, in `if a < 0`. Its place is the type in the
    // head, and it has no name there to change.
    let value = at(1, 7);
    assert_eq!(hover(&mut editor, &value), "```math\na: R\n```");
    let defined = editor.ask::<GotoDefinition>(GotoDefinitionParams {
        text_document_position_params: value.clone(),
        work_done_progress_params: Default::default(),
        partial_result_params: Default::default(),
    });
    let head = Range::new(Position::new(0, 5), Position::new(0, 6));
    assert_eq!(
        defined,
        Some(GotoDefinitionResponse::Scalar(Location::new(
            uri.clone(),
            head
        )))
    );
    assert_eq!(
        editor.refused::<Rename>(rename(&value, "radius")),
        "the parameter of a function that takes 1 value is always `a`"
    );
    assert_eq!(hover(&mut editor, &at(6, 10)), "```math\narea R -> R\n```");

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
    // `if` and `else` are keywords with the mark of the legend, and `PI`
    // is the 1 token with the type of a constant.
    let marked = tokens
        .data
        .iter()
        .filter(|token| token.token_modifiers_bitset == 1)
        .map(|token| (token.token_type, token.length))
        .collect::<Vec<_>>();
    assert_eq!(marked, [(0, 2), (0, 4)]);
    let constants = tokens
        .data
        .iter()
        .filter(|token| token.token_type == 8)
        .count();
    assert_eq!(constants, 1);

    // An editor that opens the copy gets no problems for it, and a name
    // in it still says what it is.
    let text = read_to_string(&consts_path).unwrap();
    editor.tell::<DidOpenTextDocument>(DidOpenTextDocumentParams {
        text_document: TextDocumentItem::new(consts.clone(), "math".to_string(), 1, text),
    });
    assert!(editor.problems().diagnostics.is_empty());
    let (same, name) = target(&mut editor, &pi);
    assert_eq!((same, name.as_str()), (consts, "PI"));
    editor.end();
}

/// The address of a file.
fn address(path: &Path) -> Uri {
    Uri::from_str(Url::from_file_path(path).unwrap().as_str()).unwrap()
}

fn open(editor: &mut Editor, uri: &Uri, text: &str) {
    editor.tell::<DidOpenTextDocument>(DidOpenTextDocumentParams {
        text_document: TextDocumentItem::new(uri.clone(), "math".to_string(), 1, text.to_string()),
    });
}

/// Sends the whole text of a file as its new text.
fn retype(editor: &mut Editor, uri: &Uri, version: i32, text: &str) {
    editor.tell::<DidChangeTextDocument>(DidChangeTextDocumentParams {
        text_document: VersionedTextDocumentIdentifier::new(uri.clone(), version),
        content_changes: vec![TextDocumentContentChangeEvent {
            range: None,
            range_length: None,
            text: text.to_string(),
        }],
    });
}

#[test]
fn a_file_of_a_project_knows_the_other_files_and_the_libraries() {
    let dir = tempdir().unwrap();
    let files = [
        ("geo/math.toml", "[package]\nname = \"geo\"\n"),
        ("geo/a.math", "// Twice a number.\ndouble R = 2 * a\n"),
        (
            "app/math.toml",
            "[package]\nname = \"app\"\n\n[dependencies]\ngeo = { path = \"../geo\" }\n",
        ),
        ("app/a.math", "half R = a / 2\n"),
        ("app/b.math", "main {\n    print(half(double(3)))\n}\n"),
    ];
    for (path, text) in files {
        let path = dir.path().join(path);
        create_dir_all(path.parent().unwrap()).unwrap();
        write(path, text).unwrap();
    }
    let mut editor = Editor::start();
    let b = address(&dir.path().join("app/b.math"));
    let file = TextDocumentIdentifier::new(b.clone());
    let text = files[4].1;
    open(&mut editor, &b, text);
    // `half` is of the other source file and `double` of the library.
    assert!(editor.problems().diagnostics.is_empty());
    let at = |character| TextDocumentPositionParams::new(file.clone(), Position::new(1, character));

    assert_eq!(hover(&mut editor, &at(11)), "```math\nhalf R -> R\n```");
    let (other, name) = target(&mut editor, &at(11));
    assert_eq!(name, "half");
    assert_eq!(other, address(&dir.path().join("app/a.math")));

    assert_eq!(hover(&mut editor, &at(16)), "```math\ndouble R -> R\n```");
    let (header, name) = target(&mut editor, &at(16));
    assert_eq!(name, "double");
    let header_path = Url::parse(header.as_str()).unwrap().to_file_path().unwrap();
    // The header of the library is a copy an editor can open and not
    // change, in the folder of what the compiler keeps.
    assert_eq!(header_path.file_name().unwrap(), "geo.math");
    assert!(header_path.starts_with(editor.cache.path().join("math").join("headers")));
    assert!(metadata(&header_path).unwrap().permissions().readonly());
    assert!(
        read_to_string(&header_path)
            .unwrap()
            .contains("double R -> R = 2 * a")
    );

    // A mistake in the other file shows on the first line, with its place.
    write(dir.path().join("app/a.math"), "half R = nope\n").unwrap();
    retype(&mut editor, &b, 2, text);
    let problems = editor.problems();
    let [problem] = problems.diagnostics.as_slice() else {
        panic!("1 problem was due: {:?}", problems.diagnostics);
    };
    assert!(
        problem
            .message
            .ends_with("app/a.math:1:10: unknown name `nope`"),
        "{}",
        problem.message
    );
    assert_eq!(problem.range.start, Position::new(0, 0));

    // The text an editor has of a file counts, not the one on the disk.
    let a = address(&dir.path().join("app/a.math"));
    open(&mut editor, &a, "half R = a / 2\n");
    assert!(editor.problems().diagnostics.is_empty());
    retype(&mut editor, &b, 3, text);
    assert!(editor.problems().diagnostics.is_empty());

    // A mistake in the file itself shows at its own place.
    retype(
        &mut editor,
        &b,
        4,
        "main {\n    print(half(tripple(3)))\n}\n",
    );
    let problems = editor.problems();
    let [problem] = problems.diagnostics.as_slice() else {
        panic!("1 problem was due: {:?}", problems.diagnostics);
    };
    assert_eq!(problem.message, "unknown function `tripple`");
    assert_eq!(problem.range.start, Position::new(1, 15));
    editor.end();
}

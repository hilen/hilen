//! The C of an open file, which an editor shows next to it, see C mode.

use std::{path::Path, str::FromStr};

use lsp_types::{
    DidOpenTextDocumentParams, GotoDefinitionParams, GotoDefinitionResponse, Location, Position,
    SemanticTokensParams, SemanticTokensResult, TextDocumentIdentifier, TextDocumentItem,
    TextDocumentPositionParams, Uri,
    notification::DidOpenTextDocument,
    request::{GotoDefinition, Request, SemanticTokensFullRequest},
};
use serde::{Deserialize, Serialize};
use tempfile::tempdir;
use url::Url;

use super::Editor;

/// The request `math/c` of the server of Math.
enum CCode {}

impl Request for CCode {
    type Params = CParams;
    type Result = CResult;
    const METHOD: &'static str = "math/c";
}

#[derive(Deserialize, Serialize)]
struct CParams {
    uri: Uri,
}

#[derive(Debug, Deserialize, Serialize)]
struct CResult {
    uri: Uri,
    text: String,
    starts: Vec<(u32, u32)>,
    problem: Option<Problem>,
}

#[derive(Debug, Deserialize, Serialize, PartialEq, Eq)]
struct Problem {
    file: Option<String>,
    line: u32,
}

const SOURCE: &str = "main {\n    word = \"labas\"\n    print(word)\n}\n";

fn address(path: &Path) -> Uri {
    Uri::from_str(Url::from_file_path(path).unwrap().as_str()).unwrap()
}

fn open(editor: &mut Editor, uri: &Uri, text: &str) {
    editor.tell::<DidOpenTextDocument>(DidOpenTextDocumentParams {
        text_document: TextDocumentItem::new(uri.clone(), "math".to_string(), 1, text.to_string()),
    });
}

/// A number constant is a line of the C. The head of the C and its `main`
/// stand for no line of the file, and a struct for no line of the C.
#[test]
fn a_constant_is_a_line_of_the_c_and_the_head_of_the_c_has_no_source() {
    let dir = tempdir().unwrap();
    let mut editor = Editor::start();
    let file = address(&dir.path().join("main.math"));
    let source =
        "TAU = 2 * PI\nHALF: R = 0.5\n\nPoint {\n    x: R\n}\n\nmain {\n    print(TAU + HALF)\n}\n";
    open(&mut editor, &file, source);
    assert!(editor.problems().diagnostics.is_empty());
    let c = editor.ask::<CCode>(CParams { uri: file });
    let lines: Vec<&str> = c.text.lines().collect();
    let at = |start: u32| lines[usize::try_from(start).unwrap()];
    assert!(
        c.text.contains("math_print_real_line(TAU + HALF);"),
        "{}",
        c.text
    );
    // 2 starts on line 0 of the file: the head of the C, then the C of TAU.
    assert_eq!(c.starts[0], (0, 0));
    let (line, start) = c.starts[1];
    assert_eq!(line, 0, "{:?}", c.starts);
    assert_eq!(
        at(start),
        "static constexpr double TAU = 2.0 * 3.141592653589793;"
    );
    // The lines of Point, from 0 lines 3 to 6, have no C.
    let struct_at = c.starts.iter().position(|start| start.0 == 3);
    let struct_at = struct_at.unwrap_or_else(|| panic!("{:?}", c.starts));
    assert_eq!(c.starts[struct_at + 1].0, 7, "{:?}", c.starts);
    assert_eq!(c.starts[struct_at].1, c.starts[struct_at + 1].1);
    assert!(at(c.starts[struct_at + 1].1).contains("math_main() {"));
    // The `main` of C starts behind the last line of the file.
    let (line, start) = c.starts[c.starts.len() - 1];
    assert_eq!(usize::try_from(line).unwrap(), source.split('\n').count());
    assert!(at(start).starts_with("int main("), "{}", at(start));
}

/// Only a function value that keeps copies of names around it has a struct
/// of them.
#[test]
fn a_function_value_with_no_copies_has_no_struct_of_them() {
    let dir = tempdir().unwrap();
    let mut editor = Editor::start();
    let file = address(&dir.path().join("main.math"));
    let source = "main {\n    half: R -> R = a / 2\n    print(half(5))\n    step = 10\n    add: R -> R = a + step\n    print(add(1))\n}\n";
    open(&mut editor, &file, source);
    assert!(editor.problems().diagnostics.is_empty());
    let c = editor.ask::<CCode>(CParams { uri: file });
    assert_eq!(c.text.matches("_copies;").count(), 1, "{}", c.text);
    assert!(c.text.contains("    double step;\n}"), "{}", c.text);
}

/// A function written in place has the name it is given to in the C, and
/// one with no name its function and its line.
#[test]
fn a_function_value_is_named_by_its_name_or_its_line() {
    let dir = tempdir().unwrap();
    let mut editor = Editor::start();
    let file = address(&dir.path().join("main.math"));
    let source = "twice(f: R -> R, x: R) = f(f(x))\n\nmain {\n    half: R -> R = a / 2\n    print(twice(a + 1, 3))\n    print(half(5))\n}\n";
    open(&mut editor, &file, source);
    assert!(editor.problems().diagnostics.is_empty());
    let c = editor.ask::<CCode>(CParams { uri: file });
    assert!(
        c.text
            .contains("static double half(math_function *itself, double a) {"),
        "{}",
        c.text
    );
    assert!(
        c.text
            .contains("static double main_line_5(math_function *itself, double a) {"),
        "{}",
        c.text
    );
    assert!(
        c.text.contains("math_function_type half_type = {"),
        "{}",
        c.text
    );
}

#[test]
fn an_open_file_has_its_c_with_the_lines_it_became_and_its_colors() {
    let dir = tempdir().unwrap();
    let mut editor = Editor::start();
    let file = address(&dir.path().join("main.math"));
    open(&mut editor, &file, SOURCE);
    assert!(editor.problems().diagnostics.is_empty());
    let c = editor.ask::<CCode>(CParams { uri: file.clone() });
    assert!(
        c.uri.as_str().starts_with("math:c/main.c?of="),
        "{}",
        c.uri.as_str()
    );
    assert!(c.text.contains("Text_new(\"labas\", 5)"), "{}", c.text);
    assert!(c.text.contains("Text_drop(word);"), "{}", c.text);
    assert_eq!(c.problem, None);
    // Line 2 of the file, from 0 line 1, starts where `word` gets its text.
    // In front of it the local the C declares at the top of the function
    // stands for no line of the file: 2 starts on line 1.
    let lines: Vec<&str> = c.text.lines().collect();
    let on_line_1: Vec<usize> = c
        .starts
        .iter()
        .filter(|(line, _)| *line == 1)
        .map(|&(_, start)| usize::try_from(start).unwrap())
        .collect();
    assert_eq!(on_line_1.len(), 2, "{:?}", c.starts);
    assert!(
        lines[on_line_1[0]].contains("Text *word = nullptr;"),
        "{}",
        lines[on_line_1[0]]
    );
    assert!(
        lines[on_line_1[1]].contains("labas"),
        "{}",
        lines[on_line_1[1]]
    );
    // The drops at the end of a block stand on the line of its `}`.
    let (_, end) = c
        .starts
        .iter()
        .find(|(line, _)| *line == 3)
        .copied()
        .unwrap_or_else(|| panic!("{:?}", c.starts));
    let end = usize::try_from(end).unwrap();
    assert!(lines[end].contains("Text_drop(word);"), "{}", lines[end]);
    assert_eq!(editor.text_at(&c.uri), c.text);

    // The C opens like a file, with the colors of C and no problems.
    open(&mut editor, &c.uri, &c.text);
    assert!(editor.problems().diagnostics.is_empty());
    let tokens = editor
        .ask::<SemanticTokensFullRequest>(SemanticTokensParams {
            text_document: TextDocumentIdentifier::new(c.uri.clone()),
            work_done_progress_params: Default::default(),
            partial_result_params: Default::default(),
        })
        .unwrap();
    let SemanticTokensResult::Tokens(tokens) = tokens else {
        panic!("the whole list of tokens was due");
    };
    assert!(tokens.data.len() > 20, "{}", tokens.data.len());

    // A file with a problem keeps the last C that built.
    let broken = "main {\n    word = \"labas\"\n    print(nope)\n}\n";
    super::projects::retype(&mut editor, &file, 2, broken);
    assert_eq!(editor.problems().diagnostics.len(), 1);
    let again = editor.ask::<CCode>(CParams { uri: file });
    assert_eq!(again.text, c.text);
    assert_eq!(
        again.problem,
        Some(Problem {
            file: None,
            line: 2
        })
    );
    editor.end();
}

/// A file with a struct, a function and locals, whose C names each of them.
const NAMED: &str = "Point {\n    x: R\n    y: R\n}\n\nshout Text -> Text = a + \"!\"\n\nmain {\n    word = \"labas\"\n    print(shout(word))\n    p = Point { x: 1 y: 2 }\n    print(p.x)\n}\n";

/// The place of the `nth` `what` in `text`, from 0.
fn place_of(uri: &Uri, text: &str, what: &str, nth: usize) -> TextDocumentPositionParams {
    let byte = text.match_indices(what).nth(nth).map(|(at, _)| at).unwrap();
    let line = text[..byte].matches('\n').count();
    let start = text[..byte].rfind('\n').map_or(0, |at| at + 1);
    let position = Position::new(
        u32::try_from(line).unwrap(),
        u32::try_from(byte - start).unwrap(),
    );
    TextDocumentPositionParams::new(TextDocumentIdentifier::new(uri.clone()), position)
}

fn jump(editor: &mut Editor, place: &TextDocumentPositionParams) -> Location {
    let found = editor.ask::<GotoDefinition>(GotoDefinitionParams {
        text_document_position_params: place.clone(),
        work_done_progress_params: Default::default(),
        partial_result_params: Default::default(),
    });
    match found {
        Some(GotoDefinitionResponse::Scalar(location)) => location,
        other => panic!("1 place was due: {other:?}"),
    }
}

/// The line of `text` a location starts on.
fn line_at<'a>(text: &'a str, location: &Location) -> &'a str {
    let row = usize::try_from(location.range.start.line).unwrap();
    text.lines().nth(row).unwrap()
}

#[test]
fn a_name_in_the_c_jumps_and_hovers_to_its_declaration() {
    let dir = tempdir().unwrap();
    let mut editor = Editor::start();
    let file = address(&dir.path().join("main.math"));
    open(&mut editor, &file, NAMED);
    assert!(editor.problems().diagnostics.is_empty());
    let c = editor.ask::<CCode>(CParams { uri: file });
    open(&mut editor, &c.uri, &c.text);
    assert!(editor.problems().diagnostics.is_empty());

    // The call of `shout` in `math_main` jumps to the code of `shout`.
    let call = c.text.find("math_main() {").unwrap();
    let nth = c
        .text
        .match_indices("shout(")
        .filter(|(at, _)| *at < call)
        .count();
    let place = place_of(&c.uri, &c.text, "shout(", nth);
    let found = jump(&mut editor, &place);
    assert_eq!(found.uri, c.uri);
    assert!(
        line_at(&c.text, &found).ends_with(") {"),
        "{}",
        line_at(&c.text, &found)
    );
    assert!(
        line_at(&c.text, &found).contains("shout("),
        "{}",
        line_at(&c.text, &found)
    );

    // A use of the local `word` jumps to its line and hovers its type.
    let place = place_of(
        &c.uri,
        &c.text,
        "word",
        c.text.match_indices("word").count() - 1,
    );
    let found = jump(&mut editor, &place);
    assert_eq!(line_at(&c.text, &found).trim(), "Text *word = nullptr;");
    assert!(super::hover(&mut editor, &place).contains("Text *word"));

    // `Point` hovers its fields, and a function of the standard library
    // jumps to its body in the C of the standard library, which the server
    // gives under its own address.
    let place = place_of(&c.uri, &c.text, "Point p", 0);
    let shown = super::hover(&mut editor, &place);
    assert!(
        shown.contains("double x;") && shown.contains("double y;"),
        "{shown}"
    );
    let place = place_of(&c.uri, &c.text, "Text_new", 0);
    let found = jump(&mut editor, &place);
    assert_eq!(found.uri.as_str(), "math:std/text.c");
    let code = editor.text_at(&found.uri);
    let line = line_at(&code, &found);
    assert!(line.contains("Text_new(") && line.ends_with('{'), "{line}");
    let shown = super::hover(&mut editor, &place);
    assert!(shown.contains("Text *Text_new("), "{shown}");
    editor.end();
}

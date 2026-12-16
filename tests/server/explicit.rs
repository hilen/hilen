//! The explicit code of an open file, which an editor shows next to it.

use std::{
    fs::{create_dir_all, write},
    path::Path,
    str::FromStr,
};

use lsp_types::{
    DidOpenTextDocumentParams, Position, TextDocumentIdentifier, TextDocumentItem,
    TextDocumentPositionParams, Uri, notification::DidOpenTextDocument, request::Request,
};
use serde::{Deserialize, Serialize};
use tempfile::tempdir;
use url::Url;

use super::{Editor, hover};

/// The request `hilen/explicit` of the server of Hilen.
enum Explicit {}

impl Request for Explicit {
    type Params = ExplicitParams;
    type Result = ExplicitResult;
    const METHOD: &'static str = "hilen/explicit";
}

#[derive(Deserialize, Serialize)]
struct ExplicitParams {
    uri: Uri,
}

#[derive(Debug, Deserialize, Serialize)]
struct ExplicitResult {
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

const SOURCE: &str = "double F64 = 2 * a\n\nmain {\n    x = double(4)\n    print(x)\n}\n";

const WRITTEN: &str = "fn double(a: F64) -> F64 {\n    return 2.0 * a\n}\n\nfn main() -> Void {\n    let x: F64 = double(4.0)\n    print(x)\n}\n";

fn address(path: &Path) -> Uri {
    Uri::from_str(Url::from_file_path(path).unwrap().as_str()).unwrap()
}

fn open(editor: &mut Editor, uri: &Uri, text: &str) {
    editor.tell::<DidOpenTextDocument>(DidOpenTextDocumentParams {
        text_document: TextDocumentItem::new(uri.clone(), "hilen".to_string(), 1, text.to_string()),
    });
}

#[test]
fn an_open_file_has_its_explicit_code_with_the_lines_it_became() {
    let dir = tempdir().unwrap();
    let mut editor = Editor::start();
    let file = address(&dir.path().join("main.hl"));
    open(&mut editor, &file, SOURCE);
    assert!(editor.problems().diagnostics.is_empty());
    let explicit = editor.ask::<Explicit>(ExplicitParams { uri: file.clone() });
    assert_eq!(explicit.text, WRITTEN);
    // The 1 line of `double` became 3, each other line 1.
    assert_eq!(
        explicit.starts,
        [(0, 0), (1, 3), (2, 4), (3, 5), (4, 6), (5, 7)]
    );
    assert_eq!(explicit.problem, None);
    assert!(
        explicit
            .uri
            .as_str()
            .starts_with("hilen:explicit/main.hl?of=")
    );
    assert_eq!(editor.text_at(&explicit.uri), WRITTEN);

    // The explicit code opens like a file: a hover on its names works.
    open(&mut editor, &explicit.uri, &explicit.text);
    assert!(editor.problems().diagnostics.is_empty());
    let code = TextDocumentIdentifier::new(explicit.uri.clone());
    let at = TextDocumentPositionParams::new(code, Position::new(5, 8));
    assert_eq!(hover(&mut editor, &at), "```hilen\nx: F64\n```");

    // A file with a problem keeps the last explicit code that built.
    let broken = "double F64 = 2 * a\n\nmain {\n    x = double(4)\n    print(y)\n}\n";
    super::projects::retype(&mut editor, &file, 2, broken);
    assert_eq!(editor.problems().diagnostics.len(), 1);
    let explicit = editor.ask::<Explicit>(ExplicitParams { uri: file });
    assert_eq!(explicit.text, WRITTEN);
    assert_eq!(
        explicit.problem,
        Some(Problem {
            file: None,
            line: 4
        })
    );
    editor.end();
}

#[test]
fn blank_lines_between_comments_stay() {
    let source = "// About the file.\n\n// Runs first.\n\nmain {\n    // Says hi.\n\n    // Once.\n    print(\"hi\")\n}\n";
    let dir = tempdir().unwrap();
    let mut editor = Editor::start();
    let file = address(&dir.path().join("main.hl"));
    open(&mut editor, &file, source);
    assert!(editor.problems().diagnostics.is_empty());
    let explicit = editor.ask::<Explicit>(ExplicitParams { uri: file });
    assert_eq!(
        explicit.text,
        source.replace("main {", "fn main() -> Void {")
    );
    assert!(
        explicit.starts.iter().all(|(line, to)| line == to),
        "{:?}",
        explicit.starts
    );
    editor.end();
}

#[test]
fn a_file_of_a_project_has_its_explicit_code_and_names_the_file_with_a_problem() {
    let dir = tempdir().unwrap();
    let files = [
        ("app/hilen.toml", "[package]\nname = \"app\"\n"),
        ("app/a.hl", "half F64 = a / 2\n"),
        ("app/b.hl", "main {\n    print(half(3))\n}\n"),
    ];
    for (path, text) in files {
        let path = dir.path().join(path);
        create_dir_all(path.parent().unwrap()).unwrap();
        write(path, text).unwrap();
    }
    let mut editor = Editor::start();
    let b = address(&dir.path().join("app/b.hl"));
    open(&mut editor, &b, files[2].1);
    assert!(editor.problems().diagnostics.is_empty());
    let explicit = editor.ask::<Explicit>(ExplicitParams { uri: b.clone() });
    assert_eq!(
        explicit.text,
        "fn main() -> Void {\n    print(half(3.0))\n}\n"
    );
    assert_eq!(explicit.problem, None);
    // A mistake in the other file names that file.
    write(dir.path().join("app/a.hl"), "half F64 = nope\n").unwrap();
    super::projects::retype(&mut editor, &b, 2, files[2].1);
    editor.problems_of(2);
    let explicit = editor.ask::<Explicit>(ExplicitParams { uri: b });
    assert_eq!(
        explicit.text,
        "fn main() -> Void {\n    print(half(3.0))\n}\n"
    );
    assert_eq!(
        explicit.problem,
        Some(Problem {
            file: Some("a.hl".to_string()),
            line: 0
        })
    );
    editor.end();
}

#[test]
fn a_file_of_the_standard_library_and_an_export_have_explicit_code() {
    let mut editor = Editor::start();
    let time = Uri::from_str("hilen:std/time.hl").unwrap();
    let explicit = editor.ask::<Explicit>(ExplicitParams { uri: time });
    assert!(
        explicit
            .text
            .contains("impl Time {\n    fn +(self: Time, a: F64) -> Time {\n"),
        "{}",
        explicit.text
    );
    assert_eq!(explicit.problem, None);
    assert_eq!(editor.text_at(&explicit.uri), explicit.text);

    let dir = tempdir().unwrap();
    let files = [
        ("geo/hilen.toml", "[package]\nname = \"geo\"\n"),
        ("geo/a.hl", "double F64 = 2 * a\n"),
        (
            "app/hilen.toml",
            "[package]\nname = \"app\"\n\n[dependencies]\ngeo = { path = \"../geo\" }\n",
        ),
        ("app/main.hl", "main {\n    print(geo.double(3))\n}\n"),
        ("geo/export.hl", "double\n"),
    ];
    for (path, text) in files {
        let path = dir.path().join(path);
        create_dir_all(path.parent().unwrap()).unwrap();
        write(path, text).unwrap();
    }
    let main = address(&dir.path().join("app/main.hl"));
    open(&mut editor, &main, files[3].1);
    assert!(editor.problems().diagnostics.is_empty());
    let mut export = Url::parse("hilen:export/geo.hl").unwrap();
    export
        .query_pairs_mut()
        .append_pair("project", &dir.path().join("app").to_string_lossy());
    let export = Uri::from_str(export.as_str()).unwrap();
    let explicit = editor.ask::<Explicit>(ExplicitParams { uri: export });
    assert!(
        explicit.text.contains("fn double(a: F64) -> F64 {"),
        "{}",
        explicit.text
    );
    editor.end();
}

/// `export.hl` names what a library gives. It has the mistakes of its
/// names, and its explicit code is what the library exports, each name next
/// to its code.
#[test]
fn the_export_file_has_the_code_of_its_names() {
    let dir = tempdir().unwrap();
    let mut editor = Editor::start();
    let files = [
        ("gm/hilen.toml", "[package]\nname = \"gm\"\n"),
        ("gm/hello.hl", "hello = \"hello from gm\"\n\nsecret = 1\n"),
        ("gm/export.hl", "hello\n"),
    ];
    for (path, text) in files {
        let path = dir.path().join(path);
        create_dir_all(path.parent().unwrap()).unwrap();
        write(path, text).unwrap();
    }
    let export = address(&dir.path().join("gm/export.hl"));
    open(&mut editor, &export, files[2].1);
    let problems = editor.problems();
    assert!(
        problems.diagnostics.is_empty(),
        "{:?}",
        problems.diagnostics
    );
    let explicit = editor.ask::<Explicit>(ExplicitParams {
        uri: export.clone(),
    });
    assert_eq!(explicit.problem, None);
    assert!(
        explicit
            .text
            .starts_with("hello -> Text = \"hello from gm\"\n"),
        "{}",
        explicit.text
    );
    assert!(!explicit.text.contains("secret"), "{}", explicit.text);
    assert_eq!(explicit.starts, [(0, 0)]);
    // A name the library does not have is a mistake on its line.
    super::projects::retype(&mut editor, &export, 2, "hello\nnope\n");
    let problems = editor.problems();
    let [found] = problems.diagnostics.as_slice() else {
        panic!("{:?}", problems.diagnostics);
    };
    assert_eq!(found.range.start.line, 1);
    assert!(
        found
            .message
            .ends_with("the library `gm` has no struct, function or constant `nope`"),
        "{}",
        found.message
    );
    editor.end();
}

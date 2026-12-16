//! A file of a project: the other source files, the libraries, and the
//! problems, the uses and the renames that go over more than 1 file.

use std::{
    fs::{create_dir_all, write},
    path::Path,
    process::Command,
    str::FromStr,
};

use lsp_types::{
    DidChangeTextDocumentParams, DidCloseTextDocumentParams, DidOpenTextDocumentParams,
    GotoDefinitionParams, GotoDefinitionResponse, Location, Position, Range, ReferenceContext,
    ReferenceParams, TextDocumentContentChangeEvent, TextDocumentIdentifier, TextDocumentItem,
    TextDocumentPositionParams, Uri, VersionedTextDocumentIdentifier,
    notification::{DidChangeTextDocument, DidCloseTextDocument, DidOpenTextDocument},
    request::{GotoDefinition, References, Rename},
};
use tempfile::{TempDir, tempdir};
use url::Url;

use super::{Editor, hover, lenses::lenses, rename, target};

/// The address of a file.
fn address(path: &Path) -> Uri {
    Uri::from_str(Url::from_file_path(path).unwrap().as_str()).unwrap()
}

/// The address the server gives the export of the library `name` of the
/// project in `folder`.
fn export_address(folder: &Path, name: &str) -> Uri {
    let mut url = Url::parse(&format!("math:export/{name}.math")).unwrap();
    url.query_pairs_mut()
        .append_pair("project", &folder.to_string_lossy());
    Uri::from_str(url.as_str()).unwrap()
}

fn open(editor: &mut Editor, uri: &Uri, text: &str) {
    editor.tell::<DidOpenTextDocument>(DidOpenTextDocumentParams {
        text_document: TextDocumentItem::new(uri.clone(), "math".to_string(), 1, text.to_string()),
    });
}

/// Sends the whole text of a file as its new text.
pub fn retype(editor: &mut Editor, uri: &Uri, version: i32, text: &str) {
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
        ("geo/export.math", "double\n"),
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

    assert_eq!(
        hover(&mut editor, &at(11)),
        "```math\nfn half(a: R) -> R\n```"
    );
    let (other, name) = target(&mut editor, &at(11));
    assert_eq!(name, "half");
    assert_eq!(other, address(&dir.path().join("app/a.math")));

    assert_eq!(
        hover(&mut editor, &at(16)),
        "```math\nfn double(a: R) -> R\n```"
    );
    let (source, name) = target(&mut editor, &at(16));
    assert_eq!(name, "double");
    // A library the project uses from the folder of its project leads to
    // its source.
    assert_eq!(source, address(&dir.path().join("geo/a.math")));
    // What it exports is a text the server gives, under an address that
    // names the library and the project.
    let export = export_address(&dir.path().join("app"), "geo");
    assert!(editor.text_at(&export).contains("double R -> R = 2 * a"));

    // A mistake in the other file shows in that file, at its place, also
    // when the file is not open. The file that was edited has none.
    let a = address(&dir.path().join("app/a.math"));
    let wrong = "half R = nope\n";
    let nope = Range::new(Position::new(0, 9), Position::new(0, 13));
    write(dir.path().join("app/a.math"), wrong).unwrap();
    retype(&mut editor, &b, 2, text);
    let [own, other] = editor.problems_of(2).try_into().unwrap();
    assert_eq!((&own.uri, own.version), (&b, Some(2)));
    assert!(own.diagnostics.is_empty(), "{:?}", own.diagnostics);
    assert_eq!((&other.uri, other.version), (&a, None));
    let [problem] = other.diagnostics.as_slice() else {
        panic!("1 problem was due: {:?}", other.diagnostics);
    };
    assert_eq!(problem.message, "unknown name `nope`");
    assert_eq!(problem.range, nope);

    // The text an editor has of a file counts, not the one on the disk.
    // The file that changed comes first.
    open(&mut editor, &a, "half R = a / 2\n");
    let [first, second] = editor.problems_of(2).try_into().unwrap();
    assert_eq!((&first.uri, &second.uri), (&a, &b));
    assert!(first.diagnostics.is_empty() && second.diagnostics.is_empty());
    retype(&mut editor, &b, 3, text);
    for problems in editor.problems_of(2) {
        assert!(problems.diagnostics.is_empty());
    }

    // A mistake in the file itself shows at its own place.
    retype(
        &mut editor,
        &b,
        4,
        "main {\n    print(half(tripple(3)))\n}\n",
    );
    let [own, other] = editor.problems_of(2).try_into().unwrap();
    let [problem] = own.diagnostics.as_slice() else {
        panic!("1 problem was due: {:?}", own.diagnostics);
    };
    assert_eq!(problem.message, "unknown function `tripple`");
    assert_eq!(problem.range.start, Position::new(1, 15));
    assert_eq!(other.uri, a);
    assert!(other.diagnostics.is_empty());
    retype(&mut editor, &b, 5, text);
    for problems in editor.problems_of(2) {
        assert!(problems.diagnostics.is_empty());
    }

    // A mistake typed into the other open file shows there, and the file
    // that has none gets its problems again.
    retype(&mut editor, &a, 2, wrong);
    let [first, second] = editor.problems_of(2).try_into().unwrap();
    assert_eq!((&first.uri, first.version), (&a, Some(2)));
    assert_eq!(first.diagnostics.len(), 1);
    assert_eq!(first.diagnostics[0].range, nope);
    assert_eq!(second.uri, b);
    assert!(second.diagnostics.is_empty());

    // A closed file counts as the disk has it, and the disk has the
    // mistake too. So it leaves the list, the project is checked again,
    // and the mistake shows in the file that is not open now.
    editor.tell::<DidCloseTextDocument>(DidCloseTextDocumentParams {
        text_document: TextDocumentIdentifier::new(a.clone()),
    });
    let [closed, own, other] = editor.problems_of(3).try_into().unwrap();
    assert_eq!(closed.uri, a);
    assert!(closed.diagnostics.is_empty());
    assert_eq!(own.uri, b);
    assert!(own.diagnostics.is_empty());
    assert_eq!(other.uri, a);
    assert_eq!(other.diagnostics.len(), 1);

    // With the mistake gone from the disk it leaves the file that is not
    // open.
    write(dir.path().join("app/a.math"), "half R = a / 2\n").unwrap();
    retype(&mut editor, &b, 6, text);
    let [own, other] = editor.problems_of(2).try_into().unwrap();
    assert_eq!(own.uri, b);
    assert_eq!(other.uri, a);
    assert!(own.diagnostics.is_empty() && other.diagnostics.is_empty());
    editor.end();
}

/// Writes the files of a test, each by its path from the folder.
fn write_files(dir: &TempDir, files: &[(&str, &str)]) {
    for (path, text) in files {
        let path = dir.path().join(path);
        create_dir_all(path.parent().unwrap()).unwrap();
        write(path, text).unwrap();
    }
}

const ONE: &str = "main {\n    print(1)\n}\n";

#[test]
fn a_mistake_about_a_library_shows_in_the_project_file() {
    let dir = tempdir().unwrap();
    let by_file =
        "[package]\nname = \"app\"\n\n[dependencies]\ngeo = { lib = \"../geo/geo.mathlib\" }\n";
    write_files(&dir, &[("app/math.toml", by_file), ("app/b.math", ONE)]);
    let mut editor = Editor::start();
    let b = address(&dir.path().join("app/b.math"));
    let project = address(&dir.path().join("app/math.toml"));

    // The library file is not there. The mistake stands on the name of
    // the library in the project file, and the source file has none.
    open(&mut editor, &b, ONE);
    let [own, other] = editor.problems_of(2).try_into().unwrap();
    assert_eq!(own.uri, b);
    assert!(own.diagnostics.is_empty(), "{:?}", own.diagnostics);
    assert_eq!(other.uri, project);
    let [problem] = other.diagnostics.as_slice() else {
        panic!("1 problem was due: {:?}", other.diagnostics);
    };
    assert!(
        problem.message.contains("geo.mathlib"),
        "{}",
        problem.message
    );
    let name = Range::new(Position::new(4, 0), Position::new(4, 3));
    assert_eq!(problem.range, name);

    // A project file that does not read has its mistake where it is.
    let broken = "[package]\nname = \"app\"\n\n[dependencies]\ngeo = \n";
    write(dir.path().join("app/math.toml"), broken).unwrap();
    retype(&mut editor, &b, 2, ONE);
    let [own, other] = editor.problems_of(2).try_into().unwrap();
    assert!(own.diagnostics.is_empty(), "{:?}", own.diagnostics);
    assert_eq!(other.uri, project);
    let [problem] = other.diagnostics.as_slice() else {
        panic!("1 problem was due: {:?}", other.diagnostics);
    };
    assert_eq!(problem.range.start.line, 4, "{}", problem.message);

    // With the project file right again its mistake goes away.
    write(
        dir.path().join("app/math.toml"),
        "[package]\nname = \"app\"\n",
    )
    .unwrap();
    retype(&mut editor, &b, 3, ONE);
    let [own, other] = editor.problems_of(2).try_into().unwrap();
    assert_eq!((&own.uri, &other.uri), (&b, &project));
    assert!(own.diagnostics.is_empty() && other.diagnostics.is_empty());
    editor.end();
}

/// A library that comes as a library file has no source to lead to, so
/// its function leads to what it exports.
#[test]
fn a_function_of_a_library_file_leads_to_what_it_exports() {
    let dir = tempdir().unwrap();
    let files = [
        ("geo/math.toml", "[package]\nname = \"geo\"\n"),
        ("geo/a.math", "double R = 2 * a\n"),
        ("geo/export.math", "double\n"),
        (
            "app/math.toml",
            "[package]\nname = \"app\"\n\n[dependencies]\ngeo = { lib = \"../geo/geo.mathlib\" }\n",
        ),
        ("app/main.math", "main {\n    print(double(3))\n}\n"),
    ];
    for (path, text) in files {
        let path = dir.path().join(path);
        create_dir_all(path.parent().unwrap()).unwrap();
        write(path, text).unwrap();
    }
    let built = Command::new(env!("CARGO_BIN_EXE_math"))
        .arg("geo")
        .current_dir(dir.path())
        .env("XDG_CACHE_HOME", dir.path().join(".cache"))
        .output()
        .unwrap();
    assert!(
        built.status.success(),
        "{}",
        String::from_utf8_lossy(&built.stderr)
    );
    let mut editor = Editor::start();
    let main = address(&dir.path().join("app/main.math"));
    open(&mut editor, &main, files[4].1);
    assert!(editor.problems().diagnostics.is_empty());
    let file = TextDocumentIdentifier::new(main);
    let at = TextDocumentPositionParams::new(file, Position::new(1, 11));
    let (export, name) = target(&mut editor, &at);
    assert_eq!(name, "double");
    assert_eq!(export, export_address(&dir.path().join("app"), "geo"));
    editor.end();
}

#[test]
fn a_name_with_its_library_in_front_leads_to_the_library() {
    let dir = tempdir().unwrap();
    let text = "main {\n    print(geo.double(3))\n}\n";
    let files = [
        ("geo/math.toml", "[package]\nname = \"geo\"\n"),
        ("geo/a.math", "// Twice a number.\ndouble R = 2 * a\n"),
        (
            "app/math.toml",
            "[package]\nname = \"app\"\n\n[dependencies]\ngeo = { path = \"../geo\" }\n",
        ),
        ("app/b.math", text),
        ("geo/export.math", "double\n"),
    ];
    write_files(&dir, &files);
    let mut editor = Editor::start();
    let b = address(&dir.path().join("app/b.math"));
    let file = TextDocumentIdentifier::new(b.clone());
    open(&mut editor, &b, text);
    assert!(editor.problems().diagnostics.is_empty());
    let at = |character| TextDocumentPositionParams::new(file.clone(), Position::new(1, character));

    // The name behind the dot is the one of the library.
    assert_eq!(
        hover(&mut editor, &at(15)),
        "```math\nfn double(a: R) -> R\n```"
    );
    let (export, name) = target(&mut editor, &at(15));
    assert_eq!(name, "double");
    assert_eq!(export, export_address(&dir.path().join("app"), "geo"));

    // The library itself shows the line of the project file that names
    // it, and leads to the top of its export.
    assert_eq!(
        hover(&mut editor, &at(11)),
        "```toml\ngeo = { path = \"../geo\" }\n```"
    );
    let defined = editor.ask::<GotoDefinition>(GotoDefinitionParams {
        text_document_position_params: at(11),
        work_done_progress_params: Default::default(),
        partial_result_params: Default::default(),
    });
    let top = Range::new(Position::new(0, 0), Position::new(0, 0));
    assert_eq!(
        defined,
        Some(GotoDefinitionResponse::Scalar(Location::new(export, top)))
    );
    editor.end();
}

#[test]
fn a_rename_changes_every_file_of_the_project() {
    let dir = tempdir().unwrap();
    let text = "main {\n    print(half(4))\n}\n";
    let files = [
        ("app/math.toml", "[package]\nname = \"app\"\n"),
        ("app/a.math", "half R = a / 2\n"),
        ("app/b.math", text),
        ("app/c.math", "quarter R = half(half(a))\n"),
    ];
    write_files(&dir, &files);
    let mut editor = Editor::start();
    let [a, b, c] =
        ["a", "b", "c"].map(|name| address(&dir.path().join(format!("app/{name}.math"))));
    open(&mut editor, &b, text);
    assert!(editor.problems().diagnostics.is_empty());
    // The call of `half` in `main`. The other 2 files are not open.
    let call = TextDocumentPositionParams::new(
        TextDocumentIdentifier::new(b.clone()),
        Position::new(1, 11),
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
    let places: Vec<_> = uses
        .iter()
        .map(|location| (&location.uri, location.range.start))
        .collect();
    assert_eq!(
        places,
        [
            (&b, Position::new(1, 10)),
            (&a, Position::new(0, 0)),
            (&c, Position::new(0, 12)),
            (&c, Position::new(0, 17)),
        ]
    );

    let edit = editor.ask::<Rename>(rename(&call, "halve")).unwrap();
    assert_eq!(edit.changes.as_ref().unwrap().len(), 3);
    let starts = |uri: &Uri| -> Vec<Position> {
        let edits = &edit.changes.as_ref().unwrap()[uri];
        assert!(edits.iter().all(|edit| edit.new_text == "halve"));
        edits.iter().map(|edit| edit.range.start).collect()
    };
    assert_eq!(starts(&b), [Position::new(1, 10)]);
    assert_eq!(starts(&a), [Position::new(0, 0)]);
    assert_eq!(starts(&c), [Position::new(0, 12), Position::new(0, 17)]);
    editor.end();
}

#[test]
fn an_open_export_is_read_again_when_its_library_changes() {
    let dir = tempdir().unwrap();
    let text = "main {\n    print(geo.double(3))\n}\n";
    let files = [
        ("geo/math.toml", "[package]\nname = \"geo\"\n"),
        ("geo/a.math", "double R = 2 * a\n\norigin -> R = 0\n"),
        (
            "app/math.toml",
            "[package]\nname = \"app\"\n\n[dependencies]\ngeo = { path = \"../geo\" }\n",
        ),
        ("app/b.math", text),
        ("geo/export.math", "double\norigin\n"),
    ];
    write_files(&dir, &files);
    let export = export_address(&dir.path().join("app"), "geo");

    // Right after the start the server knows no export yet, it looks at
    // the project for it.
    let mut editor = Editor::start();
    let first = editor.text_at(&export);
    assert!(first.contains("double R -> R = 2 * a"), "{first}");
    open(&mut editor, &export, &first);
    assert!(editor.problems().diagnostics.is_empty());
    // `origin` of the export takes no value, and still nothing in a
    // export runs.
    assert!(first.contains("origin -> R = 0"), "{first}");
    assert!(lenses(&mut editor, &TextDocumentIdentifier::new(export.clone())).is_empty());

    let b = address(&dir.path().join("app/b.math"));
    open(&mut editor, &b, text);
    assert!(editor.problems().diagnostics.is_empty());

    // The library changes, and the next check of the project reads its
    // new export. The editor shows the old text, so the server asks it to
    // read the export again.
    write(
        dir.path().join("geo/a.math"),
        "double R = 3 * a\n\norigin -> R = 0\n",
    )
    .unwrap();
    retype(&mut editor, &b, 2, text);
    assert!(editor.problems().diagnostics.is_empty());
    assert_eq!(editor.refreshed(), export);
    let second = editor.text_at(&export);
    assert!(second.contains("double R -> R = 3 * a"), "{second}");

    // A check that reads the same export again asks nothing.
    retype(&mut editor, &export, 2, &second);
    assert!(editor.problems().diagnostics.is_empty());
    retype(&mut editor, &b, 3, text);
    assert!(editor.problems().diagnostics.is_empty());
    editor.end();
}

#[test]
fn script_in_a_subfolder_sees_shared_code() {
    let dir = tempdir().unwrap();
    write_files(
        &dir,
        &[
            ("math.toml", "[package]\nname = \"tools\"\n"),
            ("shared.math", "half R = a / 2\n"),
            ("other.math", "#!/usr/bin/env math\nmain { print(0) }\n"),
        ],
    );
    let mut editor = Editor::start();
    let uri = address(&dir.path().join("bin/first"));
    open(
        &mut editor,
        &uri,
        "#!/usr/bin/env math\nmain { print(half(2)) }\n",
    );
    let result = editor.problems();
    assert_eq!(result.uri, uri);
    assert!(result.diagnostics.is_empty(), "{result:?}");
    retype(
        &mut editor,
        &uri,
        2,
        "#!/usr/bin/env math\nmain { print(nope) }\n",
    );
    let result = editor.problems();
    assert_eq!(result.diagnostics[0].range.start.line, 1);
}

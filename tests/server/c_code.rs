//! The C of an open file, which an editor shows next to it, see C mode.

use std::{
    fs::{copy, create_dir_all, read_dir, read_to_string, write},
    path::Path,
    str::FromStr,
};

use lsp_types::{
    DidOpenTextDocumentParams, TextDocumentItem, Uri, notification::DidOpenTextDocument,
    request::Request,
};
use serde::{Deserialize, Serialize};
use tempfile::tempdir;
use url::Url;

use super::Editor;

/// The request `hilen/c` of the server of Hilen.
enum CCode {}

impl Request for CCode {
    type Params = CParams;
    type Result = CResult;
    const METHOD: &'static str = "hilen/c";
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

const SOURCE: &str = "main {\n    word = \"hello\"\n    word += \"!\"\n    print(word)\n}\n";

fn address(path: &Path) -> Uri {
    Uri::from_str(Url::from_file_path(path).unwrap().as_str()).unwrap()
}

fn open(editor: &mut Editor, uri: &Uri, text: &str) {
    editor.tell::<DidOpenTextDocument>(DidOpenTextDocumentParams {
        text_document: TextDocumentItem::new(uri.clone(), "hilen".to_string(), 1, text.to_string()),
    });
}

/// A struct that no code uses and a number constant are lines of the C.
/// The head of the C and its `main` stand for no line of the file. The C
/// has every struct first, so the struct goes first in the file too.
#[test]
fn a_constant_is_a_line_of_the_c_and_the_head_of_the_c_has_no_source() {
    let dir = tempdir().unwrap();
    let mut editor = Editor::start();
    let file = address(&dir.path().join("main.hl"));
    let source = "Point {\n    x: F64\n}\n\nTAU = 2 * PI\nHALF: F64 = 0.5\n\nmain {\n    print(TAU + HALF)\n}\n";
    open(&mut editor, &file, source);
    assert!(editor.problems().diagnostics.is_empty());
    let c = editor.ask::<CCode>(CParams { uri: file });
    let lines: Vec<&str> = c.text.lines().collect();
    let at = |start: u32| lines[usize::try_from(start).unwrap()];
    assert!(
        c.text.contains("hilen_print_double_line(TAU + HALF);"),
        "{}",
        c.text
    );
    // 2 starts on line 0 of the file: the head of the C, then the C of Point.
    assert_eq!(c.starts[0], (0, 0));
    let (line, start) = c.starts[1];
    assert_eq!(line, 0, "{:?}", c.starts);
    assert_eq!(at(start), "typedef struct Point {");
    let tau = c.starts.iter().find(|start| start.0 == 4);
    let (_, start) = *tau.unwrap_or_else(|| panic!("{:?}", c.starts));
    assert_eq!(
        at(start),
        "static constexpr double TAU = 2.0 * 3.141592653589793;"
    );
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
    let file = address(&dir.path().join("main.hl"));
    let source = "main {\n    half: F64 -> F64 = a / 2\n    print(half(5))\n    step = 10\n    add: F64 -> F64 = a + step\n    print(add(1))\n}\n";
    open(&mut editor, &file, source);
    assert!(editor.problems().diagnostics.is_empty());
    let c = editor.ask::<CCode>(CParams { uri: file });
    assert!(c.text.contains("double half(double a)"), "{}", c.text);
    assert!(c.text.contains("hilen_closure_type add_type"), "{}", c.text);
    assert!(!c.text.contains("half_type"), "{}", c.text);
    assert!(
        c.text.contains(".function = (void (*)(void))half"),
        "{}",
        c.text
    );
    assert!(c.text.contains("(*fn_F64_to_F64)(double)"), "{}", c.text);
    assert!(
        c.text
            .contains("(*closure_fn_F64_to_F64)(hilen_closure *, double)"),
        "{}",
        c.text
    );
    assert_eq!(
        c.text.matches("hilen_closure_new(").count(),
        1,
        "{}",
        c.text
    );
    assert_eq!(c.text.matches("_copies;").count(), 1, "{}", c.text);
    assert!(c.text.contains("    double step;\n}"), "{}", c.text);
}

/// A function written in place has the name it is given to in the C, and
/// one with no name its function and its line.
#[test]
fn a_function_value_is_named_by_its_name_or_its_line() {
    let dir = tempdir().unwrap();
    let mut editor = Editor::start();
    let file = address(&dir.path().join("main.hl"));
    let source = "twice(f: F64 -> F64, x: F64) = f(f(x))\n\nmain {\n    half: F64 -> F64 = a / 2\n    print(twice(a + 1, 3))\n    print(half(5))\n}\n";
    open(&mut editor, &file, source);
    assert!(editor.problems().diagnostics.is_empty());
    let c = editor.ask::<CCode>(CParams { uri: file });
    assert!(
        c.text.contains("static double half(double a)"),
        "{}",
        c.text
    );
    assert!(c.text.contains("main_line_5(double a)"), "{}", c.text);
    assert!(c.text.contains("return f(f(x));"), "{}", c.text);
    assert!(!c.text.contains("hilen_closure"), "{}", c.text);
}

#[test]
fn a_named_function_passes_its_address_without_a_wrapper() {
    let dir = tempdir().unwrap();
    let mut editor = Editor::start();
    let file = address(&dir.path().join("main.hl"));
    let source = "triple F64 = a * 3

apply(f: F64 -> F64, x: F64) = f(x)

main {
    print(apply(triple, 4))
}
";
    open(&mut editor, &file, source);
    assert!(editor.problems().diagnostics.is_empty());
    let c = editor.ask::<CCode>(CParams { uri: file });
    assert!(
        c.text.contains("typedef double (*fn_F64_to_F64)(double);"),
        "{}",
        c.text
    );
    assert!(c.text.contains("apply(triple, 4.0)"), "{}", c.text);
    assert!(!c.text.contains("hilen_closure"), "{}", c.text);
}

/// An entry of the `compile_commands.json` of the C of the standard library.
#[derive(Deserialize)]
struct Command {
    file: String,
    arguments: Vec<String>,
}

#[test]
fn an_open_file_has_its_c_as_a_file_with_the_lines_it_became() {
    let dir = tempdir().unwrap();
    let mut editor = Editor::start();
    let file = address(&dir.path().join("main.hl"));
    open(&mut editor, &file, SOURCE);
    assert!(editor.problems().diagnostics.is_empty());
    let c = editor.ask::<CCode>(CParams { uri: file.clone() });
    assert!(
        c.text.contains("word = (Text){{\"hello\", 5}, 0};"),
        "{}",
        c.text
    );
    assert!(c.text.contains("Text_drop(word);"), "{}", c.text);
    assert_eq!(c.problem, None);
    // Line 2 of the file, from 0 line 1, is 1 line of C: the declaration
    // of `word` with its first value.
    let lines: Vec<&str> = c.text.lines().collect();
    let on_line_1: Vec<usize> = c
        .starts
        .iter()
        .filter(|(line, _)| *line == 1)
        .map(|&(_, start)| usize::try_from(start).unwrap())
        .collect();
    assert_eq!(on_line_1.len(), 1, "{:?}", c.starts);
    assert!(
        lines[on_line_1[0]].contains("Text word = (Text){{\"hello\", 5}, 0};"),
        "{}",
        lines[on_line_1[0]]
    );
    // The drops at the end of a block stand on the line of its `}`.
    let (_, end) = c
        .starts
        .iter()
        .find(|(line, _)| *line == 4)
        .copied()
        .unwrap_or_else(|| panic!("{:?}", c.starts));
    let end = usize::try_from(end).unwrap();
    assert!(lines[end].contains("Text_drop(word);"), "{}", lines[end]);

    // A server of C reads the C as a file, below the C of the standard
    // library, whose list gives every C there its flags.
    let path = Url::parse(c.uri.as_str()).unwrap().to_file_path().unwrap();
    assert_eq!(path.file_name().unwrap(), "main.c");
    assert_eq!(read_to_string(&path).unwrap(), c.text);
    let std = path.ancestors().nth(3).unwrap();
    assert!(std.join("std/std.h").is_file(), "{}", std.display());
    assert!(c.text.starts_with("#include \"std/std.h\"\n"), "{}", c.text);
    // Each C includes only `std.h`, which clangd must not call unused.
    assert_eq!(
        read_to_string(std.join(".clangd")).unwrap(),
        "Diagnostics:\n  UnusedIncludes: None\n"
    );
    let listed = read_to_string(std.join("compile_commands.json")).unwrap();
    let commands: Vec<Command> = serde_json::from_str(&listed).unwrap();
    let text = commands
        .iter()
        .find(|command| command.file.ends_with("/text.c"))
        .unwrap_or_else(|| panic!("{listed}"));
    assert!(Path::new(&text.file).is_file(), "{}", text.file);
    assert!(text.arguments.contains(&"-std=c23".to_string()), "{listed}");
    for folder in [std.to_path_buf(), std.join("std")] {
        assert!(
            text.arguments.contains(&format!("-I{}", folder.display())),
            "{listed}"
        );
    }

    // A file with a problem keeps the last C that built.
    let broken = "main {\n    word = \"hello\"\n    word += \"!\"\n    print(nope)\n}\n";
    super::projects::retype(&mut editor, &file, 2, broken);
    assert_eq!(editor.problems().diagnostics.len(), 1);
    let again = editor.ask::<CCode>(CParams { uri: file });
    assert_eq!(again.uri, c.uri);
    assert_eq!(again.text, c.text);
    assert_eq!(read_to_string(&path).unwrap(), c.text);
    assert_eq!(
        again.problem,
        Some(Problem {
            file: None,
            line: 3
        })
    );
    editor.end();
}

/// clangd takes the same names from every folder of C of the standard
/// library it finds, so only the folder of the version of the server stays.
#[test]
fn only_the_c_of_the_standard_library_of_the_server_stays() {
    let dir = tempdir().unwrap();
    let file = address(&dir.path().join("main.hl"));
    let mut first = Editor::start();
    let old = first.cache.path().join("hilen/c/0123456789abcdef");
    create_dir_all(old.join("of")).unwrap();
    open(&mut first, &file, SOURCE);
    assert!(first.problems().diagnostics.is_empty());
    let c = first.ask::<CCode>(CParams { uri: file.clone() });
    let path = Url::parse(c.uri.as_str()).unwrap().to_file_path().unwrap();
    let std = path.ancestors().nth(3).unwrap().to_path_buf();
    assert!(std.join("std/std.h").is_file(), "{}", std.display());
    assert!(!old.exists());

    // A server that finds the folder of its version whole still removes
    // the others.
    let mut second = Editor::start();
    let all = second.cache.path().join("hilen/c");
    let whole = all.join(std.file_name().unwrap());
    for (from, to) in [
        (std.clone(), whole.clone()),
        (std.join("std"), whole.join("std")),
    ] {
        create_dir_all(&to).unwrap();
        for entry in read_dir(&from).unwrap() {
            let entry = entry.unwrap();
            if entry.path().is_file() {
                copy(entry.path(), to.join(entry.file_name())).unwrap();
            }
        }
    }
    let old = all.join("0123456789abcdef");
    create_dir_all(old.join("of")).unwrap();
    open(&mut second, &file, SOURCE);
    assert!(second.problems().diagnostics.is_empty());
    second.ask::<CCode>(CParams { uri: file });
    assert!(!old.exists());
    assert!(whole.join("std/std.h").is_file());
    assert_eq!(read_dir(&all).unwrap().count(), 1);
    first.end();
    second.end();
}

/// A file of the standard library shows the C its build compiles.
#[test]
fn a_file_of_the_standard_library_shows_its_c() {
    let mut editor = Editor::start();
    let text = Uri::from_str("hilen:std/text.hl").unwrap();
    let c = editor.ask::<CCode>(CParams { uri: text });
    assert_eq!(c.problem, None, "{}", c.text);
    assert!(c.text.contains("hilen_fn_Text_count("), "{}", c.text);
    assert!(!c.starts.is_empty(), "{}", c.text);
    editor.end();
}

/// The export of a library shows its C: the export built as the code of
/// the library, with the names the program links against.
#[test]
fn the_export_of_a_library_shows_its_c() {
    let dir = tempdir().unwrap();
    let mut editor = Editor::start();
    // A function too big to be taken into its callers, whose body the
    // export hides.
    let terms: Vec<String> = (1..=30).map(|at| format!("a * {at}")).collect();
    let shapes = format!(
        "twice F64 -> F64 = 2 * a\n\nbig F64 -> F64 = {}\n",
        terms.join(" + ")
    );
    let files = [
        ("geo/hilen.toml", "[package]\nname = \"geo\"\n"),
        ("geo/shapes.hl", &shapes),
        (
            "app/hilen.toml",
            "[package]\nname = \"app\"\n\n[dependencies]\ngeo = { path = \"../geo\" }\n",
        ),
        ("app/main.hl", "main {\n    print(geo.twice(3))\n}\n"),
        ("geo/export.hl", "twice\nbig\n"),
    ];
    for (path, text) in files {
        let path = dir.path().join(path);
        create_dir_all(path.parent().unwrap()).unwrap();
        write(path, text).unwrap();
    }
    let main = address(&dir.path().join("app/main.hl"));
    open(&mut editor, &main, files[3].1);
    assert!(editor.problems().diagnostics.is_empty());
    let program = editor.ask::<CCode>(CParams { uri: main });
    let mut export = Url::parse("hilen:export/geo.hl").unwrap();
    export
        .query_pairs_mut()
        .append_pair("project", &dir.path().join("app").to_string_lossy());
    let export = Uri::from_str(export.as_str()).unwrap();
    let c = editor.ask::<CCode>(CParams { uri: export });
    assert_eq!(c.problem, None, "{}", c.text);
    assert!(c.text.contains("2.0 * a"), "{}", c.text);
    // The program calls the function by the name the export gives it.
    let named = program
        .text
        .split(|letter: char| !(letter.is_alphanumeric() || letter == '_'))
        .find(|word| word.contains("twice"))
        .unwrap_or_else(|| panic!("{}", program.text));
    assert!(
        c.text.contains(&format!("{named}(double a) {{")),
        "{named}\n{}",
        c.text
    );
    // A body the export hides is in the library file, so its C is only
    // the head of the function.
    let lines: Vec<&str> = c.text.lines().collect();
    let big = c.starts.iter().any(|(_, at)| {
        lines
            .get(usize::try_from(*at).unwrap())
            .is_some_and(|line| line.contains("big") && line.ends_with(");"))
    });
    assert!(big, "{:?}\n{}", c.starts, c.text);
    editor.end();
}

/// `export.hl` shows the C of what the library exports, each name next
/// to its C.
#[test]
fn the_export_file_shows_the_c_of_its_names() {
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
    assert!(editor.problems().diagnostics.is_empty());
    let c = editor.ask::<CCode>(CParams { uri: export });
    assert_eq!(c.problem, None, "{}", c.text);
    assert!(!c.text.contains("secret"), "{}", c.text);
    let lines: Vec<&str> = c.text.lines().collect();
    let hello = c.starts.iter().any(|(line, at)| {
        *line == 0
            && lines
                .get(usize::try_from(*at).unwrap())
                .is_some_and(|text| text.contains("hilen_fn_gm_hello"))
    });
    assert!(hello, "{:?}\n{}", c.starts, c.text);
    editor.end();
}

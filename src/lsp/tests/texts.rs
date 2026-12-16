//! Texts as the server reads them: their type, a value in braces, the
//! methods of `std/text.hl`, and the file functions.

use super::{byte, full, index, known, labels, local, marked, symbol};
use crate::lsp::index::{Role, Symbol};

const TEXTS: &str = r#"main {
    name = "London"
    label: Text = name
    line = "{name} has {name.count} letters"
    both = name + line
    parts = line.split(" ")
    found = line.number
    notes = read_file("notes.txt")
    done = write_file("notes.txt", line)
    there = file_exists("notes.txt")
}
"#;

#[test]
fn a_text_has_its_type_and_a_value_in_braces_its_names() {
    let index = full(TEXTS);
    let known = known(&index);
    let describe = |symbol: &Symbol| known.describe(symbol, TEXTS).unwrap();
    assert_eq!(describe(&local(0, "name")), "name: Text");
    assert_eq!(describe(&local(0, "label")), "label: Text");
    assert_eq!(describe(&local(0, "line")), "line: Text");
    assert_eq!(describe(&local(0, "both")), "both: Text");
    assert_eq!(describe(&local(0, "parts")), "parts: [Text]");
    assert_eq!(describe(&local(0, "found")), "found: F64?");
    assert_eq!(describe(&local(0, "notes")), "notes: Result<Text>");
    assert_eq!(describe(&local(0, "done")), "done: Result");
    assert_eq!(describe(&local(0, "there")), "there: Bool");
    // A name in braces is the local it names.
    assert_eq!(symbol(&index, TEXTS, "name}", 0), local(0, "name"));
    assert_eq!(
        marked(&index, TEXTS, Role::Text),
        [
            "\"London\"",
            "\"{",
            "} has {",
            "} letters\"",
            "\" \"",
            "\"notes.txt\"",
            "\"notes.txt\"",
            "\"notes.txt\""
        ]
    );
    let read = Symbol::Function("read_file".to_string());
    assert_eq!(describe(&read), "read_file(path: Text) -> Result<Text>");
    let rename = Symbol::Function("rename".to_string());
    assert_eq!(describe(&rename), "rename(from: Text, to: Text) -> Result");
}

#[test]
fn a_dot_behind_a_text_offers_its_methods() {
    let index = full(TEXTS);
    let offers = known(&index).offers(byte(TEXTS, "name.count", 0) + 5, TEXTS);
    assert_eq!(
        labels(&offers),
        [
            "bytes",
            "count",
            "is_empty",
            "number",
            "lines",
            "words",
            "trim",
            "size",
            "split",
            "contains",
            "starts_with",
            "ends_with",
            "byte",
            "part",
            "hash"
        ]
    );
}

const RAW: &str = "Point { x: F64 }

main {
    text = `{\"x\": 1}`
    long = `[
      1
    ]`
    print(text + long)
}
";

#[test]
fn a_raw_text_is_a_text_and_the_code_around_it_is_read() {
    let index = index(RAW);
    assert_eq!(
        marked(&index, RAW, Role::Text),
        ["`{\"x\": 1}`", "`[\n      1\n    ]`"]
    );
    assert_eq!(marked(&index, RAW, Role::Function), ["main", "print"]);
    let main = index
        .functions
        .iter()
        .find(|function| function.name == "main")
        .unwrap();
    assert_eq!(&RAW[main.range.clone()], "main");
}

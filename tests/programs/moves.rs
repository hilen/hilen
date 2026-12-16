//! Texts, lists, dictionaries and function values move, and only
//! `clone()` copies them. A function takes the values it keeps or changes,
//! and is lent the rest.

use std::process::Command;

use super::{build, error, freed};

#[test]
fn getters_and_forwarders_borrow_for_reads() {
    let source = r#"Cell { data: T }
Cell { get = data }
pass T = a
name Text = pass(a)
read Cell<Text> = name(a.get)
main {
    let item = Cell { data: "Hello" }
    print(item.get)
    print(item.get)
    print(read(item))
    print(read(item))
    words = Cell { data: ["a" "b"] }
    print(pass(words.get))
    print(words.get)
    nested = Cell { data: item }
    print(nested.get.get)
    print(nested.get.get)
    moved = nested.get
    print(moved.get)
}
"#;
    let expected =
        "Hello\nHello\nHello\nHello\n[\"a\" \"b\"]\n[\"a\" \"b\"]\nHello\nHello\nHello\n";
    assert_eq!(freed(source), expected);
    assert_eq!(copies(source), (expected.to_string(), 0));
}

#[test]
fn getters_and_forwarders_move_for_ownership() {
    for value in ["item.get", "pass(item.get)", "pass(item).get"] {
        let source = format!(
            r#"Cell {{ data: Text }}
Cell {{ get = data }}
pass T = a
main {{
    item = Cell {{ data: "Hello" }}
    moved = {value}
    print(moved)
    print(item)
}}
"#
        );
        let message = error(&source);
        assert!(message.contains("moved away on line 6"), "{message}");
    }
}

/// What a program prints, and how many texts, lists and function values
/// it copied.
fn copies(source: &str) -> (String, i64) {
    let (dir, output) = build(source);
    assert!(
        output.status.success(),
        "{}",
        String::from_utf8_lossy(&output.stderr)
    );
    let program = Command::new(dir.path().join("target").join("main"))
        .current_dir(dir.path())
        .env("HILEN_CLONES", "1")
        .output()
        .unwrap();
    assert!(program.status.success());
    let told = String::from_utf8(program.stderr).unwrap();
    let count = told
        .trim()
        .strip_prefix("clones: ")
        .unwrap()
        .parse()
        .unwrap();
    (String::from_utf8(program.stdout).unwrap(), count)
}

/// A read, a loop, a call that is lent a value, a function value that
/// reads a name where it is and a move copy nothing, so a program copies
/// only what it writes `clone()` for.
#[test]
fn nothing_is_copied_that_the_code_does_not_write() {
    let source = r#"Pair {
    name: Text
    tags: [Text]
}

shout Text -> Text = a + "!"

count Pair -> I64 = a.tags.count

main {
    words = ["ann" "john"]
    for word in words {
        print(shout(word))
    }
    suffix = "?"
    print(words.map(a + suffix))
    p = Pair { name: "a" tags: words }
    print(count(p))
    print(p.name)
    ages = ["ann": 30]
    ages["john"] = 40
    print(ages["ann"])
    first = p.tags[0]
    print(first)
    kept = first.clone()
    print(kept)
}
"#;
    assert_eq!(
        copies(source),
        (
            "ann!\njohn!\n[\"ann?\" \"john?\"]\n2\na\n30\nann\nann\n".to_string(),
            1
        )
    );
}

/// A clone of a text in quotes counts like any other clone.
#[test]
fn a_clone_of_a_text_in_quotes_counts() {
    let source = "main {\n    name = \"ann\"\n    other = name.clone()\n    print(other)\n}\n";
    assert_eq!(copies(source), ("ann\n".to_string(), 1));
}

#[test]
fn a_text_and_a_list_move_and_a_clone_shares_nothing() {
    let source = r#"main {
    name = "ann"
    other = name
    print(other)
    xs = [1 2]
    ys = xs.clone()
    ys.append(3)
    print(xs)
    print(ys)
}
"#;
    assert_eq!(freed(source), "ann\n[1 2]\n[1 2 3]\n");
    assert_eq!(
        error("main {\n    name = \"ann\"\n    other = name\n    print(name)\n}\n"),
        "main.hl:4:11: `name` moved away on line 3, so it has no value here"
    );
}

#[test]
fn a_function_takes_what_it_keeps_and_is_lent_the_rest() {
    let source = r#"shout Text -> Text = a + "!"

keep [Text] -> [Text] {
    a.append("x")
    a
}

main {
    word = "hi"
    print(shout(word))
    print(word)
    words = ["a"]
    print(keep(words))
}
"#;
    assert_eq!(freed(source), "hi!\nhi\n[\"a\" \"x\"]\n");
    assert_eq!(
        error(
            "keep [Text] -> [Text] {\n    a.append(\"x\")\n    a\n}\n\nmain {\n    words = [\"a\"]\n    print(keep(words))\n    print(words)\n}\n"
        ),
        "main.hl:9:11: `words` moved away on line 8, so it has no value here"
    );
}

#[test]
fn an_element_moves_out_and_the_rest_of_its_list_drops() {
    let source = r#"first [Text] -> Text = a[0]

main {
    names = ["ann" "john"]
    print(first(names))
    kept = ["a" "b"]
    second = kept[1]
    print(second)
}
"#;
    assert_eq!(freed(source), "ann\nb\n");
    assert_eq!(
        error(
            "main {\n    names = [\"ann\"]\n    t = names[0]\n    print(names)\n    saved = [t]\n}\n"
        ),
        "main.hl:4:11: `names` moved away on line 3, so it has no value here"
    );
}

#[test]
fn fields_move_out_one_by_one() {
    let source = r#"Pair {
    first: Text
    second: Text
}

swap Pair -> Pair = Pair { first: a.second second: a.first }

main {
    print(swap(Pair { first: "a" second: "b" }))
}
"#;
    assert_eq!(freed(source), "Pair { first: \"b\" second: \"a\" }\n");
    assert_eq!(
        error(
            "Pair {\n    first: Text\n    second: Text\n}\n\nmain {\n    p = Pair { first: \"a\" second: \"b\" }\n    f = p.first\n    print(p)\n}\n"
        ),
        "main.hl:9:11: a part of `p` moved away on line 8, so it has no value here"
    );
}

#[test]
fn a_part_stays_in_a_value_with_drop_code() {
    assert_eq!(
        error(
            "File {\n    name: Text\n}\n\nFile {\n    drop {}\n}\n\nmain {\n    f = File { name: \"a\" }\n    n = f.name\n}\n"
        ),
        "main.hl:11:11: a `Text` cannot move out of a `File`, whose `drop` code reads all of it. A `.clone()` behind it gives a copy"
    );
}

#[test]
fn an_and_marks_a_value_that_is_lent() {
    assert_eq!(
        error("keep(a: &Text) -> Text = a\n\nmain {\n    print(keep(\"x\"))\n}\n"),
        "main.hl:1:26: `a` is lent to this code, so a `Text` it holds cannot move. A `.clone()` behind it gives a copy"
    );
    assert_eq!(
        error(
            "keep [Text] -> [Text] {\n    a.append(\"x\")\n    a\n}\n\nmain {\n    xs = [\"a\"]\n    print(keep(&xs))\n}\n"
        ),
        "main.hl:8:17: `keep` takes this value, so no `&` stands in front of it"
    );
    assert_eq!(
        error(
            "fn main() -> Void {\n    let x: Text = \"a\"\n    let f: Text -> Text = fn[&x](a: Text) -> Text { return a + x }\n    print(f(\"b\"))\n}\n"
        ),
        "main.hl:3:31: the function keeps `x`, so no `&` stands in front of it"
    );
}

#[test]
fn a_function_value_cannot_change_what_it_is_lent() {
    assert_eq!(
        error("main {\n    ys = [[1 2] [3]]\n    print(ys.map(a.pop()))\n}\n"),
        "main.hl:3:20: `pop` changes an array, and `a` is lent to this function value, which cannot change"
    );
}

#[test]
fn returning_a_field_in_a_struct_or_case_reads_it_before_cleanup() {
    let source = r#"Record { code: I64 note: Text }
Status { code: I64 }
status -> Status {
    item = Record { code: 17 note: "done" }
    Status { code: item.code }
}
outcome -> Result<I64> {
    item = Record { code: 23 note: "done" }
    Ok(item.code)
}
main {
    print(status().code)
    print(outcome()?)
}
"#;
    assert_eq!(freed(source), "17\n23\n");
}

#[test]
fn element_reads_borrow_through_the_last_use() {
    let source = r#"main {
    names = ["ann" "john"]
    first = names.first
    last = names.last
    found = names.find(a.count > 3)
    word = names[0]
    print(first)
    print(last)
    print(found)
    print(word)
    print(names)
    names.append("bill")
    names.first {
        Some(name) print(name)
        None print("empty")
    }
    names.find(a.count == 4) {
        Some(name) print(name)
        None print("empty")
    }
    print(names)
    ages = ["ann": "one"]
    saved = ages.get("ann")
    print(saved)
    print(ages["ann"])
    ages["ann"] = "two"
    print(ages.get("ann"))
    print(ages.get("missing"))
}
"#;
    let expected = "Some(\"ann\")\nSome(\"john\")\nSome(\"john\")\nann\n[\"ann\" \"john\"]\nann\njohn\n[\"ann\" \"john\" \"bill\"]\nSome(\"one\")\none\nSome(\"two\")\nNone\n";
    assert_eq!(copies(source), (expected.to_string(), 0));
    assert_eq!(freed(source), expected);
}

#[test]
fn element_reads_prevent_changes_before_the_last_use() {
    for access in [
        "names.first",
        "names.last",
        "names.find(a.count > 0)",
        "names[0]",
        "names.first!",
    ] {
        let source = format!(
            r#"main {{
    names = ["ann"]
    word = {access}
    names.append("john")
    print(word)
}}
"#
        );
        let reason = error(&source);
        assert!(reason.contains("borrowed by `word`"), "{access}: {reason}");
    }
    let source = r#"main {
    names = ["a": "ann"]
    word = names.get("a")
    names.remove("a")
    print(word)
}
"#;
    assert!(error(source).contains("borrowed by `word`"));
}

#[test]
fn element_reads_move_when_kept_and_clone_only_when_requested() {
    let source = r#"first [Text] -> Text? {
    word = a.first
    word
}

lookup [Text: Text] -> Text? = a.get("a")

main {
    names = ["ann" "bill"]
    kept = names.first.clone()
    names.append("john")
    print(kept)
    print(first(names))
    print(lookup(["a": "bob"]))
    print(["hi" "bye"].last)
    empty: [Text] = []
    print(first(empty))
}
"#;
    let expected = "Some(\"ann\")\nSome(\"ann\")\nSome(\"bob\")\nSome(\"bye\")\nNone\n";
    assert_eq!(freed(source), expected);
    assert_eq!(copies(source), (expected.to_string(), 1));
}

#[test]
fn element_reads_allow_mutation_after_a_match_or_final_nested_read() {
    let source = r#"main {
    names = ["ann" "bob"]
    first = names.first
    if names.count == 2 {
        print(first)
        names.append("charlie")
    }
    names.last {
        Some(name) {
            print(name)
            names.remove(0)
        }
        None {}
    }
    print(names)
}
"#;
    let expected = "Some(\"ann\")\ncharlie\n[\"bob\" \"charlie\"]\n";
    assert_eq!(copies(source), (expected.to_string(), 0));
    assert_eq!(freed(source), expected);
}

#[test]
fn element_reads_protect_a_match_a_loop_and_an_alias() {
    for body in [
        "names.first {\n        Some(name) {\n            names.remove(0)\n            print(name)\n        }\n        None {}\n    }",
        "name = names[0]\n    for i = 0..2 {\n        print(name)\n        names.append(\"x\")\n    }",
        "name = names.first\n    alias = name\n    names = []\n    print(alias)",
    ] {
        let reason = error(&format!("main {{\n    names = [\"a\"]\n    {body}\n}}\n"));
        assert!(reason.contains("borrowed by"), "{reason}");
    }
}

#[test]
fn element_reads_support_values_with_a_drop_and_no_clone() {
    let source = r#"File { name: Text }
File {
    drop { print("close {name}") }
}

main {
    files = [File { name: "one" } File { name: "two" }]
    files.find(a.name == "two") {
        Some(file) print(file.name)
        None print("missing")
    }
    print(files.count)
}
"#;
    let out = freed(source);
    assert!(out.starts_with("two\n2\n"), "{out}");
    assert_eq!(out.matches("close one").count(), 1);
    assert_eq!(out.matches("close two").count(), 1);
}

#[test]
fn element_reads_borrow_through_early_exits() {
    let source = r#"read [Text] -> I64? {
    first = a.first?
    last = a.last else { return None }
    print(first)
    print(last)
    Some(a.count)
}

main {
    names = ["ann" "bob"]
    print(read(names))
    print(names)
    empty: [Text] = []
    print(read(empty))
}
"#;
    let expected = "ann\nbob\nSome(2)\n[\"ann\" \"bob\"]\nNone\n";
    assert_eq!(copies(source), (expected.to_string(), 0));
    assert_eq!(freed(source), expected);
}

#[test]
fn element_reads_protect_a_borrow_in_an_earlier_argument() {
    let source = r#"show(first: Text?, last: Text?) {
    print(first)
    print(last)
}

main {
    names = ["ann"]
    show(names.first, names.pop)
}
"#;
    let reason = error(source);
    assert!(
        reason.contains("borrowed by an earlier argument"),
        "{reason}"
    );
}

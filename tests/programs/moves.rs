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
        .env("MATH_CLONES", "1")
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

count Pair -> Z = a.tags.count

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
        "main.math:4:11: `name` moved away on line 3, so it has no value here"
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
        "main.math:9:11: `words` moved away on line 8, so it has no value here"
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
        error("main {\n    names = [\"ann\"]\n    t = names[0]\n    print(names)\n}\n"),
        "main.math:4:11: `names` moved away on line 3, so it has no value here"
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
        "main.math:9:11: a part of `p` moved away on line 8, so it has no value here"
    );
}

#[test]
fn a_part_stays_in_a_value_with_drop_code() {
    assert_eq!(
        error(
            "File {\n    name: Text\n}\n\nFile {\n    drop {}\n}\n\nmain {\n    f = File { name: \"a\" }\n    n = f.name\n}\n"
        ),
        "main.math:11:11: a `Text` cannot move out of a `File`, whose `drop` code reads all of it. A `.clone()` behind it gives a copy"
    );
}

#[test]
fn an_and_marks_a_value_that_is_lent() {
    assert_eq!(
        error("keep(a: &Text) -> Text = a\n\nmain {\n    print(keep(\"x\"))\n}\n"),
        "main.math:1:26: `a` is lent to this code, so a `Text` it holds cannot move. A `.clone()` behind it gives a copy"
    );
    assert_eq!(
        error(
            "keep [Text] -> [Text] {\n    a.append(\"x\")\n    a\n}\n\nmain {\n    xs = [\"a\"]\n    print(keep(&xs))\n}\n"
        ),
        "main.math:8:17: `keep` takes this value, so no `&` stands in front of it"
    );
    assert_eq!(
        error(
            "fn main() -> Void {\n    let x: Text = \"a\"\n    let f: Text -> Text = fn[&x](a: Text) -> Text { return a + x }\n    print(f(\"b\"))\n}\n"
        ),
        "main.math:3:31: the function keeps `x`, so no `&` stands in front of it"
    );
}

#[test]
fn a_function_value_cannot_change_what_it_is_lent() {
    assert_eq!(
        error("main {\n    ys = [[1 2] [3]]\n    print(ys.map(a.pop()))\n}\n"),
        "main.math:3:20: `pop` changes an array, and `a` is lent to this function value, which cannot change"
    );
}

#[test]
fn returning_a_field_in_a_struct_or_case_reads_it_before_cleanup() {
    let source = r#"Record { code: Z note: Text }
Status { code: Z }
status -> Status {
    item = Record { code: 17 note: "done" }
    Status { code: item.code }
}
outcome -> Result<Z> {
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

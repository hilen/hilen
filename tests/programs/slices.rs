use std::fs::read_to_string;

use super::{build, error, freed, moves::copies};

#[test]
fn nested_slices_borrow_until_the_last_read() {
    let source = r#"read [Text] { print(a) }
show Text { print(a) }
main {
    xs = ["a" "b" "c"]
    outer = xs.slice(1, 2)
    inner = outer.slice(0, 0)
    read(inner)
    read(xs.slice(0, 2).slice(1, 1))
    xs.append("d")
    print(xs.count)
    word = "aéz"
    part = word.part(1, 3)
    letter_pair = part.part(0, 1)
    show(letter_pair)
    word += "!"
    print(word)
}
"#;
    let expected = "[\"b\"]\n[\"b\"]\n4\né\naéz!\n";
    assert_eq!(freed(source), expected);
    assert_eq!(copies(source).1, 0);
    let (dir, output) = build(source);
    assert!(output.status.success());
    let c = read_to_string(dir.path().join("target/.c/main/main.c")).unwrap();
    for call in ["Array_slice_view(", "Text_part_view("] {
        assert!(c.contains(call), "{c}");
    }
    for call in ["Array_slice(", "Text_part("] {
        assert!(!c.contains(call), "{c}");
    }
}

#[test]
fn temporary_owners_and_empty_slices_stay_valid() {
    let source = r#"main {
    part = ["one" "two"].slice(0, 0)
    word = "hello".part(1, 3)
    name = ["ab" "cd"].slice(0, 0)[0]
    nested = ["hello"].slice(0, 0)[0].part(1, 2)
    print(name)
    print(nested)
    print(part)
    print(word)
    print(part.slice(0, -1))
}
"#;
    assert_eq!(freed(source), "ab\nel\n[\"one\"]\nell\n[]\n");
}

#[test]
fn a_live_slice_protects_the_original() {
    for body in [
        "p = xs.slice(0, 1)\n    xs.append(3)\n    print(p)",
        "p = xs.slice(0, 1)\n    q = p.slice(0, 0)\n    xs[0] = 4\n    print(q)",
        "p = word.part(0, 0)\n    word += \"!\"\n    print(p)",
        "p = xs.slice(0, 1)\n    moved = xs\n    print(p)",
    ] {
        let message = error(&format!(
            "main {{\n    xs = [1 2]\n    word = \"abc\"\n    {body}\n}}\n"
        ));
        assert!(message.contains("borrowed"), "{message}");
    }
}

#[test]
fn keeping_or_changing_a_slice_requires_a_clone() {
    for body in [
        "p = xs.slice(0, 1)\n    p.append(3)",
        "p = xs.slice(0, 1)\n    p[0] = 4",
        "p = word.part(0, 0)\n    p += \"!\"",
        "p = xs.slice(0, 1)\n    kept = [p]",
        "names: [Text] = []\n    names.append(word.part(0, 0))",
    ] {
        let message = error(&format!(
            "main {{\n    xs = [1 2]\n    word = \"abc\"\n    {body}\n}}\n"
        ));
        assert!(message.contains("clone"), "{message}");
    }
    for head in [
        "first Text -> Text = a.part(0, 0)",
        "first [Text] -> [Text] { p = a.slice(0, 0)\n    p\n}",
    ] {
        let message = error(&format!("{head}\nmain {{}}\n"));
        assert!(message.contains("clone"), "{message}");
    }
}

#[test]
fn explicit_clones_can_change_and_escape() {
    let source = r#"first Text -> Text = a.part(0, 0).clone()
main {
    xs = ["a" "b"]
    p = xs.slice(0, 0)
    copy = p.clone()
    copy.append("c")
    print(xs)
    print(copy)
    word = first("hello")
    word += "!"
    print(word)
}
"#;
    assert_eq!(freed(source), "[\"a\" \"b\"]\n[\"a\" \"c\"]\nh!\n");
}

#[test]
fn comparing_views_and_iterating_heaps_do_not_copy() {
    let source = r#"Node { id: I64 }
main {
    nodes = [Heap.new(Node { id: 1 }) Heap.new(Node { id: 2 })]
    view = nodes.slice(0, 0)
    for n in view {
        print(n.id)
    }
    word = "abcd"
    left = word.part(0, 1)
    right = word.part(2, 3)
    print(left < right)
    print(nodes.count)
}
"#;
    assert_eq!(freed(source), "1\ntrue\n2\n");
    assert_eq!(copies(source).1, 0);
}

#[test]
fn a_live_slice_allows_changes_to_a_different_field() {
    let source = r#"State { at: I64 text: Text }
main {
    state = State { at: 0 text: "hello" }
    part = state.text.part(0, 1)
    state.at += 1
    print(part)
    state.text += "!"
    print(state.text)
}
"#;
    assert_eq!(freed(source), "he\nhello!\n");
}

#[test]
fn mutable_calls_and_consuming_loops_cannot_take_slices() {
    for use_of_part in [
        "change(part)",
        "for word in part { kept.append(word) }",
        "kept.append(part[0])",
    ] {
        let source = format!(
            "change [Text] {{ a.append(\"x\") }}\nmain {{\n    xs = [\"a\"]\n    part = xs.slice(0, 0)\n    kept: [Text] = []\n    {use_of_part}\n}}\n"
        );
        let reason = error(&source);
        assert!(reason.contains("clone"), "{reason}");
    }
}

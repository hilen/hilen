//! The functions behind `static` in the block of a struct, which code calls
//! on the name of the type.

use std::fs::read_to_string;

use super::{build, error, run};

#[test]
fn a_static_function_is_called_on_its_type() {
    let source = r#"Point {
    x: F64
    y: F64
}

Point {
    static origin -> Point = Point { x: 0 y: 0 }

    static at(x: F64, y: F64) -> Point = Point { x: x y: y }

    length = sqrt(x * x + y * y)
}

Pair {
    first: T
    second: T
}

Pair {
    static both T -> Pair<T> = Pair { first: a.clone() second: a }
}

origin = 7

main {
    print(Point.origin)
    print(Point.at(3, 4).length)
    print(Pair.both(2))
    print(Pair.both("a"))
    print(origin)
}
"#;
    assert_eq!(
        run(source),
        "Point { x: 0 y: 0 }\n5\nPair { first: 2 second: 2 }\nPair { first: \"a\" second: \"a\" }\n7\n"
    );
}

#[test]
fn a_static_function_belongs_to_a_struct_once() {
    assert_eq!(
        error(
            "P {\n    v: F64\n}\n\nP {\n    static one -> P = P { v: 1 }\n    static one -> P = P { v: 2 }\n}\n"
        ),
        "main.hl:7:12: `static` function `one` is defined twice for `P`"
    );
    assert_eq!(
        error("F64 {\n    static one -> F64 = 1\n}\n"),
        "main.hl:2:12: `F64` is built in, only a struct has `static` functions"
    );
}

#[test]
fn drop_runs_once_for_each_value_and_clone_on_each_clone() {
    let source = r#"Resource {
    name: Text
}

Resource {
    drop {
        print("drop {name}")
    }
}

Counter {
    value: I64
}

Counter {
    clone {
        print("clone {value}")
    }
}

show Resource -> Text = a.name.clone()

main {
    first = Resource { name: "a" }
    print(show(first))
    second = first
    print("moved")
    third = Resource { name: "b" }
    third = Resource { name: "c" }
    c = Counter { value: 1 }
    d = c.clone()
    print(d.value)
    kept: Resource? = Resource { name: "d" }
    kept {
        Some(held) print(held.name)
        None print("none")
    }
}
"#;
    assert_eq!(
        super::freed(source),
        "a\nmoved\ndrop b\nclone 1\n1\nd\ndrop d\ndrop a\ndrop c\n"
    );
}

#[test]
fn drop_and_copy_take_nothing() {
    assert_eq!(
        error(
            "P {\n    v: F64\n}\n\nP {\n    drop F64 {\n        print(a)\n    }\n}\n\nmain {\n}\n"
        ),
        "main.hl:6:5: `drop` takes no value and gives none, the compiler calls it"
    );
    assert_eq!(
        error(
            "P {\n    v: T\n}\n\nP {\n    drop F64 {\n        print(a)\n    }\n}\n\nmain {\n    p = P { v: 1 }\n}\n"
        ),
        "main.hl:6:5: `drop` takes no value and gives none, the compiler calls it"
    );
}

#[test]
fn a_template_struct_has_drop_and_clone() {
    let source = r#"Slot {
    value: T
}

Slot {
    drop {
        print("drop {value}")
    }
}

Tag {
    value: T
}

Tag {
    clone {
        print("clone {value}")
    }
}

main {
    first = Slot { value: 1 }
    second = first
    print(second.value)
    t = Tag { value: "x" }
    u = t.clone()
    print(u.value)
    s = Slot { value: "text" }
}
"#;
    assert_eq!(super::freed(source), "1\nclone x\nx\ndrop 1\ndrop text\n");
    assert_eq!(
        error(
            "Slot {\n    value: T\n}\n\nSlot {\n    drop {\n        print(value)\n    }\n}\n\nmain {\n    first = Slot { value: 1 }\n    second = first\n    print(first.value)\n}\n"
        ),
        "main.hl:14:11: `first` moved away on line 13, so it has no value here"
    );
}

#[test]
fn a_type_has_only_its_static_functions_behind_a_dot() {
    assert_eq!(
        error("Point {\n    x: F64\n}\n\nmain {\n    print(Point.nope)\n}\n"),
        "main.hl:6:17: `Point` has no `static` function `nope`"
    );
    assert_eq!(
        error("Pair {\n    first: T\n}\n\nmain {\n    print(Pair.nope(1))\n}\n"),
        "main.hl:6:16: `Pair` has no `static` function `nope`"
    );
}

/// A local drops at the end of its own block, and each round of a loop
/// drops its own. A `break`, a `continue`, a `return` and a `?` drop the
/// locals of the blocks they leave, after the value they give.
/// A value with no name drops at the end of the line that uses it. One
/// in the condition of a `while` is made again in each round, so it drops
/// right after the condition in each round. One in the value of a
/// `return` drops after that value.
#[test]
fn a_value_with_no_name_drops_at_the_end_of_its_line() {
    let source = r#"File {
    name: Text
}

File {
    drop {
        print("close {name}")
    }
}

make Text -> File = File { name: a }

turn I64 -> File = File { name: "turn {a}" }

first Text -> Text {
    return make(a).name.clone()
}

main {
    i = 0
    while turn(i).name != "turn 2" {
        i++
    }
    print(first("given"))
}
"#;
    assert_eq!(
        super::freed(source),
        "close turn 0\nclose turn 1\nclose turn 2\nclose given\ngiven\n"
    );
}

/// `drop()` behind a part of a value would leave that value with a part
/// that dropped.
#[test]
fn drop_stands_behind_a_whole_value() {
    assert_eq!(
        error(
            "File {\n    name: Text\n}\n\nFile {\n    drop {\n        print(name)\n    }\n}\n\nFolder {\n    file: File\n}\n\nmain {\n    folder = Folder { file: File { name: \"a\" } }\n    folder.file.drop()\n}\n"
        ),
        "main.hl:17:17: `drop()` stands behind the name of a value of this function, like `file.drop()`, or behind a value with no name"
    );
}

#[test]
fn a_local_drops_at_the_end_of_its_block() {
    let source = r#"File {
    name: Text
}

File {
    drop {
        print("close {name}")
    }
}

half F64 -> Result<F64> = if a >= 0 { Ok(a / 2) } else { Err("{a} is below 0") }

early I64 {
    f = File { name: "early" }
    if a > 0 {
        g = File { name: "inner early" }
        return a
    }
    0
}

twice F64 -> Result<F64> {
    f = File { name: "kept" }
    h = half(a)?
    Ok(h * 4)
}

label I64 -> Text {
    f = File { name: "notes {a}" }
    f.name.clone()
}

main {
    if true {
        inner = File { name: "inner" }
        print("in {inner.name}")
    }
    print("after")
    for i = 1..=3 {
        round = File { name: "round {i}" }
        if i == 2 {
            continue
        }
        if i == 3 {
            stop = File { name: "stop" }
            break
        }
        print("in round {i}")
    }
    print(early(1))
    print(twice(-1))
    print(twice(3))
    print(label(7))
}
"#;
    assert_eq!(
        super::freed(source),
        r#"in inner
close inner
after
in round 1
close round 1
close round 2
close stop
close round 3
close inner early
close early
1
close kept
Err("-1 is below 0")
close kept
Ok(6)
close notes 7
notes 7
"#
    );
}

#[test]
fn clone_and_drop_share_the_field_operations() {
    let source = r#"Note {
    text: Text
    numbers: [I64]
}

Note {
    clone {
        value = text.clone()
        print("clone {value}")
    }

    drop {
        if text == "hello" {
            print("drop {text}")
            return
        }
        print("empty")
    }
}

main {
    note = Note { text: "hello" numbers: [1 2] }
    copy = note.clone()
    print(copy.text)
}
"#;
    let (dir, output) = build(source);
    assert!(
        output.status.success(),
        "{}",
        String::from_utf8_lossy(&output.stderr)
    );
    let c = read_to_string(dir.path().join("target/.c/main/main.c")).unwrap();
    for name in ["clone_Note", "drop_Note"] {
        assert_eq!(c.matches(&format!("static void {name}(")).count(), 1, "{c}");
    }
    assert!(c.contains("clone_Note(Note *self) {"), "{c}");
    assert!(!c.contains("clone_Note_callback"), "{c}");
    assert!(!c.contains("Note_clone") && !c.contains("Note_drop"), "{c}");
    assert_eq!(
        super::freed(source),
        "clone hello\nhello\ndrop hello\ndrop hello\n"
    );
}

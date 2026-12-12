//! The functions behind `static` in the block of a struct, which code calls
//! on the name of the type.

use super::{error, run};

#[test]
fn a_static_function_is_called_on_its_type() {
    let source = r#"Point {
    x: R
    y: R
}

Point {
    static origin -> Point = Point { x: 0 y: 0 }

    static at(x: R, y: R) -> Point = Point { x: x y: y }

    length = sqrt(x * x + y * y)
}

Pair {
    first: T
    second: T
}

Pair {
    static both T -> Pair<T> = Pair { first: a second: a }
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
            "P {\n    v: R\n}\n\nP {\n    static one -> P = P { v: 1 }\n    static one -> P = P { v: 2 }\n}\n"
        ),
        "main.math:7:12: `static` function `one` is defined twice for `P`"
    );
    assert_eq!(
        error("R {\n    static one -> R = 1\n}\n"),
        "main.math:2:12: `R` is built in, only a struct has `static` functions"
    );
}

#[test]
fn drop_runs_once_for_each_value_and_copy_on_each_copy() {
    let source = r#"Resource {
    name: Text
}

Resource {
    drop {
        print("drop {name}")
    }
}

Counter {
    value: Z
}

Counter {
    copy {
        print("copy {value}")
    }
}

show Resource -> Text = a.name

main {
    first = Resource { name: "a" }
    print(show(first))
    second = first
    print("moved")
    third = Resource { name: "b" }
    third = Resource { name: "c" }
    c = Counter { value: 1 }
    d = c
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
        "a\nmoved\ndrop b\ncopy 1\n1\nd\ndrop a\ndrop c\ndrop d\n"
    );
}

#[test]
fn drop_and_copy_take_nothing() {
    assert_eq!(
        error("P {\n    v: R\n}\n\nP {\n    drop R {\n        print(a)\n    }\n}\n\nmain {\n}\n"),
        "main.math:6:5: `drop` takes no value and gives none, the compiler calls it"
    );
    assert_eq!(
        error(
            "P {\n    v: T\n}\n\nP {\n    drop R {\n        print(a)\n    }\n}\n\nmain {\n    p = P { v: 1 }\n}\n"
        ),
        "main.math:6:5: `drop` takes no value and gives none, the compiler calls it"
    );
}

#[test]
fn a_template_struct_has_drop_and_copy() {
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
    copy {
        print("copy {value}")
    }
}

main {
    first = Slot { value: 1 }
    second = first
    print(second.value)
    t = Tag { value: "x" }
    u = t
    print(u.value)
    s = Slot { value: "text" }
}
"#;
    assert_eq!(super::freed(source), "1\ncopy x\nx\ndrop 1\ndrop text\n");
    assert_eq!(
        error(
            "Slot {\n    value: T\n}\n\nSlot {\n    drop {\n        print(value)\n    }\n}\n\nmain {\n    first = Slot { value: 1 }\n    second = first\n    print(first.value)\n}\n"
        ),
        "main.math:14:11: `first` moved away on line 13, so it has no value here"
    );
}

#[test]
fn a_type_has_only_its_static_functions_behind_a_dot() {
    assert_eq!(
        error("Point {\n    x: R\n}\n\nmain {\n    print(Point.nope)\n}\n"),
        "main.math:6:17: `Point` has no `static` function `nope`"
    );
    assert_eq!(
        error("Pair {\n    first: T\n}\n\nmain {\n    print(Pair.nope(1))\n}\n"),
        "main.math:6:16: `Pair` has no `static` function `nope`"
    );
}

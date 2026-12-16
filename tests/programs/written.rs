//! A struct with a method `text` that takes no value and gives a `Text`
//! is written by it.

use super::{freed, run};

#[test]
fn a_struct_is_written_by_its_method_text_inside_other_values() {
    let source = r#"Point {
    x: F64
    y: F64
}

Point {
    text = "({x}, {y})"
}

Shape {
    Dot(Point)
    Box(Point Point)
}

Line {
    from: Point
    to: Point
}

main {
    p = Point { x: 1 y: 2 }
    print(Line { from: p to: p })
    print(Shape.Box(p p))
    found: Point? = Some(p)
    print(found)
    print([1: p])
    print("{[p]} and {found}")
}
"#;
    assert_eq!(
        freed(source),
        "Line { from: (1, 2) to: (1, 2) }\nBox((1, 2) (1, 2))\nSome((1, 2))\n[1: (1, 2)]\n[(1, 2)] and Some((1, 2))\n"
    );
}

#[test]
fn an_enum_and_a_template_struct_are_written_by_their_method_text() {
    let source = r#"Ip {
    V4
    V6
}

Ip {
    text = self {
        V4 "IPv4"
        V6 "IPv6"
    }
}

Pair {
    first: T
    second: T
}

Pair {
    text = "{first} and {second}"
}

main {
    print(Ip.V4)
    print([Ip.V6])
    print(Pair { first: 1 second: 2 })
    print(Pair { first: Ip.V4 second: Ip.V6 })
}
"#;
    assert_eq!(freed(source), "IPv4\n[IPv6]\n1 and 2\nIPv4 and IPv6\n");
}

#[test]
fn a_method_text_that_takes_a_value_or_gives_no_text_is_a_plain_method() {
    let source = r#"Point {
    x: F64
    y: F64
}

Point {
    text Text = "{x}{a}{y}"
}

Line {
    from: F64
    to: F64
}

Line {
    text = from + to
}

main {
    p = Point { x: 1 y: 2 }
    print(p)
    print(p.text(";"))
    print(Line { from: 1 to: 2 })
}
"#;
    assert_eq!(
        run(source),
        "Point { x: 1 y: 2 }\n1;2\nLine { from: 1 to: 2 }\n"
    );
}

#[test]
fn a_print_inside_the_method_text_goes_out_before_the_text_it_is_in() {
    let source = r#"Point {
    x: F64
    y: F64
}

Point {
    text {
        print("writing")
        "({x}, {y})"
    }
}

main {
    p = Point { x: 1 y: 2 }
    print("p is {p}")
}
"#;
    assert_eq!(freed(source), "writing\np is (1, 2)\n");
}

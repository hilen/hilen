//! No keyword says what a definition is. The first letter of its name does,
//! and how a name is written is a rule of the language.

use super::{POINT, build, error, point_error, run};

#[test]
fn a_definition_has_no_keyword_and_no_empty_brackets() {
    assert_eq!(
        error("main() {\n}\n"),
        "main.math:1:5: `main` takes no parameters, so it has no `()`"
    );
    // The words of before are plain names now.
    assert_eq!(
        error("fn main() {\n}\n"),
        "main.math:1:4: expected `(`, `->` or `{`, found `main`"
    );
    assert_eq!(
        error("struct Point { x: R }\n"),
        "main.math:1:8: expected `(`, `->` or `{`, found `Point`"
    );
    assert_eq!(
        error("1 + 2\n"),
        "main.math:1:1: expected a struct, a function, `impl` or `let`, found `1`"
    );
    assert_eq!(
        error("f(x: R) x\n"),
        "main.math:1:9: expected `->`, `{` or `;`, found `x`"
    );
}

#[test]
fn the_first_letter_tells_a_struct_from_a_function() {
    assert_eq!(
        error("Area(x: R) {\n    x\n}\n"),
        "main.math:1:1: `Area` starts with a capital letter, so it is a struct, the name of a function starts with a small letter"
    );
    assert_eq!(
        error("point { x: R }\n"),
        "main.math:1:1: `point` holds fields, so it is a struct, and the name of a struct starts with a capital letter"
    );
    assert_eq!(
        point_error("impl Point {\n    Sum { x + y }\n}\n"),
        "main.math:4:5: `Sum` starts with a capital letter, the name of a method starts with a small letter"
    );
    // With nothing inside, the name alone says what it is.
    let source = "Empty {}\n\nempty {}\n\nmain {\n    empty();\n    print(Empty {});\n}\n";
    assert_eq!(run(source), "Empty {}\n");
}

#[test]
fn a_name_is_written_in_its_case() {
    assert_eq!(
        error("let tau = 6;\n"),
        "main.math:1:5: constant `tau` stands outside every function, so it is written in capitals, like `TAU`"
    );
    assert_eq!(
        error("let maxSize = 6;\n"),
        "main.math:1:5: constant `maxSize` stands outside every function, so it is written in capitals, like `MAX_SIZE`"
    );
    assert_eq!(
        error("main {\n    let Half = 1;\n}\n"),
        "main.math:2:9: `Half` is declared in a function, so it is written in small letters, like `half`"
    );
    assert_eq!(
        error("main {\n    var myValue = 1;\n}\n"),
        "main.math:2:9: `myValue` is declared in a function, so it is written in small letters, like `my_value`"
    );
    assert_eq!(
        error("f(X: R) {\n    X\n}\n"),
        "main.math:1:3: parameter `X` is written in small letters, like `x`"
    );
    assert_eq!(
        error("Point { X: R }\n"),
        "main.math:1:9: field `X` is written in small letters, like `x`"
    );
}

#[test]
fn what_a_function_gives_is_read_from_its_body() {
    let source = r"main {
    print(far(1));
    print(count_down(3));
    print(even(10));
    print(corner.to.y);
    print(written(2));
}

far(x: R) { middle(x) + 1 }
middle(x: R) { near(x) * 2 }
near(x: R) { x + 1 }

count_down(n: R) {
    if n <= 0 { 0 } else { count_down(n - 1) }
}

even(n: R) {
    if n == 0 { 1 } else { odd(n - 1) }
}

odd(n: R) {
    if n == 0 { 0 } else { even(n - 1) }
}

corner {
    Line { from: Point { x: 1, y: 2 }, to: Point { x: 3, y: 4 } }
}

written(x: R) -> R { x * 10 }
";
    assert_eq!(run(&format!("{POINT}{source}")), "5\n0\n1\n4\n20\n");
}

#[test]
fn a_function_that_only_calls_itself_needs_its_type_written() {
    let needs = "every way through it needs what `loop_it` gives. Write its type behind a `->`";
    assert_eq!(
        error("loop_it(n: R) {\n    loop_it(n - 1)\n}\n\nmain {\n    print(loop_it(1));\n}\n"),
        format!("main.math:1:1: cannot tell what `loop_it` gives, {needs}")
    );
    // The one to blame is named, not the first one that calls it.
    assert_eq!(
        error("caller(n: R) {\n    loop_it(n)\n}\n\nloop_it(n: R) {\n    loop_it(n - 1)\n}\n"),
        format!("main.math:5:1: cannot tell what `loop_it` gives, {needs}")
    );
    let written = "loop_it(n: R) -> R {\n    loop_it(n - 1)\n}\n\nmain {\n}\n";
    let (_dir, output) = build(written);
    assert!(
        output.status.success(),
        "{}",
        String::from_utf8_lossy(&output.stderr)
    );
}

#[test]
fn a_written_result_is_checked_against_the_body() {
    assert_eq!(
        point_error("f(x: R) -> R {\n    Point { x: x, y: x }\n}\n"),
        "main.math:4:5: `f` must give a `R`, but this is a `Point`"
    );
    // The blocks of a function that calls itself have to give the same.
    assert_eq!(
        point_error("g(n: R) {\n    if n < 1 { 1 } else { Point { x: g(n - 1), y: 0 } }\n}\n"),
        "main.math:4:27: this `else` gives a `Point`, but its `if` gives a number"
    );
}

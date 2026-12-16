//! In implicit code no keyword says what a definition is. The first letter
//! of its name does, and how a name is written is a rule of the language.
//! Explicit code writes the word, and both build.

use super::{POINT, build, error, point_error, run};

#[test]
fn a_definition_can_have_its_word_and_empty_brackets() {
    let source = "struct Point {\n    x: F64\n    y: F64\n}\n\nimpl Point {\n    fn sum(self: Point) -> F64 {\n        return self.x + self.y\n    }\n}\n\nfn main() -> Void {\n    print(Point { x: 1.0 y: 2.0 }.sum())\n}\n";
    assert_eq!(run(source), "3\n");
    assert_eq!(run("main() {\n    print(1)\n}\n"), "1\n");
    assert_eq!(
        error("1 + 2\n"),
        "main.hl:1:1: expected a struct, a function, a constant or `import`, found `1`"
    );
    assert_eq!(
        error("f F64 x\n"),
        "main.hl:1:7: expected `->`, `=` or `{`, found `x`"
    );
}

#[test]
fn the_first_letter_tells_a_struct_from_a_function() {
    assert_eq!(
        error("Area(x: F64) {\n    x\n}\n"),
        "main.hl:1:1: `Area` starts with a capital letter, so it is a struct, the name of a function starts with a small letter"
    );
    assert_eq!(
        error("point { x: F64 }\n"),
        "main.hl:1:1: `point` holds fields, so it is a struct, and the name of a struct starts with a capital letter"
    );
    assert_eq!(
        point_error("Point {\n    Sum { x + y }\n}\n"),
        "main.hl:4:5: `Sum` starts with a capital letter, the name of a method starts with a small letter"
    );
    // With nothing inside, the name alone says what it is.
    let source = "Empty {}\n\nempty {}\n\nmain {\n    empty()\n    print(Empty {})\n}\n";
    assert_eq!(run(source), "Empty {}\n");
}

/// No keyword tells the methods of a struct from its fields. A block with
/// the name of the struct holds the ones or the others.
#[test]
fn the_methods_of_a_struct_stand_in_a_block_of_their_own() {
    let source = "Point {\n    sum { x + y }\n}\n\nmain {\n    print(Point { x: 1 y: 2 }.sum)\n}\n";
    assert_eq!(run(&format!("{POINT}{source}")), "3\n");
    assert_eq!(
        error("Point {\n    x: F64\n    sum { x }\n}\n"),
        "main.hl:3:5: a method of `Point` stands in a block of its own, `Point { .. }` with no fields"
    );
    assert_eq!(
        point_error("Point {\n    sum { x + y }\n    z: F64\n}\n"),
        "main.hl:5:5: a field of `Point` stands in a block of its own, `Point { .. }` with no methods"
    );
}

/// A body that is 1 value can stand behind a `=`, with no `{ }`. It ends
/// with its line, so the operator at the start of the next line is the name
/// of the next method. A line that ends inside a `{` of the value goes on.
#[test]
fn a_body_of_1_value_can_stand_behind_an_equals_sign() {
    let source = r"V { x: F64 y: F64 }

V {
    + V = V { x: x + a.x y: y + a.y }
    - V = V { x: x - a.x y: y - a.y }
    - = V { x: -x y: -y }
    * F64 = V {
        x: x * a
        y: y * a
    }
    size -> F64 = x * x + y * y
    longer(k: F64, m: F64) = (self * k * m).size
}

double F64 = 2 * a
sign F64 -> F64 = if a < 0 { -1 } else { 1 }
hello = print(7)

main {
    v = V { x: 1 y: 2 }
    print(v + v - v)
    print(-v * 3)
    print(v.size)
    print(v.longer(2, 3))
    print(double(sign(-4)))
    hello()
}
";
    assert_eq!(
        run(source),
        "V { x: 1 y: 2 }\nV { x: -3 y: -6 }\n5\n180\n-2\n7\n"
    );
    assert_eq!(
        error("double F64 = 2 * a double\n"),
        "main.hl:1:20: expected the end of the line, found `double`"
    );
    assert_eq!(
        error("double F64 =\n    2 * a\n"),
        "main.hl:1:12: the body behind a `=` stands on the line of the `=`"
    );
}

/// A function that takes 1 value has only the type of it in its head, and
/// the value is `a`.
#[test]
fn a_function_that_takes_1_value_has_only_its_type() {
    let source = r"double F64 { 2 * a }
twice F64 -> F64 { double(double(a)) }

Pair { a: F64 b: F64 }

Pair {
    scaled F64 { Pair { a: self.a * a b: b * a } }
    - Pair { Pair { a: self.a - a.a b: b - a.b } }
    first { a }
}

main {
    print(twice(3))
    p = Pair { a: 1 b: 2 }
    print(p.scaled(10) - p)
    print(p.first)
}
";
    assert_eq!(run(source), "12\nPair { a: 9 b: 18 }\n1\n");
    // A head can also write its 1 parameter in `( )`, with a name.
    assert_eq!(
        run("f(x: F64) = 2 * x\n\nmain {\n    print(f(3))\n}\n"),
        "6\n"
    );
    assert_eq!(
        error("f r {\n}\n"),
        "main.hl:1:3: expected `(`, a type, `->`, `=` or `{`, found `r`"
    );
}

#[test]
fn a_name_is_written_in_its_case() {
    assert_eq!(
        error("Tau = 6\n"),
        "main.hl:1:1: constant `Tau` stands outside every function, so it is written in capitals, like `TAU`"
    );
    assert_eq!(
        error("MaxSize = 6\n"),
        "main.hl:1:1: constant `MaxSize` stands outside every function, so it is written in capitals, like `MAX_SIZE`"
    );
    // A name in small letters with a value is a function that takes
    // nothing, with its body behind the `=`.
    assert_eq!(run("tau = 6\n\nmain {\n    print(tau)\n}\n"), "6\n");
    assert_eq!(
        error("main {\n    Half = 1\n}\n"),
        "main.hl:2:5: `Half` is declared in a function, so it is written in small letters, like `half`"
    );
    assert_eq!(
        error("main {\n    myValue = 1\n}\n"),
        "main.hl:2:5: `myValue` is declared in a function, so it is written in small letters, like `my_value`"
    );
    assert_eq!(
        error("f(X: F64, y: F64) {\n    X\n}\n"),
        "main.hl:1:3: parameter `X` is written in small letters, like `x`"
    );
    assert_eq!(
        error("Point { X: F64 }\n"),
        "main.hl:1:9: field `X` is written in small letters, like `x`"
    );
}

/// The C names the `main` of Hilen `hilen_main`. A function of the program
/// with that name gets another one, like every name of the program that
/// starts like a name of the C of the standard library.
#[test]
fn a_function_can_have_the_c_name_of_main() {
    let source =
        "hilen_main {\n    print(\"mine\")\n}\n\nmain {\n    hilen_main()\n    print(1)\n}\n";
    assert_eq!(run(source), "mine\n1\n");
}

/// A function can stand below the code that calls it, and 2 functions can
/// call each other. The C declares such a function in front of the code.
#[test]
fn a_function_can_stand_below_its_call() {
    let source = r"main {
    print(late(2))
    print(even(10))
}

late F64 = a + 1

even I64 -> Bool = if a == 0 { true } else { odd(a - 1) }

odd I64 -> Bool = if a == 0 { false } else { even(a - 1) }
";
    assert_eq!(run(source), "3\ntrue\n");
}

#[test]
fn what_a_function_gives_is_read_from_its_body() {
    let source = r"main {
    print(far(1))
    print(count_down(3))
    print(even(10))
    print(corner.to.y)
    print(written(2))
}

far F64 { middle(a) + 1 }
middle F64 { near(a) * 2 }
near F64 { a + 1 }

count_down F64 {
    if a <= 0 { 0 } else { count_down(a - 1) }
}

even F64 {
    if a == 0 { 1 } else { odd(a - 1) }
}

odd F64 {
    if a == 0 { 0 } else { even(a - 1) }
}

corner {
    Line { from: Point { x: 1 y: 2 } to: Point { x: 3 y: 4 } }
}

written F64 -> F64 { a * 10 }
";
    assert_eq!(run(&format!("{POINT}{source}")), "5\n0\n1\n4\n20\n");
}

#[test]
fn a_function_that_only_calls_itself_needs_its_type_written() {
    let needs = "every way through it needs what `loop_it` gives. Write its type behind a `->`";
    assert_eq!(
        error("loop_it F64 {\n    loop_it(a - 1)\n}\n\nmain {\n    print(loop_it(1))\n}\n"),
        format!("main.hl:1:1: cannot tell what `loop_it` gives, {needs}")
    );
    // The one to blame is named, not the first one that calls it.
    assert_eq!(
        error("caller F64 {\n    loop_it(a)\n}\n\nloop_it F64 {\n    loop_it(a - 1)\n}\n"),
        format!("main.hl:5:1: cannot tell what `loop_it` gives, {needs}")
    );
    let written = "loop_it F64 -> F64 {\n    loop_it(a - 1)\n}\n\nmain {\n}\n";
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
        point_error("f F64 -> F64 {\n    Point { x: a y: a }\n}\n"),
        "main.hl:4:5: `f` must give a `F64`, but this is a `Point`"
    );
    // The blocks of a function that calls itself have to give the same.
    assert_eq!(
        point_error("g F64 {\n    if a < 1 { 1 } else { Point { x: g(a - 1) y: 0 } }\n}\n"),
        "main.hl:4:27: this `else` gives a `Point`, but its `if` gives an `F64`"
    );
}

use super::{POINT, error, point_error, run};

#[test]
fn a_let_outside_a_function_is_a_constant() {
    let source = r"let HALF = 0.5;
let QUARTER: R = HALF / 2;
let START = Point { x: 1, y: HALF };

impl Point {
    fn shifted() -> Point { Point { x: x + HALF, y: y + QUARTER } }
}

fn main() {
    print(QUARTER);
    print(START);
    print(START.shifted());
    print(2 * PI);
    let HALF = 3;
    print(HALF);
}
";
    assert_eq!(
        run(&format!("{POINT}{source}")),
        "0.25\nPoint { x: 1, y: 0.5 }\nPoint { x: 1.5, y: 0.75 }\n6.283185307179586\n3\n"
    );
}

#[test]
fn a_wrong_constant_is_refused() {
    assert_eq!(
        error("var A = 1;\n"),
        "main.math:1:1: a `var` cannot stand outside a function, a value there is a `let`"
    );
    assert_eq!(
        error("let A = 1;\nlet A = 2;\n"),
        "main.math:2:5: constant `A` is defined twice"
    );
    // A constant sees only the ones above it.
    assert_eq!(
        error("let A = B;\nlet B = 1;\n"),
        "main.math:1:9: unknown variable `B`"
    );
    assert_eq!(
        point_error("let A: Point = 1;\n"),
        "main.math:3:16: `A` is declared as a `Point`, but this is a number"
    );
    assert_eq!(
        error("let A = print(1);\n"),
        "main.math:1:9: this call gives no value, but a value is needed here"
    );
    assert_eq!(
        error("let A = 1;\n\nfn main() {\n    A = 2;\n}\n"),
        "main.math:4:7: only a `var` or a field of it can get a new value"
    );
    assert_eq!(
        error("let A = if 1 < 2 { let a = 1; a } else { 2 };\n"),
        "main.math:1:24: the value of a constant cannot declare a name"
    );
}

/// A struct with signs, and a number left of it.
const VECTOR: &str = "struct V { x: R, y: R }

impl V {
    fn +(o: V) -> V { V { x: x + o.x, y: y + o.y } }
    fn *(k: R) -> V { V { x: x * k, y: y * k } }
    fn *(o: V) -> R { x * o.x + y * o.y }
    fn -() -> V { V { x: -x, y: -y } }
}

impl R {
    fn *(v: V) -> V { v * self }
}
";

#[test]
fn a_sign_calls_the_method_of_its_2_types() {
    let source = r"fn main() {
    let a = V { x: 1, y: 2 };
    let b = V { x: 3, y: 4 };
    print(a + b);
    print(a * 2);
    print(2 * a);
    print(a * b);
    print(-a + b * 2);
}
";
    assert_eq!(
        run(&format!("{VECTOR}{source}")),
        "V { x: 4, y: 6 }\nV { x: 2, y: 4 }\nV { x: 2, y: 4 }\n11\nV { x: 5, y: 6 }\n"
    );
}

#[test]
fn a_wrong_sign_is_refused() {
    let refused = |rest: &str| error(&format!("{VECTOR}{rest}"));
    let main = |line: &str| {
        refused(&format!(
            "fn main() {{\n    let a = V {{ x: 1, y: 2 }};\n    {line}\n}}\n"
        ))
    };
    assert_eq!(
        main("print(a - a);"),
        "main.math:15:13: `-` is not defined for a `V` and a `V`"
    );
    assert_eq!(
        main("print(a + 1);"),
        "main.math:15:13: `+` is not defined for a `V` and a number"
    );
    assert_eq!(
        main("print(1 + a);"),
        "main.math:15:13: `+` is not defined for a number and a `V`"
    );
    assert_eq!(
        main("print(-print(1));"),
        "main.math:15:12: this call gives no value, but a number is needed here"
    );
    assert_eq!(
        point_error("fn main() {\n    print(-Point { x: 1, y: 2 });\n}\n"),
        "main.math:4:11: `-` is not defined for a `Point`"
    );
    assert_eq!(
        refused("impl V {\n    fn +(o: V) -> V {\n        o\n    }\n}\n"),
        "main.math:14:8: `+` is defined twice for these types"
    );
    assert_eq!(
        refused("impl V {\n    fn +() -> V {\n        self\n    }\n}\n"),
        "main.math:14:8: `+` stands between 2 values, so it takes the right one as its 1 parameter"
    );
    assert_eq!(
        refused("impl R {\n    fn +(x: R) -> R {\n        x\n    }\n}\n"),
        "main.math:14:8: `+` of numbers is built in and cannot be defined"
    );
    assert_eq!(
        error("fn +(a: R) -> R {\n    a\n}\n"),
        "main.math:1:4: `+` can only be defined in an `impl`"
    );
}

#[test]
fn an_if_runs_1_of_its_blocks() {
    let source = r"fn sign(x: R) -> R {
    if x < 0 { -1 } else if x == 0 { 0 } else { 1 }
}

fn factorial(n: R) -> R {
    if n <= 1 { 1 } else { n * factorial(n - 1) }
}

fn main() {
    print(sign(-5));
    print(sign(0));
    print(sign(7));
    print(factorial(10));
    var total = 0;
    let zero = 0;
    if total == zero { total = 5; }
    if total != 5 { total = 100; } else { total = total + 1; }
    print(total);
    let p = if total >= 6 { Point { x: 1, y: 2 } } else { Point { x: 3, y: 4 } };
    print(p);
    if p.x > 0 {
        let inner = 10;
        print(inner);
    }
    let inner = 20;
    print(inner);
    print(if 2 > 1 { 1 } else { 2 } + 10);
}
";
    assert_eq!(
        run(&format!("{POINT}{source}")),
        "-1\n0\n1\n3628800\n6\nPoint { x: 1, y: 2 }\n10\n20\n11\n"
    );
}

#[test]
fn a_wrong_if_is_refused() {
    let main = |lines: &str| point_error(&format!("fn main() {{\n{lines}}}\n"));
    assert_eq!(
        main("    let x = 1;\n    if x { print(1); }\n"),
        "main.math:5:10: expected a comparison like `<` or `==`, found `{`"
    );
    assert_eq!(
        point_error("fn f() -> R {\n    if 1 < 2 { 1 }\n}\n"),
        "main.math:4:16: an `if` with no `else` gives no value, end this line with `;` or add an `else`"
    );
    assert_eq!(
        main("    let p = Point { x: 1, y: 2 };\n    print(if 1 < 2 { 1 } else { p });\n"),
        "main.math:5:33: this `else` gives a `Point`, but its `if` gives a number"
    );
    assert_eq!(
        main("    let p = Point { x: 1, y: 2 };\n    if p < 1 { print(1); }\n"),
        "main.math:5:8: a number is needed here, but this is a `Point`"
    );
    // A name of a block ends with the block.
    assert_eq!(
        main("    if 1 < 2 { let a = 1; print(a); }\n    print(a);\n"),
        "main.math:5:11: unknown variable `a`"
    );
    assert_eq!(
        main("    if 1 < 2 { 1 } else { 2 }\n    print(3);\n"),
        "main.math:4:5: this `if` gives a value that nothing takes, end it with `;`"
    );
    assert_eq!(
        point_error("fn f() -> R {\n    if 1 < 2 { print(1); }\n}\n"),
        "main.math:4:5: `f` must give a `R`, but this `if` gives no value"
    );
}

#[test]
fn the_circle_example_runs() {
    assert_eq!(
        run(include_str!("../../examples/circle.math")),
        "3.141592653589793\n6.283185307179586\n1\n"
    );
}

#[test]
fn the_factorial_example_runs() {
    assert_eq!(
        run(include_str!("../../examples/factorial.math")),
        "120\n-1\n1\n"
    );
}

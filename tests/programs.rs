use std::{
    fs::write,
    process::{Command, Output},
};

use tempfile::{TempDir, tempdir};

/// What `examples/formula.math` prints.
const FORMULA: &str = "14\n5.344535435783466e+69\n";

fn build(source: &str) -> (TempDir, Output) {
    let dir = tempdir().unwrap();
    let file = dir.path().join("main.math");
    write(&file, source).unwrap();
    let output = Command::new(env!("CARGO_BIN_EXE_math"))
        .arg(&file)
        .output()
        .unwrap();
    (dir, output)
}

fn run(source: &str) -> String {
    let (dir, output) = build(source);
    assert!(
        output.status.success(),
        "{}",
        String::from_utf8_lossy(&output.stderr)
    );
    let program = Command::new(dir.path().join("main")).output().unwrap();
    assert!(program.status.success());
    String::from_utf8(program.stdout).unwrap()
}

fn values(exprs: &[&str]) -> Vec<String> {
    let prints: String = exprs
        .iter()
        .map(|expr| format!("    print({expr});\n"))
        .collect();
    run(&format!("fn main() {{\n{prints}}}\n"))
        .lines()
        .map(str::to_owned)
        .collect()
}

fn error(source: &str) -> String {
    let (dir, output) = build(source);
    assert!(!output.status.success());
    let text = String::from_utf8(output.stderr).unwrap();
    let folder = format!("{}/", dir.path().display());
    text.trim_end().strip_prefix(&folder).unwrap().to_owned()
}

#[test]
fn run_builds_the_program_and_starts_it() {
    let dir = tempdir().unwrap();
    let file = dir.path().join("main.math");
    write(&file, include_str!("../examples/formula.math")).unwrap();
    let output = Command::new(env!("CARGO_BIN_EXE_math"))
        .arg("run")
        .arg(&file)
        .output()
        .unwrap();
    assert!(
        output.status.success(),
        "{}",
        String::from_utf8_lossy(&output.stderr)
    );
    assert_eq!(String::from_utf8(output.stdout).unwrap(), FORMULA);
    // The program is built in a temp folder, not next to the source.
    assert!(!dir.path().join("main").exists());
}

#[test]
fn run_of_a_source_with_a_mistake_starts_nothing() {
    let dir = tempdir().unwrap();
    let file = dir.path().join("main.math");
    write(&file, "fn f(x: R) -> R {\n    x\n}\n").unwrap();
    let output = Command::new(env!("CARGO_BIN_EXE_math"))
        .arg("run")
        .arg(&file)
        .output()
        .unwrap();
    assert_eq!(output.status.code(), Some(1));
    assert!(output.stdout.is_empty());
    let told = String::from_utf8(output.stderr).unwrap();
    assert!(
        told.ends_with("main.math: no `main` function, a program starts in `fn main()`\n"),
        "{told}"
    );
}

#[test]
fn a_formula_calls_another_function() {
    assert_eq!(run(include_str!("../examples/formula.math")), FORMULA);
}

#[test]
fn functions_take_several_values() {
    assert_eq!(run(include_str!("../examples/area.math")), "24\n3\n");
}

#[test]
fn operators_follow_the_order_of_math() {
    let found = values(&[
        "1 + 2 * 3",
        "(1 + 2) * 3",
        "7 - 2 - 1",
        "8 / 4 / 2",
        "-2^2",
        "2^3^2",
        "2^-1",
        "2^10",
    ]);
    assert_eq!(found, ["7", "9", "4", "1", "-4", "512", "0.5", "1024"]);
}

#[test]
fn numbers_print_in_their_shortest_form() {
    let found = values(&[
        "100",
        "1500",
        "1 / 3",
        "0.1 + 0.2",
        "1e20",
        "1.5e-7",
        "1 / 0",
        "-1 / 0",
        "0 / 0 - 0 / 0",
    ]);
    assert_eq!(
        found,
        [
            "100",
            "1500",
            "0.3333333333333333",
            "0.30000000000000004",
            "1e+20",
            "1.5e-07",
            "inf",
            "-inf",
            "nan",
        ]
    );
}

#[test]
fn an_unknown_function_is_refused() {
    let source = r"fn main() {
    print(g(1));
}
";
    assert_eq!(error(source), "main.math:2:11: unknown function `g`");
}

#[test]
fn an_unknown_variable_is_refused() {
    let source = r"fn f(x: R) -> R {
    y
}
";
    assert_eq!(error(source), "main.math:2:5: unknown variable `y`");
}

#[test]
fn a_wrong_number_of_arguments_is_refused() {
    let source = r"fn f(x: R) -> R {
    x
}

fn main() {
    print(f(1, 2));
}
";
    assert_eq!(
        error(source),
        "main.math:6:11: wrong number of arguments for `f`: 1 needed, 2 given"
    );
}

#[test]
fn a_call_without_a_value_is_not_a_number() {
    let source = r"fn main() {
    print(1 + print(1));
}
";
    assert_eq!(
        error(source),
        "main.math:2:15: this call gives no value, but a number is needed here"
    );
}

#[test]
fn a_call_without_a_value_cannot_be_printed() {
    let source = r"fn main() {
    print(print(1));
}
";
    assert_eq!(
        error(source),
        "main.math:2:11: this call gives no value, but a value is needed here"
    );
}

#[test]
fn a_function_with_a_result_needs_a_value() {
    let source = r"fn f() -> R {
}
";
    assert_eq!(
        error(source),
        "main.math:2:1: `f` must give a `R`, but its body ends without a value"
    );
}

#[test]
fn a_broken_formula_is_refused() {
    let source = r"fn main() {
    print(1 +);
}
";
    assert_eq!(
        error(source),
        "main.math:2:14: expected a number, a name or `(`, found `)`"
    );
}

#[test]
fn a_program_needs_a_main() {
    let source = r"fn f() {
}
";
    assert_eq!(
        error(source),
        "main.math: no `main` function, a program starts in `fn main()`"
    );
}

/// The structs most of the tests below work with.
const POINT: &str = "struct Point { x: R, y: R }
struct Line { from: Point, to: Point }
";

/// The error of a program that starts with `POINT`, which takes 2 lines.
fn point_error(rest: &str) -> String {
    error(&format!("{POINT}{rest}"))
}

#[test]
fn the_point_example_runs() {
    assert_eq!(
        run(include_str!("../examples/point.math")),
        "5\n10\nLine { from: Point { x: 0, y: 0 }, to: Point { x: 6, y: 8 } }\n"
    );
}

#[test]
fn a_struct_holds_reals_and_other_structs() {
    let source = r"fn main() {
    print(Line { to: Point { y: 4, x: 3 }, from: Point { x: 1, y: 2 }, }.from.x);
    print(corner().to.y);
    print(Point { x: 5, y: 6 }.y);
    print(corner());
}

fn corner() -> Line {
    Line { from: Point { x: 1, y: 2 }, to: Point { x: 3, y: 4 } }
}
";
    assert_eq!(
        run(&format!("{POINT}{source}")),
        "1\n4\n6\nLine { from: Point { x: 1, y: 2 }, to: Point { x: 3, y: 4 } }\n"
    );
}

#[test]
fn a_var_changes_and_a_let_keeps_its_value() {
    let source = r"fn main() {
    let a = 2;
    var total: R = a * 10;
    total = total + 1;
    print(total);
    var p = Point { x: 1, y: 2 };
    let q: Point = p;
    p.x = 5;
    p = Point { x: p.x + 1, y: p.y };
    print(p);
    print(q);
    var line = Line { from: p, to: q };
    line.to.x = 9;
    line.from = Point { x: 7, y: 8 };
    print(line);
}
";
    assert_eq!(
        run(&format!("{POINT}{source}")),
        "21\nPoint { x: 6, y: 2 }\nPoint { x: 1, y: 2 }\nLine { from: Point { x: 7, y: 8 }, to: Point { x: 9, y: 2 } }\n"
    );
}

#[test]
fn a_method_reads_its_struct_by_bare_names() {
    let source = r"impl Point {
    fn sum() -> R { x + y }
    fn double_sum() -> R { 2 * sum() }
    fn scaled(k: R) -> Point { Point { x: x * k, y: y * k } }
    fn same() -> Point { self }
    fn with_x(x: R) -> Point { Point { x: x, y: self.y } }
    fn plus(other: Point) -> Point { Point { x: x + other.x, y: y + other.y } }
}

impl Line {
    fn sum() -> R { from.sum() + to.sum() }
}

fn total(p: Point) -> R { p.sum() }

fn main() {
    let p = Point { x: 1, y: 2 };
    print(p.sum());
    print(p.double_sum());
    print(p.scaled(10));
    print(p.same().with_x(7));
    print(p.plus(p.scaled(2)).sum());
    print(total(p.scaled(2)));
    print(Line { from: p, to: p.scaled(3) }.sum());
}
";
    assert_eq!(
        run(&format!("{POINT}{source}")),
        "3\n6\nPoint { x: 10, y: 20 }\nPoint { x: 7, y: 2 }\n9\n6\n12\n"
    );
}

/// No word marks a method that changes its struct, the compiler reads it
/// from the body. `bump_right` stands above the method that makes it one.
#[test]
fn a_method_that_changes_its_struct_changes_the_var_it_is_called_on() {
    let source = r"struct Counter { count: R, step: R }
struct Pair { left: Counter, right: Counter }

impl Pair {
    fn bump_right() { right.bump(); }
    fn total() -> R { left.count + right.count }
}

impl Counter {
    fn bump() { count = count + step; }
    fn bump_twice() -> R { bump(); self.bump(); count }
    fn reset() { self = Counter { count: 0, step: step }; }
    fn next() -> Counter { var copy = self; copy.bump(); copy }
}

fn main() {
    var c = Counter { count: 0, step: 5 };
    c.bump();
    print(c.count);
    print(c.bump_twice());
    print(c);
    var pair = Pair { left: c, right: c };
    pair.right.bump();
    pair.bump_right();
    print(pair.left.count);
    pair.left.reset();
    print(pair);
    let fixed = pair;
    print(fixed.total());
    print(fixed.right.next().count);
    print(fixed.right.count);
}
";
    assert_eq!(
        run(source),
        "5\n15\nCounter { count: 15, step: 5 }\n15\nPair { left: Counter { count: 0, step: 5 }, right: Counter { count: 25, step: 5 } }\n25\n30\n25\n"
    );
}

/// 10 reals do not fit the registers a function gives values back in, on
/// any machine.
#[test]
fn a_big_struct_and_an_empty_one_pass_through_functions() {
    let source = r"struct Ten { a: R, b: R, c: R, d: R, e: R, f: R, g: R, h: R, i: R, j: R }
struct Empty {}
struct Wrap { before: Empty, value: R, after: Empty }

fn ten(base: R) -> Ten {
    Ten { a: base, b: base + 1, c: base + 2, d: base + 3, e: base + 4, f: base + 5, g: base + 6, h: base + 7, i: base + 8, j: base + 9 }
}

fn sum(t: Ten) -> R {
    t.a + t.b + t.c + t.d + t.e + t.f + t.g + t.h + t.i + t.j
}

impl Ten {
    fn shift() -> Ten { a = a + 100; j = j + 100; self }
}

fn main() {
    print(sum(ten(1)));
    print(ten(0).j);
    var t = ten(0);
    print(t.shift().a + t.j);
    let empty = Empty {};
    print(empty);
    print(Wrap { before: empty, value: 7, after: Empty {} });
}
";
    assert_eq!(
        run(source),
        "55\n9\n209\nEmpty {}\nWrap { before: Empty {}, value: 7, after: Empty {} }\n"
    );
}

#[test]
fn a_wrong_struct_is_refused() {
    assert_eq!(
        error("fn f(p: Pont) -> R {\n    1\n}\n"),
        "main.math:1:9: unknown type `Pont`"
    );
    assert_eq!(
        error("struct Node { value: R, next: Node }\n"),
        "main.math:1:25: a struct cannot hold itself, but `Node` holds itself through this field"
    );
    assert_eq!(
        error("struct A { b: B }\nstruct B { a: A }\n"),
        "main.math:1:12: a struct cannot hold itself, but `A` holds itself through this field"
    );
    assert_eq!(
        error("struct A { x: R, x: R }\n"),
        "main.math:1:18: field `x` is used twice"
    );
    assert_eq!(
        error("struct A {}\nstruct A {}\n"),
        "main.math:2:8: struct `A` is defined twice"
    );
    assert_eq!(
        point_error("fn main() {\n    print(Point { x: 1 });\n}\n"),
        "main.math:4:11: missing field `y` of `Point`"
    );
    assert_eq!(
        point_error("fn main() {\n    print(Point { x: 1, z: 2 });\n}\n"),
        "main.math:4:25: `Point` has no field `z`"
    );
    assert_eq!(
        point_error("fn main() {\n    print(Point { x: 1, x: 2 });\n}\n"),
        "main.math:4:25: field `x` is given twice"
    );
    assert_eq!(
        point_error("fn main() {\n    print(Pont { x: 1 });\n}\n"),
        "main.math:4:11: unknown struct `Pont`"
    );
    assert_eq!(
        point_error("fn f(p: Point) -> R {\n    p.z\n}\n"),
        "main.math:4:7: `Point` has no field `z`"
    );
    assert_eq!(
        point_error("fn f(a: R) -> R {\n    a.x\n}\n"),
        "main.math:4:7: a number has no fields"
    );
}

#[test]
fn a_value_of_the_wrong_type_is_refused() {
    assert_eq!(
        point_error("fn f(p: Point) -> R {\n    p + 1\n}\n"),
        "main.math:4:5: a number is needed here, but this is a `Point`"
    );
    assert_eq!(
        point_error("fn f(p: Point) -> R {\n    1\n}\n\nfn main() {\n    print(f(2));\n}\n"),
        "main.math:8:13: a `Point` is needed here, but this is a number"
    );
    assert_eq!(
        point_error("fn f() -> Point {\n    1\n}\n"),
        "main.math:4:5: `f` must give a `Point`, but this is a number"
    );
    assert_eq!(
        point_error("fn f() -> Point {\n}\n"),
        "main.math:4:1: `f` must give a `Point`, but its body ends without a value"
    );
    assert_eq!(
        point_error("fn f(p: Point) {\n    p\n}\n"),
        "main.math:4:5: `f` gives no value, end this line with `;` or add `-> Point`"
    );
    assert_eq!(
        point_error("fn main() {\n    let p: Point = 3;\n}\n"),
        "main.math:4:20: `p` is declared as a `Point`, but this is a number"
    );
    assert_eq!(
        point_error("fn main() {\n    var p = Point { x: 1, y: 2 };\n    p.x = p;\n}\n"),
        "main.math:5:11: a number is needed here, but this is a `Point`"
    );
    assert_eq!(
        error("fn main() {\n    let a = print(1);\n}\n"),
        "main.math:2:13: this call gives no value, but a value is needed here"
    );
}

#[test]
fn a_name_that_must_not_change_is_refused() {
    assert_eq!(
        error("fn main() {\n    let a = 1;\n    a = 2;\n}\n"),
        "main.math:3:5: `a` is a constant, declare it with `var` to change it"
    );
    assert_eq!(
        error("fn f(a: R) {\n    a = 2;\n}\n"),
        "main.math:2:5: `a` is a parameter and cannot change"
    );
    assert_eq!(
        point_error("fn main() {\n    let p = Point { x: 1, y: 2 };\n    p.x = 2;\n}\n"),
        "main.math:5:7: `p` is a constant, declare it with `var` to change it"
    );
    assert_eq!(
        error("fn f() -> R {\n    1\n}\n\nfn main() {\n    f() = 2;\n}\n"),
        "main.math:6:9: only a `var` or a field of it can get a new value"
    );
    assert_eq!(
        error("fn main() {\n    let a = 1;\n    var a = 2;\n}\n"),
        "main.math:3:9: `a` is already defined in this function"
    );
    assert_eq!(
        error("fn main() {\n    print(a);\n    let a = 1;\n}\n"),
        "main.math:2:11: unknown variable `a`"
    );
    assert_eq!(
        error("fn main() {\n    let a 1;\n}\n"),
        "main.math:2:11: expected `:` or `=`, found `1`"
    );
}

#[test]
fn a_wrong_method_is_refused() {
    let counter = "struct Counter { count: R }
impl Counter {
    fn bump_twice() { bump(); bump(); }
    fn bump() { count = count + 1; }
    fn peek() -> R { count }
}
";
    let refused = |rest: &str| error(&format!("{counter}{rest}"));
    assert_eq!(
        refused("fn main() {\n    let c = Counter { count: 0 };\n    c.bump();\n}\n"),
        "main.math:9:7: `bump` changes its struct in line 4, so `c` has to be a `var`"
    );
    // A method that only calls a changing one changes its struct too.
    assert_eq!(
        refused("fn main() {\n    let c = Counter { count: 0 };\n    c.bump_twice();\n}\n"),
        "main.math:9:7: `bump_twice` changes its struct in line 3, so `c` has to be a `var`"
    );
    assert_eq!(
        refused("fn main() {\n    Counter { count: 0 }.bump();\n}\n"),
        "main.math:8:26: `bump` changes its struct in line 4 and can only be called on a `var`"
    );
    assert_eq!(
        refused("fn f(c: Counter) {\n    c.bump();\n}\n"),
        "main.math:8:7: `bump` changes its struct in line 4, and `c` is a parameter, which cannot change"
    );
    assert_eq!(
        refused("impl Counter {\n    fn peek() -> R { 1 }\n}\n"),
        "main.math:8:8: method `peek` is defined twice for `Counter`"
    );
    assert_eq!(
        refused("fn main() {\n    var c = Counter { count: 0 };\n    c.go();\n}\n"),
        "main.math:9:7: `Counter` has no method `go`"
    );
    assert_eq!(
        refused("fn main() {\n    var c = Counter { count: 0 };\n    c.peek(1);\n}\n"),
        "main.math:9:7: wrong number of arguments for `peek`: 0 needed, 1 given"
    );
    assert_eq!(
        refused("fn main() {\n    print(count);\n}\n"),
        "main.math:8:11: unknown variable `count`"
    );
    assert_eq!(
        error("fn main() {\n    print(self);\n}\n"),
        "main.math:2:11: `self` is only known inside a method"
    );
    assert_eq!(
        error("fn main() {\n    print(1.go());\n}\n"),
        "main.math:2:13: a number has no methods"
    );
    assert_eq!(
        error("impl R {\n}\n"),
        "main.math:1:6: `R` is built in and cannot have methods"
    );
    assert_eq!(
        error("impl Pont {\n}\n"),
        "main.math:1:6: unknown struct `Pont`"
    );
}

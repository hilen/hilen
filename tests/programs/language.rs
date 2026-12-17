use super::{POINT, error, point_error, run};

#[test]
fn a_name_outside_a_function_is_a_constant() {
    let source = r"HALF = 0.5
QUARTER: F64 = HALF / 2
START = Point { x: 1 y: HALF }

Point {
    shifted { Point { x: x + HALF y: y + QUARTER } }
}

main {
    print(QUARTER)
    print(START)
    print(START.shifted)
    print(2 * PI)
    half = 3
    print(half)
}
";
    assert_eq!(
        run(&format!("{POINT}{source}")),
        "0.25\nPoint { x: 1 y: 0.5 }\nPoint { x: 1.5 y: 0.75 }\n6.283185307179586\n3\n"
    );
}

#[test]
fn a_wrong_constant_is_refused() {
    assert_eq!(error("A: F64 1\n"), "main.hl:1:8: expected `=`, found `1`");
    assert_eq!(
        error("A = 1\nA = 2\n"),
        "main.hl:2:1: constant `A` is defined twice"
    );
    // A constant sees only the ones above it.
    assert_eq!(error("A = B\nB = 1\n"), "main.hl:1:5: unknown name `B`");
    assert_eq!(
        point_error("A: Point = 1\n"),
        "main.hl:3:12: `A` is declared as a `Point`, but this is an `I64`"
    );
    assert_eq!(
        error("A = print(1)\n"),
        "main.hl:1:5: this call gives no value, but a value is needed here"
    );
    // A constant never gets a new value.
    assert_eq!(
        error("A = 1\n\nmain {\n    A = 2\n}\n"),
        "main.hl:4:5: `A` is a constant and cannot change"
    );
    assert_eq!(
        error("A = if 1 < 2 { a = 1 a } else { 2 }\n"),
        "main.hl:1:16: the value of a constant cannot declare a name"
    );
}

/// A number constant whose value C computes while it compiles is a
/// constant of the C, also one a function above it reads, one with the name
/// of a macro of a header of C and one that reads another one. A constant
/// that calls a function is computed where its name stands.
#[test]
fn a_number_constant_is_a_constant_of_the_c() {
    let source = r"main {
    print(SIZE_MAX)
    print(INT8_MIN)
    print(STEPS)
    print(ROOT)
    print(HALF_ROOT)
}

SIZE_MAX = -1.5
INT8_MIN: F64 = 2 * SIZE_MAX
STEPS = 7
ROOT = sqrt(2)
HALF_ROOT = ROOT / 2
";
    assert_eq!(
        run(source),
        "-1.5\n-3\n7\n1.4142135623730951\n0.7071067811865476\n"
    );
}

/// The value of a constant can call a function, also one that stands below
/// it and one whose result is read from its body.
#[test]
fn a_constant_can_call_a_function() {
    let source = r"START = origin
FAR = 2 * reach

reach { START.x + 10 }

origin { Point { x: 1 y: 2 } }

main {
    print(START)
    print(FAR)
}
";
    assert_eq!(
        run(&format!("{POINT}{source}")),
        "Point { x: 1 y: 2 }\n22\n"
    );
}

/// A struct with operators, and a number left of it.
const VECTOR: &str = "V { x: F64 y: F64 }

V {
    + V { V { x: x + a.x y: y + a.y } }
    * F64 { V { x: x * a y: y * a } }
    * V { x * a.x + y * a.y }
    - { V { x: -x y: -y } }
}

F64 {
    * V { a * self }
}
";

#[test]
fn an_operator_calls_the_method_of_its_2_types() {
    let source = r"main {
    u = V { x: 1 y: 2 }
    v = V { x: 3 y: 4 }
    print(u + v)
    print(u * 2)
    print(2 * u)
    print(u * v)
    print(-u + v * 2)
}
";
    assert_eq!(
        run(&format!("{VECTOR}{source}")),
        "V { x: 4 y: 6 }\nV { x: 2 y: 4 }\nV { x: 2 y: 4 }\n11\nV { x: 5 y: 6 }\n"
    );
}

#[test]
fn a_wrong_operator_is_refused() {
    let refused = |rest: &str| error(&format!("{VECTOR}{rest}"));
    let main = |line: &str| {
        refused(&format!(
            "main {{\n    v = V {{ x: 1 y: 2 }}\n    {line}\n}}\n"
        ))
    };
    assert_eq!(
        main("print(v - v)"),
        "main.hl:15:13: `-` is not defined for a `V` and a `V`"
    );
    assert_eq!(
        main("print(v + 1)"),
        "main.hl:15:13: `+` is not defined for a `V` and an `I64`"
    );
    assert_eq!(
        main("print(1 + v)"),
        "main.hl:15:13: `+` is not defined for an `I64` and a `V`"
    );
    assert_eq!(
        main("print(-print(1))"),
        "main.hl:15:12: this call gives no value, but a number is needed here"
    );
    assert_eq!(
        point_error("main {\n    print(-Point { x: 1 y: 2 })\n}\n"),
        "main.hl:4:11: `-` is not defined for a `Point`"
    );
    assert_eq!(
        refused("V {\n    + V {\n        a\n    }\n}\n"),
        "main.hl:14:5: `+` is defined twice for these types"
    );
    assert_eq!(
        refused("V {\n    + {\n        self\n    }\n}\n"),
        "main.hl:14:5: `+` stands between 2 values, so it takes the right one as its 1 parameter"
    );
    assert_eq!(
        refused("F64 {\n    + F64 {\n        a\n    }\n}\n"),
        "main.hl:14:5: `+` of numbers is built in and cannot be defined"
    );
    assert_eq!(
        error("+ F64 {\n    a\n}\n"),
        "main.hl:1:1: `+` can only be defined as a method of a struct"
    );
}

#[test]
fn an_if_runs_1_of_its_blocks() {
    let source = r"sign F64 {
    if a < 0 { -1 } else if a == 0 { 0 } else { 1 }
}

factorial F64 {
    if a <= 1 { 1 } else { a * factorial(a - 1) }
}

main {
    print(sign(-5))
    print(sign(0))
    print(sign(7))
    print(factorial(10))
    total = 0
    zero = 0
    if total == zero { total = 5 }
    if total != 5 { total = 100 } else { total = total + 1 }
    print(total)
    p = if total >= 6 { Point { x: 1 y: 2 } } else { Point { x: 3 y: 4 } }
    print(p)
    if p.x > 0 {
        inner = 10
        print(inner)
    }
    inner = 20
    print(inner)
    print(if 2 > 1 { 1 } else { 2 } + 10)
}
";
    assert_eq!(
        run(&format!("{POINT}{source}")),
        "-1\n0\n1\n3628800\n6\nPoint { x: 1 y: 2 }\n10\n20\n11\n"
    );
}

#[test]
fn a_wrong_if_is_refused() {
    let main = |lines: &str| point_error(&format!("main {{\n{lines}}}\n"));
    assert_eq!(
        main("    x = 1\n    if x { print(1) }\n"),
        "main.hl:5:8: a `Bool` is needed here, but this is an `I64`"
    );
    assert_eq!(
        point_error("f -> F64 {\n    if 1 < 2 { 1 }\n}\n"),
        "main.hl:4:16: an `if` with no `else` gives no value, end this line with `;` or add an `else`"
    );
    assert_eq!(
        main("    p = Point { x: 1 y: 2 }\n    print(if 1 < 2 { 1 } else { p })\n"),
        "main.hl:5:33: this `else` gives a `Point`, but its `if` gives an `I64`"
    );
    assert_eq!(
        main("    p = Point { x: 1 y: 2 }\n    if p < 1 { print(1) }\n"),
        "main.hl:5:8: `<` puts in order 2 numbers, 2 texts or 2 values whose type has its own `<`, but this is a `Point`"
    );
    // A name of a block ends with the block.
    assert_eq!(
        main("    if 1 < 2 { x = 1 print(x) }\n    print(x)\n"),
        "main.hl:5:11: unknown name `x`"
    );
    // The value of an `if` with more code behind it is taken by nothing.
    assert_eq!(
        run("main {\n    if 1 < 2 { 1 } else { 2 }\n    print(3)\n}\n"),
        "3\n"
    );
    assert_eq!(
        point_error("f -> F64 {\n    if 1 < 2 { print(1) }\n}\n"),
        "main.hl:4:5: `f` must give a `F64`, but this `if` gives no value"
    );
}

/// No statement ends with a `;`, a line break ends it. A `;` stands only
/// behind the last value of a block, which the block then does not give.
#[test]
fn a_semicolon_only_drops_the_last_value_of_a_block() {
    let source = r"Counter { count: F64 }

Counter {
    next {
        count = count + 1
        count
    }
    bump {
        next;
    }
}

twice F64 = 2 * a

main {
    c = Counter { count: 0 }
    c.bump()
    c.next
    d = c.count
    -d
    print(c.next + twice(d))
    twice(1);
}
";
    assert_eq!(run(source), "7\n");
    let only =
        "a `;` stands only behind the last value of a block, which the block then does not give";
    assert_eq!(
        error("main {\n    x = 1;\n    print(x)\n}\n"),
        format!("main.hl:2:10: {only}")
    );
    assert_eq!(
        error("main {\n    x = 1\n    x = 2;\n}\n"),
        format!("main.hl:3:10: {only}")
    );
    assert_eq!(
        error("main {\n    print(1);\n    print(2)\n}\n"),
        format!("main.hl:2:13: {only}")
    );
    assert_eq!(error("X = 1;\n"), format!("main.hl:1:6: {only}"));
    assert_eq!(
        error("double F64 = 2 * a;\n"),
        format!("main.hl:1:19: {only}")
    );
    // A call that gives nothing has no value to drop.
    assert_eq!(
        error("main {\n    print(1);\n}\n"),
        "main.hl:2:13: this gives no value, so no `;` stands behind it"
    );
    // An operator at the start of a line goes on with nothing of the line above.
    assert_eq!(
        error("main {\n    x = 1\n    + 2\n}\n"),
        "main.hl:3:5: expected a number, a name or `(`, found `+`"
    );
}

#[test]
fn the_circle_program_runs() {
    assert_eq!(
        run(r"TAU = 2 * PI

area F64 = PI * a^2

around F64 = TAU * a

main {
    print(area(1))
    print(around(1))
    print(area(2) / around(2))
}
"),
        "3.141592653589793\n6.283185307179586\n1\n"
    );
}

#[test]
fn the_factorial_program_runs() {
    assert_eq!(
        run(
            r"factorial F64 = if a <= 1 { 1 } else { a * factorial(a - 1) }

sign F64 {
    if a < 0 {
        -1
    } else if a == 0 {
        0
    } else {
        1
    }
}

main {
    print(factorial(5))
    print(sign(-3))
    count = 0
    if sign(7) == 1 {
        count++
    }
    print(count)
}
"
        ),
        "120\n-1\n1\n"
    );
}

/// `total += 2` is `total = total + 2`, and `total++` adds 1. Both are
/// statements like a `=`, so a block that ends with one gives nothing.
#[test]
fn a_name_gets_a_new_value_from_its_old_one() {
    let source = r"Counter { count: F64 step: F64 }

Counter {
    bump { count += step }
    tick { count++ }
    next { count++ count }
}

main {
    total = 1
    total += 2 * 3
    total++
    print(total)
    c = Counter { count: 0 step: 5 }
    c.bump()
    c.tick()
    c.count += 10
    c.step++
    print(c)
    print(c.next)
    z = 1 + 2i
    z += 1
    z++
    z += 3i
    print(z)
}
";
    assert_eq!(
        run(source),
        "8\nCounter { count: 16 step: 6 }\n17\nC { r: 3 i: 5 }\n"
    );
}

#[test]
fn a_wrong_new_value_from_the_old_one_is_refused() {
    let main = |line: &str| error(&format!("main {{\n    x = 1\n    {line}\n}}\n"));
    // The name has to be there, `+=` and `++` start none.
    assert_eq!(
        error("main {\n    total += 1\n}\n"),
        "main.hl:2:5: unknown name `total`"
    );
    assert_eq!(
        error("main {\n    total++\n}\n"),
        "main.hl:2:5: unknown name `total`"
    );
    assert_eq!(
        error("A = 1\n\nmain {\n    A += 1\n}\n"),
        "main.hl:4:5: `A` is a constant and cannot change"
    );
    assert_eq!(
        main("1++"),
        "main.hl:3:6: only a variable or a field of it can get a new value"
    );
    // The sum has to be of the type the name holds.
    assert_eq!(
        point_error("main {\n    p = Point { x: 1 y: 2 }\n    p++\n}\n"),
        "main.hl:5:6: `+` is not defined for a `Point` and an `I64`"
    );
    assert_eq!(
        error(
            "V { x: F64 }\nV {\n    + F64 = x + a\n}\n\nmain {\n    v = V { x: 1 }\n    v += 1\n}\n"
        ),
        "main.hl:8:7: a `V` is needed here, but `+` gives an `F64`"
    );
    // Both are statements and give no value, and `++` stands only behind
    // what it changes.
    assert_eq!(
        main("print(x++)"),
        "main.hl:3:12: expected `,` or `)`, found `++`"
    );
    assert_eq!(
        main("y = x += 1"),
        "main.hl:3:11: expected a number, a name or `(`, found `+=`"
    );
    assert_eq!(
        main("++x"),
        "main.hl:3:5: expected a number, a name or `(`, found `++`"
    );
    assert_eq!(
        main("x++;"),
        "main.hl:3:8: a `;` stands only behind the last value of a block, which the block then does not give"
    );
}

#[test]
fn folded_reflection_selects_the_only_checked_branch() {
    let source = r#"Point { x: I64 y: I64 }

main {
    Point.type {
        Struct(info) {
            label = " " + info.name + " "
            n = info.fields.count * 3 - 1
            if label.trim.starts_with("Po") and 0 < n < 6 {
                print("{info.name} {n} {-n}")
            } else {
                print(missing)
            }
        }
        _ {}
    }
}
"#;
    assert_eq!(run(source), "Point 5 -5\n");
}

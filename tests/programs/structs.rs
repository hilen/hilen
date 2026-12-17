use std::fs::read_to_string;

use super::{POINT, build, error, point_error, run};

#[test]
fn grouped_methods_can_use_constants_closures_and_later_functions() {
    let source = r"BASE = 2
STEP = BASE + 1

Counter { count: I64 }

Counter {
    static start -> Counter = Counter { count: STEP }

    next = advance(count)

    add I64 {
        step = count
        plus: I64 -> I64 = a + step
        plus(a)
    }
}

Other { value: I64 }

advance I64 = a + 1

main {
    counter = Counter.start
    print(counter.next)
    print(counter.add(4))
}
";
    assert_eq!(run(source), "4\n7\n");
    let (dir, output) = build(source);
    assert!(output.status.success());
    let c = read_to_string(dir.path().join("target/.c/main/main.c")).unwrap();
    let group = c.split_once("} Counter;").unwrap().1;
    let group = group.split_once("typedef struct Other").unwrap().0;
    assert!(group.contains("Counter_start() {"), "{c}");
    assert!(group.contains("Counter_next(const Counter *self) {"), "{c}");
    assert!(group.contains("Counter_add(const Counter *self,"), "{c}");
}

#[test]
fn read_only_methods_take_the_address_of_a_place_or_temporary() {
    let source = r"Point { x: I64 }

Point {
    double = x * 2
    triple = self.double + x
}

make I64 -> Point = Point { x: a }

main {
    points = [make(2)]
    print(points[0].triple)
    print(make(3).double)
    print(Point { x: 4 }.double)
}
";
    assert_eq!(run(source), "6\n6\n8\n");
    let (dir, output) = build(source);
    assert!(output.status.success());
    let c = read_to_string(dir.path().join("target/.c/main/main.c")).unwrap();
    assert!(c.contains("Point_double(const Point *self)"), "{c}");
    assert!(c.contains("Point_double(self)"), "{c}");
}

#[test]
fn struct_operators_read_the_receiver_in_calls_and_collections() {
    let source = r"Key { id: I64 }

Key {
    == Key = id == a.id
    < Key = id < a.id
    hash -> U64 = U64(id)
}

main {
    first = Key { id: 1 }
    last = Key { id: 2 }
    print(first < last)
    print(first == last)
    print([last first].sorted[0].id)
    names = [first: 7]
    print(names[first])
}
";
    assert_eq!(run(source), "true\nfalse\n1\n7\n");
    let (dir, output) = build(source);
    assert!(output.status.success());
    let c = read_to_string(dir.path().join("target/.c/main/main.c")).unwrap();
    for head in [
        "hash_Key(const Key *value)",
        "same_Key(const Key *one, const Key *other)",
        "order_Key(const Key *one, const Key *other)",
    ] {
        assert!(c.contains(head), "{head} is missing in {c}");
    }
}

#[test]
fn the_point_program_runs() {
    assert_eq!(
        run(r"Point {
    x: F64
    y: F64
}

Line {
    from: Point
    to: Point
}

Point {
    length = sqrt(x^2 + y^2)

    move_by(dx: F64, dy: F64) {
        x += dx
        y += dy
    }
}

Point {
    + Point = Point { x: x + a.x y: y + a.y }
    - Point = Point { x: x - a.x y: y - a.y }
}

Line {
    length = (to - from).length
}

origin = Point { x: 0 y: 0 }

ORIGIN = Point { x: 0 y: 0.4324234 }

main {
    start = origin
    end = Point { x: 3 y: 4 }
    print(end.length)
    end.move_by(3, 4)
    line = Line { from: start to: end }
    print(line.length)
    print(line)
    print(ORIGIN)
}
"),
        "5\n10\nLine { from: Point { x: 0 y: 0 } to: Point { x: 6 y: 8 } }\nPoint { x: 0 y: 0.4324234 }\n"
    );
}

/// A field is a name, a `:` and a type, so nothing stands between 2
/// fields. The same holds for the values of a struct value.
#[test]
fn a_struct_has_no_commas() {
    let source = "Point {\n    x: F64\n    y: F64\n}\n\nLine { from: Point to: Point }\n\nmain {\n    print(Line { from: Point { x: 1 y: 2 } to: Point { x: 3 y: 4 } })\n}\n";
    assert_eq!(
        run(source),
        "Line { from: Point { x: 1 y: 2 } to: Point { x: 3 y: 4 } }\n"
    );
    let fields = "the fields of a struct have no `,` between them";
    assert_eq!(
        error("Point { x: F64, y: F64 }\n"),
        format!("main.hl:1:15: {fields}")
    );
    assert_eq!(
        error("Point {\n    x: F64,\n}\n"),
        format!("main.hl:2:11: {fields}")
    );
    assert_eq!(
        point_error("main {\n    print(Point { x: 1, y: 2 })\n}\n"),
        "main.hl:4:23: the values of a struct have no `,` between them"
    );
    assert_eq!(
        error("Point {\n    x: F64\n    5\n}\n"),
        "main.hl:3:5: expected a field name, found `5`"
    );
    assert_eq!(
        point_error("main {\n    print(Point { x: 1 2 })\n}\n"),
        "main.hl:4:24: expected a field name or `}`, found `2`"
    );
}

#[test]
fn a_struct_holds_reals_and_other_structs() {
    let source = r"main {
    print(Line { to: Point { y: 4 x: 3 } from: Point { x: 1 y: 2 } }.from.x)
    print(corner.to.y)
    print(Point { x: 5 y: 6 }.y)
    print(corner)
}

corner {
    Line { from: Point { x: 1 y: 2 } to: Point { x: 3 y: 4 } }
}
";
    assert_eq!(
        run(&format!("{POINT}{source}")),
        "1\n4\n6\nLine { from: Point { x: 1 y: 2 } to: Point { x: 3 y: 4 } }\n"
    );
}

#[test]
fn a_name_of_a_function_can_get_a_new_value() {
    let source = r"main {
    n = 2
    total: F64 = n * 10
    total = total + 1
    print(total)
    p = Point { x: 1 y: 2 }
    q: Point = p
    p.x = 5
    p = Point { x: p.x + 1 y: p.y }
    print(p)
    print(q)
    line = Line { from: p to: q }
    line.to.x = 9
    line.from = Point { x: 7 y: 8 }
    print(line)
}
";
    assert_eq!(
        run(&format!("{POINT}{source}")),
        "21\nPoint { x: 6 y: 2 }\nPoint { x: 1 y: 2 }\nLine { from: Point { x: 7 y: 8 } to: Point { x: 9 y: 2 } }\n"
    );
}

#[test]
fn a_method_reads_its_struct_by_bare_names() {
    let source = r"Point {
    sum { x + y }
    double_sum { 2 * sum }
    scaled F64 { Point { x: x * a y: y * a } }
    same { self }
    with_x F64 { Point { x: a y: self.y } }
    plus Point { Point { x: x + a.x y: y + a.y } }
}

Line {
    sum { from.sum + to.sum }
}

total Point { a.sum }

main {
    p = Point { x: 1 y: 2 }
    print(p.sum)
    print(p.double_sum)
    print(p.scaled(10))
    print(p.same.with_x(7))
    print(p.plus(p.scaled(2)).sum)
    print(total(p.scaled(2)))
    print(Line { from: p to: p.scaled(3) }.sum)
}
";
    assert_eq!(
        run(&format!("{POINT}{source}")),
        "3\n6\nPoint { x: 10 y: 20 }\nPoint { x: 7 y: 2 }\n9\n6\n12\n"
    );
}

/// No word marks a method that changes its struct, the compiler reads it
/// from the body. `bump_right` stands above the method that makes it one.
#[test]
fn a_method_that_changes_its_struct_changes_the_var_it_is_called_on() {
    let source = r"Counter { count: F64 step: F64 }
Pair { left: Counter right: Counter }

Pair {
    bump_right { right.bump() }
    total { left.count + right.count }
}

Counter {
    bump { count = count + step }
    bump_twice { bump() self.bump() count }
    reset { self = Counter { count: 0 step: step } }
    next { copy = self copy.bump() copy }
}

main {
    c = Counter { count: 0 step: 5 }
    c.bump()
    print(c.count)
    print(c.bump_twice)
    print(c)
    pair = Pair { left: c right: c }
    pair.right.bump()
    pair.bump_right()
    print(pair.left.count)
    pair.left.reset()
    print(pair)
    fixed = pair
    print(fixed.total)
    print(fixed.right.next.count)
    print(fixed.right.count)
}
";
    assert_eq!(
        run(source),
        "5\n15\nCounter { count: 15 step: 5 }\n15\nPair { left: Counter { count: 0 step: 5 } right: Counter { count: 25 step: 5 } }\n25\n30\n25\n"
    );
}

/// The last value of `bump_twice` is a call that changes the struct too.
/// The struct that goes back to the caller has to be the one after it.
#[test]
fn a_method_that_ends_with_a_changing_call_gives_the_changed_struct_back() {
    let source = r"Counter { count: F64 }

Counter {
    bump { count = count + 1 count }
    bump_twice { bump bump }
}

main {
    c = Counter { count: 0 }
    print(c.bump_twice)
    print(c.count)
}
";
    assert_eq!(run(source), "2\n2\n");
}

/// Inside a method a bare call is the method of the same name only when
/// its count of values fits. So `double(v)` is the function here, the bare
/// `double` is the method, and the method `exp` of `C` can call the `exp`
/// of the C library.
#[test]
fn a_bare_call_in_a_method_takes_the_function_when_only_its_count_fits() {
    let source = r"Wrap { v: F64 }

double F64 { 2 * a }

Wrap {
    double { double(v) }
    twice { double }
}

main {
    w = Wrap { v: 4 }
    print(w.double)
    print(w.twice)
}
";
    assert_eq!(run(source), "8\n8\n");
}

/// 10 reals do not fit the registers a function gives values back in, on
/// any machine.
#[test]
fn a_big_struct_and_an_empty_one_pass_through_functions() {
    let source = r"Ten { a: F64 b: F64 c: F64 d: F64 e: F64 f: F64 g: F64 h: F64 i: F64 j: F64 }
Empty {}
Wrap { before: Empty value: F64 after: Empty }

ten F64 {
    Ten { a: a b: a + 1 c: a + 2 d: a + 3 e: a + 4 f: a + 5 g: a + 6 h: a + 7 i: a + 8 j: a + 9 }
}

sum Ten {
    a.a + a.b + a.c + a.d + a.e + a.f + a.g + a.h + a.i + a.j
}

Ten {
    shift { a = a + 100 j = j + 100 self }
}

main {
    print(sum(ten(1)))
    print(ten(0).j)
    t = ten(0)
    print(t.shift.a + t.j)
    empty = Empty {}
    print(empty)
    print(Wrap { before: empty value: 7 after: Empty {} })
}
";
    assert_eq!(
        run(source),
        "55\n9\n209\nEmpty {}\nWrap { before: Empty {} value: 7 after: Empty {} }\n"
    );
}

#[test]
fn a_wrong_struct_is_refused() {
    assert_eq!(
        error("f Pont {\n    1\n}\n"),
        "main.hl:1:3: unknown type `Pont`"
    );
    assert_eq!(
        error("Node { value: F64 next: Node }\n"),
        "main.hl:1:19: a struct cannot hold itself, but `Node` holds itself through this field"
    );
    assert_eq!(
        error("A { b: B }\nB { a: A }\n"),
        "main.hl:1:5: a struct cannot hold itself, but `A` holds itself through this field"
    );
    assert_eq!(
        error("A { x: F64 x: F64 }\n"),
        "main.hl:1:12: field `x` is used twice"
    );
    assert_eq!(
        error("A {}\nA {}\n"),
        "main.hl:2:1: struct `A` is defined twice"
    );
    assert_eq!(
        point_error("main {\n    print(Point { x: 1 })\n}\n"),
        "main.hl:4:11: missing field `y` of `Point`"
    );
    assert_eq!(
        point_error("main {\n    print(Point { x: 1 z: 2 })\n}\n"),
        "main.hl:4:24: `Point` has no field `z`"
    );
    assert_eq!(
        point_error("main {\n    print(Point { x: 1 x: 2 })\n}\n"),
        "main.hl:4:24: field `x` is given twice"
    );
    assert_eq!(
        point_error("main {\n    print(Pont { x: 1 })\n}\n"),
        "main.hl:4:11: unknown struct `Pont`"
    );
    assert_eq!(
        point_error("f Point {\n    a.z\n}\n"),
        "main.hl:4:7: `Point` has no field and no method `z`"
    );
    assert_eq!(
        point_error("f F64 {\n    a.x\n}\n"),
        "main.hl:4:7: a number has no fields"
    );
}

#[test]
fn a_value_of_the_wrong_type_is_refused() {
    assert_eq!(
        point_error("f Point {\n    a + 1\n}\n"),
        "main.hl:4:7: `+` is not defined for a `Point` and an `I64`"
    );
    assert_eq!(
        point_error("f Point {\n    1\n}\n\nmain {\n    print(f(2))\n}\n"),
        "main.hl:8:13: a `Point` is needed here, but this is an `I64`"
    );
    assert_eq!(
        point_error("f -> Point {\n    1\n}\n"),
        "main.hl:4:5: `f` must give a `Point`, but this is an `I64`"
    );
    assert_eq!(
        point_error("f -> Point {\n}\n"),
        "main.hl:4:1: `f` must give a `Point`, but its body ends without a value"
    );
    assert_eq!(
        point_error("main {\n    Point { x: 1 y: 2 }\n}\n"),
        "main.hl:4:5: `main` can only give a `U8` exit code, end this line with `;` to discard the value"
    );
    assert_eq!(
        point_error("main {\n    p: Point = 3\n}\n"),
        "main.hl:4:16: `p` is declared as a `Point`, but this is an `I64`"
    );
    assert_eq!(
        point_error("main {\n    p = Point { x: 1 y: 2 }\n    p.x = p\n}\n"),
        "main.hl:5:11: an `F64` is needed here, but this is a `Point`"
    );
    assert_eq!(
        error("main {\n    x = print(1)\n}\n"),
        "main.hl:2:9: this call gives no value, but a value is needed here"
    );
}

#[test]
fn a_name_that_must_not_change_is_refused() {
    // A name gets its first value with `=` and no word in front, and a
    // new one the same way. A function of its name is hidden by it.
    assert_eq!(
        run("f {\n    1\n}\n\nmain {\n    x = 1\n    x = x + f\n    f = 5\n    print(x + f)\n}\n"),
        "7\n"
    );
    assert_eq!(
        error("Box { v: F64 }\n\nF64 {\n    * Box {\n        self = 2\n        a\n    }\n}\n"),
        "main.hl:5:9: `self` is the number of its method and cannot change"
    );
    assert_eq!(
        point_error("origin = Point { x: 0 y: 0 }\n\nmain {\n    origin.x = 2\n}\n"),
        "main.hl:6:14: only a variable or a field of it can get a new value"
    );
    assert_eq!(
        error("main {\n    x = 1\n    x: F64 = 2\n}\n"),
        "main.hl:3:5: `x` is already defined in this function"
    );
    assert_eq!(
        error("main {\n    x = 1\n    x = Empty {}\n}\n\nEmpty {}\n"),
        "main.hl:3:9: an `I64` is needed here, but this is a `Empty`"
    );
    assert_eq!(
        error("main {\n    print(x)\n    x = 1\n}\n"),
        "main.hl:2:11: unknown name `x`"
    );
}

#[test]
fn a_wrong_method_is_refused() {
    let counter = "Counter { count: F64 }
Counter {
    bump_twice { bump() bump() }
    bump { count = count + 1 }
    peek { count }
}
";
    let refused = |rest: &str| error(&format!("{counter}{rest}"));
    assert_eq!(
        refused("main {\n    Counter { count: 0 }.bump()\n}\n"),
        "main.hl:8:26: `bump` changes its struct in line 4 and can only be called on a variable"
    );
    assert_eq!(
        refused("Counter {\n    peek { 1 }\n}\n"),
        "main.hl:8:5: method `peek` is defined twice for `Counter`"
    );
    assert_eq!(
        refused("main {\n    c = Counter { count: 0 }\n    c.go()\n}\n"),
        "main.hl:9:7: `Counter` has no method `go`"
    );
    assert_eq!(
        refused("main {\n    c = Counter { count: 0 }\n    c.peek(1)\n}\n"),
        "main.hl:9:7: wrong number of arguments for `peek`: 0 needed, 1 given"
    );
    assert_eq!(
        refused("main {\n    print(count)\n}\n"),
        "main.hl:8:11: unknown name `count`"
    );
    assert_eq!(
        error("main {\n    print(self)\n}\n"),
        "main.hl:2:11: `self` is only known inside a method"
    );
    assert_eq!(
        error("main {\n    print(1.go())\n}\n"),
        "main.hl:2:13: a number has no methods"
    );
    assert_eq!(
        error("F64 {\n    double {\n        2 * self\n    }\n}\n"),
        "main.hl:2:5: `F64` is built in and gets only operators, like `+ C { .. }`, no method with a name"
    );
    assert_eq!(
        error("Pont {\n    sum { 1 }\n}\n"),
        "main.hl:1:1: unknown struct `Pont`"
    );
}

/// The C of a file defines every struct and enum the file writes, also one
/// that no code uses yet, so the C view shows each next to its Hilen. A
/// template has no types yet and stays out.
#[test]
fn the_c_defines_a_struct_that_no_code_uses() {
    let source = "Point {\n    x: F64\n    y: F64\n}\n\nShape {\n    Circle(F64)\n    Rect(F64 F64)\n}\n\nPair {\n    first: T\n    second: T\n}\n\nmain {\n}\n";
    let (dir, output) = build(source);
    assert!(
        output.status.success(),
        "{}",
        String::from_utf8_lossy(&output.stderr)
    );
    let c = read_to_string(dir.path().join("target/.c/main/main.c")).unwrap();
    assert!(
        c.contains("typedef struct Point {\n    double x;\n    double y;\n} Point;\n"),
        "{c}"
    );
    assert!(c.contains("typedef struct Shape {\n"), "{c}");
    assert!(!c.contains("Pair"), "{c}");
}

/// A method that changes its struct gets the address of it and changes it
/// where it is, like a method of C++ or Rust. It gives back only its own
/// value.
#[test]
fn a_changing_method_gets_its_struct_by_address() {
    let source = "Point {\n    x: F64\n}\n\nPoint {\n    grow F64 {\n        x += a\n    }\n\n    grown F64 -> F64 {\n        x += a\n        x\n    }\n}\n\nmain {\n    p = Point { x: 1 }\n    p.grow(2)\n    k = p.grown(3)\n    print(k)\n    print(p.x)\n}\n";
    assert_eq!(run(source), "6\n6\n");
    let (dir, output) = build(source);
    assert!(
        output.status.success(),
        "{}",
        String::from_utf8_lossy(&output.stderr)
    );
    let c = read_to_string(dir.path().join("target/.c/main/main.c")).unwrap();
    for line in [
        "static void Point_grow(Point *self, double a) {",
        "    self->x = self->x + a;",
        "static double Point_grown(Point *self, double a) {",
        "    Point_grow(&p, 2.0);",
        "    double k = Point_grown(&p, 3.0);",
    ] {
        assert!(c.contains(line), "{line} is not in:\n{c}");
    }
    assert!(!c.contains("_gives"), "{c}");
}

#[test]
fn literal_errors_follow_the_order_of_the_values() {
    for later in ["x: 2", "absent: 2"] {
        let program = format!("main {{\n    print(Point {{ x: missing {later} }})\n}}\n");
        assert_eq!(point_error(&program), "main.hl:4:22: unknown name `missing`");
    }
}

#[test]
fn literal_fields_keep_evaluation_order_and_infer_delayed_functions() {
    let source = r#"Gate { limit: T test: T -> Bool }
Pair { first: Text second: Text }

mark Text {
    print(a)
    a
}

main {
    gate = Gate { test: a.count > 2 limit: "pear" }
    print(gate.test(gate.limit))
    p = Pair { second: mark("two") first: mark("one") }
    print(p.first)
    print(p.second)
}
"#;
    assert_eq!(run(source), "true\ntwo\none\none\ntwo\n");
}

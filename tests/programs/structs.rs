use super::{POINT, error, point_error, run};

#[test]
fn the_point_program_runs() {
    assert_eq!(
        run(r"Point {
    x: R
    y: R
}

Line {
    from: Point
    to: Point
}

Point {
    length = sqrt(x^2 + y^2)

    move_by(dx: R, dy: R) {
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
    let source = "Point {\n    x: R\n    y: R\n}\n\nLine { from: Point to: Point }\n\nmain {\n    print(Line { from: Point { x: 1 y: 2 } to: Point { x: 3 y: 4 } })\n}\n";
    assert_eq!(
        run(source),
        "Line { from: Point { x: 1 y: 2 } to: Point { x: 3 y: 4 } }\n"
    );
    let fields = "the fields of a struct have no `,` between them";
    assert_eq!(
        error("Point { x: R, y: R }\n"),
        format!("main.math:1:13: {fields}")
    );
    assert_eq!(
        error("Point {\n    x: R,\n}\n"),
        format!("main.math:2:9: {fields}")
    );
    assert_eq!(
        point_error("main {\n    print(Point { x: 1, y: 2 })\n}\n"),
        "main.math:4:23: the values of a struct have no `,` between them"
    );
    assert_eq!(
        error("Point {\n    x: R\n    5\n}\n"),
        "main.math:3:5: expected a field name, found `5`"
    );
    assert_eq!(
        point_error("main {\n    print(Point { x: 1 2 })\n}\n"),
        "main.math:4:24: expected a field name or `}`, found `2`"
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
    a = 2
    total: R = a * 10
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
    scaled R { Point { x: x * a y: y * a } }
    same { self }
    with_x R { Point { x: a y: self.y } }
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
    let source = r"Counter { count: R step: R }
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
    let source = r"Counter { count: R }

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
    let source = r"Wrap { v: R }

double R { 2 * a }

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
    let source = r"Ten { a: R b: R c: R d: R e: R f: R g: R h: R i: R j: R }
Empty {}
Wrap { before: Empty value: R after: Empty }

ten R {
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
        "main.math:1:3: unknown type `Pont`"
    );
    assert_eq!(
        error("Node { value: R next: Node }\n"),
        "main.math:1:17: a struct cannot hold itself, but `Node` holds itself through this field"
    );
    assert_eq!(
        error("A { b: B }\nB { a: A }\n"),
        "main.math:1:5: a struct cannot hold itself, but `A` holds itself through this field"
    );
    assert_eq!(
        error("A { x: R x: R }\n"),
        "main.math:1:10: field `x` is used twice"
    );
    assert_eq!(
        error("A {}\nA {}\n"),
        "main.math:2:1: struct `A` is defined twice"
    );
    assert_eq!(
        point_error("main {\n    print(Point { x: 1 })\n}\n"),
        "main.math:4:11: missing field `y` of `Point`"
    );
    assert_eq!(
        point_error("main {\n    print(Point { x: 1 z: 2 })\n}\n"),
        "main.math:4:24: `Point` has no field `z`"
    );
    assert_eq!(
        point_error("main {\n    print(Point { x: 1 x: 2 })\n}\n"),
        "main.math:4:24: field `x` is given twice"
    );
    assert_eq!(
        point_error("main {\n    print(Pont { x: 1 })\n}\n"),
        "main.math:4:11: unknown struct `Pont`"
    );
    assert_eq!(
        point_error("f Point {\n    a.z\n}\n"),
        "main.math:4:7: `Point` has no field and no method `z`"
    );
    assert_eq!(
        point_error("f R {\n    a.x\n}\n"),
        "main.math:4:7: a number has no fields"
    );
}

#[test]
fn a_value_of_the_wrong_type_is_refused() {
    assert_eq!(
        point_error("f Point {\n    a + 1\n}\n"),
        "main.math:4:7: `+` is not defined for a `Point` and a number"
    );
    assert_eq!(
        point_error("f Point {\n    1\n}\n\nmain {\n    print(f(2))\n}\n"),
        "main.math:8:13: a `Point` is needed here, but this is a number"
    );
    assert_eq!(
        point_error("f -> Point {\n    1\n}\n"),
        "main.math:4:5: `f` must give a `Point`, but this is a number"
    );
    assert_eq!(
        point_error("f -> Point {\n}\n"),
        "main.math:4:1: `f` must give a `Point`, but its body ends without a value"
    );
    assert_eq!(
        point_error("main {\n    Point { x: 1 y: 2 }\n}\n"),
        "main.math:4:5: `main` gives no value, end this line with `;`"
    );
    assert_eq!(
        point_error("main {\n    p: Point = 3\n}\n"),
        "main.math:4:16: `p` is declared as a `Point`, but this is a number"
    );
    assert_eq!(
        point_error("main {\n    p = Point { x: 1 y: 2 }\n    p.x = p\n}\n"),
        "main.math:5:11: a number is needed here, but this is a `Point`"
    );
    assert_eq!(
        error("main {\n    a = print(1)\n}\n"),
        "main.math:2:9: this call gives no value, but a value is needed here"
    );
}

#[test]
fn a_name_that_must_not_change_is_refused() {
    // A name gets its first value with `=` and no word in front, and a
    // new one the same way. A function of its name is hidden by it.
    assert_eq!(
        run("f {\n    1\n}\n\nmain {\n    a = 1\n    a = a + f\n    f = 5\n    print(a + f)\n}\n"),
        "7\n"
    );
    assert_eq!(
        error("f R {\n    a = 2\n}\n"),
        "main.math:2:5: `a` is a parameter and cannot change"
    );
    assert_eq!(
        point_error("origin = Point { x: 0 y: 0 }\n\nmain {\n    origin.x = 2\n}\n"),
        "main.math:6:14: only a variable or a field of it can get a new value"
    );
    assert_eq!(
        error("main {\n    a = 1\n    a: R = 2\n}\n"),
        "main.math:3:5: `a` is already defined in this function"
    );
    assert_eq!(
        error("main {\n    a = 1\n    a = Empty {}\n}\n\nEmpty {}\n"),
        "main.math:3:9: a number is needed here, but this is a `Empty`"
    );
    assert_eq!(
        error("main {\n    print(a)\n    a = 1\n}\n"),
        "main.math:2:11: unknown name `a`"
    );
}

#[test]
fn a_wrong_method_is_refused() {
    let counter = "Counter { count: R }
Counter {
    bump_twice { bump() bump() }
    bump { count = count + 1 }
    peek { count }
}
";
    let refused = |rest: &str| error(&format!("{counter}{rest}"));
    // A method that only calls a changing one changes its struct too.
    assert_eq!(
        refused("f Counter {\n    a.bump_twice()\n}\n"),
        "main.math:8:7: `bump_twice` changes its struct in line 3, and `a` is a parameter, which cannot change"
    );
    assert_eq!(
        refused("main {\n    Counter { count: 0 }.bump()\n}\n"),
        "main.math:8:26: `bump` changes its struct in line 4 and can only be called on a variable"
    );
    assert_eq!(
        refused("f Counter {\n    a.bump()\n}\n"),
        "main.math:8:7: `bump` changes its struct in line 4, and `a` is a parameter, which cannot change"
    );
    assert_eq!(
        refused("Counter {\n    peek { 1 }\n}\n"),
        "main.math:8:5: method `peek` is defined twice for `Counter`"
    );
    assert_eq!(
        refused("main {\n    c = Counter { count: 0 }\n    c.go()\n}\n"),
        "main.math:9:7: `Counter` has no method `go`"
    );
    assert_eq!(
        refused("main {\n    c = Counter { count: 0 }\n    c.peek(1)\n}\n"),
        "main.math:9:7: wrong number of arguments for `peek`: 0 needed, 1 given"
    );
    assert_eq!(
        refused("main {\n    print(count)\n}\n"),
        "main.math:8:11: unknown name `count`"
    );
    assert_eq!(
        error("main {\n    print(self)\n}\n"),
        "main.math:2:11: `self` is only known inside a method"
    );
    assert_eq!(
        error("main {\n    print(1.go())\n}\n"),
        "main.math:2:13: a number has no methods"
    );
    assert_eq!(
        error("R {\n    double {\n        2 * self\n    }\n}\n"),
        "main.math:2:5: `R` is built in and gets only signs, like `+ C { .. }`, no method with a name"
    );
    assert_eq!(
        error("Pont {\n    sum { 1 }\n}\n"),
        "main.math:1:1: unknown struct `Pont`"
    );
}

use super::{error, run};

const PAIR: &str = "Pair { first: T second: T }
";

/// The error of a program that starts with `PAIR`, which takes 1 line.
fn pair_error(rest: &str) -> String {
    error(&format!("{PAIR}{rest}"))
}

#[test]
fn the_templates_program_runs() {
    assert_eq!(
        run(r"square T = a * a

mid(x: T, y: T) = (x + y) / 2

Pair {
    first: T
    second: T
}

Pair {
    swapped = Pair { first: second second: first }

    + Pair = Pair { first: first + a.first second: second + a.second }

    * F64 = Pair { first: first * a second: second * a }
}

flip Pair = a.swapped

total Pair<F64> = a.first + a.second

main {
    p = Pair { first: 1 second: 2 }
    q = Pair { first: 1i second: 2 + 3i }
    print(square(3))
    print(square(I))
    print(mid(1i, 3i))
    print(flip(q))
    print(p + p)
    print(p * 2)
    print(total(p))
}
"),
        "9\nC { r: -1 i: 0 }\nC { r: 0 i: 2 }\nPair { first: C { r: 2 i: 3 } second: C { r: 0 i: 1 } }\nPair { first: 2 second: 4 }\nPair { first: 2 second: 4 }\n3\n"
    );
}

/// No word marks a template. A function that names `T` in what it takes
/// is one, and each type it is called with gets its own copy.
#[test]
fn a_function_with_t_works_for_every_type_its_body_fits() {
    let source = r"double T = a + a

twice T { double(double(a)) }

pick(x: T, y: T, first: F64) = if first > 0 { x } else { y }

power(base: T, times: F64) = if times <= 1 { base } else { base * power(base, times - 1) }

unused T = a * a + a.x

Point { x: F64 y: F64 }

Point {
    + Point = Point { x: x + a.x y: y + a.y }
}

main {
    print(double(2))
    print(double(1 + 2i))
    print(twice(Point { x: 1 y: 2 }))
    print(pick(1, 2, 0))
    print(pick(I, 2i, 1))
    print(power(2, 10))
    print(power(I, 2))
}
";
    assert_eq!(
        run(source),
        "4\nC { r: 2 i: 4 }\nPoint { x: 4 y: 8 }\n2\nC { r: 0 i: 1 }\n1024\nC { r: -1 i: 0 }\n"
    );
}

/// A struct with a field of the type `T` is a template. A struct value
/// has no `< >`, its values say what `T` is.
#[test]
fn a_struct_with_t_is_a_template() {
    let source = r"Pair { first: T second: T }
Line { from: Pair to: Pair }
Crate { inside: Pair<F64> count: F64 }

Pair {
    plus_reals Pair<F64> = first + a.first
    sum = first + second
    scaled F64 = Pair { first: first * a second: second * a }
    set_first T { first = a }
    swap {
        old = first
        first = second
        second = old
    }
}

main {
    p = Pair { first: 1 second: 2 }
    print(p.sum)
    print(p.scaled(3))
    print(p.plus_reals(p))
    p.set_first(10)
    p.swap()
    print(p)
    z = Pair { first: 1i second: 1 + 1i }
    print(z.sum)
    line = Line { from: p to: p.scaled(2) }
    print(line.to.sum)
    print(Crate { inside: p count: 2 })
}
";
    assert_eq!(
        run(source),
        "3\nPair { first: 3 second: 6 }\n2\nPair { first: 2 second: 10 }\nC { r: 1 i: 2 }\n24\nCrate { inside: Pair { first: 2 second: 10 } count: 2 }\n"
    );
}

/// A struct value of a template in a struct value of the same template:
/// the copy of the inner one is made first, then the copy that holds it.
#[test]
fn a_template_struct_holds_a_copy_of_itself() {
    let source = r"main {
    p = Pair { first: 1 second: 2 }
    nested = Pair { first: p second: Pair { first: 3 second: 4 } }
    print(nested.second.first)
    typed: Pair<Pair<F64>> = nested
    print(typed)
    print(depth(typed))
}

depth Pair<Pair<T>> = a.first.first
";
    assert_eq!(
        run(&format!("{PAIR}{source}")),
        "3\nPair { first: Pair { first: 1 second: 2 } second: Pair { first: 3 second: 4 } }\n1\n"
    );
}

/// An operator of a template struct, and a number left of one.
#[test]
fn an_operator_of_a_template_struct_is_a_template() {
    let source = r"Pair {
    + Pair = Pair { first: first + a.first second: second + a.second }
    - = Pair { first: -first second: -second }
    * T = first * a + second * a
}

F64 {
    * Pair = Pair { first: self * a.first second: self * a.second }
}

main {
    p = Pair { first: 1.0 second: 2.0 }
    print(p + p)
    print(-p)
    print(p * 10)
    print(2 * p)
    q = Pair { first: I second: 2i }
    print(2 * q)
    print(q * I)
}
";
    assert_eq!(
        run(&format!("{PAIR}{source}")),
        "Pair { first: 2 second: 4 }\nPair { first: -1 second: -2 }\n30\nPair { first: 2 second: 4 }\nPair { first: C { r: 0 i: 2 } second: C { r: 0 i: 4 } }\nC { r: -3 i: 0 }\n"
    );
}

/// The body of a template is checked for each type it is used with. A
/// mistake of 1 use is told at that use, with the line of the template.
#[test]
fn a_use_that_does_not_fit_a_template_is_refused() {
    assert_eq!(
        error(
            "Point { x: F64 y: F64 }\nsquare T = a * a\n\nmain {\n    print(square(Point { x: 1 y: 2 }))\n}\n"
        ),
        "main.hl:5:11: `*` is not defined for a `Point` and a `Point`, in line 2 of `square` with `T` as `Point`"
    );
    // A method of a template struct is checked only for the types it is
    // called with.
    let sum = "Empty {}\nPair {\n    sum = first + second\n}\n\nmain {\n    p = Pair { first: Empty {} second: Empty {} }\n";
    assert_eq!(
        run(&format!("{PAIR}{sum}    print(p)\n}}\n")),
        "Pair { first: Empty {} second: Empty {} }\n"
    );
    assert_eq!(
        pair_error(&format!("{sum}    print(p.sum)\n}}\n")),
        "main.hl:9:13: `+` is not defined for a `Empty` and a `Empty`, in line 4 of `sum` with `T` as `Empty`"
    );
    assert_eq!(
        error("mid(x: T, y: T) = x\n\nmain {\n    print(mid(1, 2i))\n}\n"),
        "main.hl:4:18: `T` is an `I64` in this call, but this is a `C`"
    );
    assert_eq!(
        pair_error("main {\n    print(Pair { first: 1 second: 2i })\n}\n"),
        "main.hl:3:35: `T` is an `I64` in this `Pair`, but this is a `C`"
    );
    assert_eq!(
        pair_error("main {\n    x: Pair<C> = Pair { first: 1 second: 2 }\n}\n"),
        "main.hl:3:32: `T` is a `C` in this `Pair`, but this is an `I64`"
    );
    assert_eq!(
        pair_error(
            "total Pair<F64> = a.first\n\nmain {\n    print(total(Pair { first: I second: I }))\n}\n"
        ),
        "main.hl:5:31: `T` is an `F64` in this `Pair`, but this is a `C`"
    );
    assert_eq!(
        pair_error("main {\n    p = Pair { first: 1 second: 2 }\n    print(p.nope)\n}\n"),
        "main.hl:4:13: `Pair<I64>` has no field and no method `nope`"
    );
    assert_eq!(
        error("square T = a * a\n\nmain {\n    print(square(1, 2))\n}\n"),
        "main.hl:4:11: wrong number of arguments for `square`: 1 needed, 2 given"
    );
    // 2 operators of a template can mean the same for 1 type of `T`.
    assert_eq!(
        pair_error(
            "Pair {\n    * F64 = first * a\n    * T = second * a\n}\n\nmain {\n    p = Pair { first: I second: I }\n    print(p * 2)\n    print(p * I)\n    print(Pair { first: 1.0 second: 2.0 } * 2.0)\n}\n"
        ),
        "main.hl:11:43: `*` is defined twice for a `Pair<F64>` and an `F64`"
    );
}

/// The body of a template is read once with no type for `T`, so a mistake
/// that no type could mend shows with no use of the template.
#[test]
fn a_template_nothing_uses_is_still_read() {
    assert_eq!(
        error("broken T = a + nothing\n\nmain {\n}\n"),
        "main.hl:1:16: unknown name `nothing`"
    );
    assert_eq!(
        pair_error("Pair {\n    broken = first.x + second.go(1) + gone(1)\n}\n\nmain {\n}\n"),
        "main.hl:3:39: unknown function `gone`"
    );
    assert_eq!(
        pair_error("flip Pair = a.third\n\nmain {\n}\n"),
        "main.hl:2:15: `Pair` has no field and no method `third`"
    );
}

#[test]
fn a_t_outside_a_template_is_refused() {
    assert_eq!(
        error("main {\n    x: T = 1\n}\n"),
        "main.hl:2:8: `T` is known only in a template, and this code is in none"
    );
    assert_eq!(
        pair_error("main {\n    p: Pair = Pair { first: 1 second: 2 }\n}\n"),
        "main.hl:3:8: `Pair` with no `< >` is a `Pair` of `T`, which is known only in a template, and this code is in none. Write the type in full, like `Pair<F64>`"
    );
    assert_eq!(
        error("zero -> T = 0\n\nmain {\n    print(zero)\n}\n"),
        "main.hl:4:11: nothing here says what `T` of `zero` is. Give the place a type, like `p: Point = zero(..)`, or write it in the call, like `zero<Point>(..)`"
    );
    assert_eq!(
        error("T { x: F64 }\n"),
        "main.hl:1:1: `T` stands for any type in a template, so no struct can have the name"
    );
    assert_eq!(
        error("main T {\n}\n"),
        "main.hl:1:1: `main` takes no parameters"
    );
}

#[test]
fn a_wrong_type_in_angle_brackets_is_refused() {
    assert_eq!(
        error("Point { x: F64 }\nf Point<F64> = 1\n"),
        "main.hl:2:9: `Point` is no template, so no `< >` stands behind it"
    );
    assert_eq!(
        error("f F64<F64> = 1\n"),
        "main.hl:1:7: `F64` is no template, so no `< >` stands behind it"
    );
    assert_eq!(
        pair_error("f Pair<Pont> = 1\n"),
        "main.hl:2:8: unknown type `Pont`"
    );
    assert_eq!(
        pair_error("f Pair<F64 = 1\n"),
        "main.hl:2:12: expected `>`, found `=`"
    );
    // A block of methods takes the type names of its struct.
    assert_eq!(
        pair_error("Pair<F64> {\n    sum = first + second\n}\n"),
        "main.hl:2:6: a block of methods writes the type names of `Pair` as `Pair` defines them, `<T>`"
    );
    assert_eq!(
        pair_error("main {\n    p = Pair<F64> { first: true second: 2 }\n}\n"),
        "main.hl:3:28: `T` is an `F64` in this `Pair`, but this is a `Bool`"
    );
}

/// A type in `< >` is held by its struct, so a struct cannot stand in its
/// own `< >`, and a template cannot hold itself either.
#[test]
fn a_template_struct_cannot_hold_itself() {
    let holds = "a struct cannot hold itself, but `Node` holds itself through this field";
    assert_eq!(
        pair_error("Node { value: F64 next: Pair<Node> }\n"),
        format!("main.hl:2:19: {holds}")
    );
    assert_eq!(
        error("Node { value: T next: Node }\n"),
        format!("main.hl:1:17: {holds}")
    );
}

/// A template that calls itself with a bigger type each time would give
/// copies with no end.
#[test]
fn a_template_that_grows_with_each_call_is_refused() {
    assert_eq!(
        pair_error("grow T = grow(Pair { first: a second: a })\n\nmain {\n    grow(1)\n}\n"),
        "main.hl:2:15: this needs a `Pair` with more than 8 templates inside each other. A template that uses itself with a bigger type each time never ends"
    );
}

/// The value of a constant is checked before any body, and can need a
/// copy that no function asked for.
#[test]
fn a_constant_can_use_a_template() {
    let source = r"double T = a + a

ORIGIN = Pair { first: 0 second: 0 }
UNIT: Pair<F64> = Pair { first: 1 second: 1 }
FOUR = double(2.0)

main {
    print(ORIGIN)
    print(UNIT.first + FOUR)
    print(double(ORIGIN.second))
}
";
    assert_eq!(
        run(&format!("{PAIR}{source}")),
        "Pair { first: 0 second: 0 }\n5\n0\n"
    );
}

/// A method of a struct that is no template is one by what it takes.
#[test]
fn a_method_of_a_plain_struct_can_be_a_template() {
    let source = r"Point { x: F64 y: F64 }

Point {
    shifted T = x + a
    from Pair<Point> = Point { x: x + a.first.x y: y + a.second.y }
    of Pair = a.first
}

main {
    p = Point { x: 1 y: 2 }
    print(p.shifted(1.0))
    print(p.shifted(I))
    print(p.from(Pair { first: p second: p }))
    print(p.of(Pair { first: 5 second: 6 }))
    print(p.of(Pair { first: I second: I }))
}
";
    assert_eq!(
        run(&format!("{PAIR}{source}")),
        "2\nC { r: 1 i: 1 }\nPoint { x: 2 y: 4 }\n5\nC { r: 0 i: 1 }\n"
    );
}

#[test]
fn a_template_can_write_what_it_gives() {
    let source = r"Tagged { tag: F64 value: T }

same T -> T = a

both T -> Pair = Pair { first: a second: a }

first_of Pair -> T {
    kept: T = a.first
    kept
}

show T { print(a) }

main {
    print(same(3))
    print(both(I))
    print(first_of(both(7)))
    show(4)
    show(both(1))
    t = Tagged { tag: 1 value: 2i }
    print(t)
    print(t.value.i)
}
";
    assert_eq!(
        run(&format!("{PAIR}{source}")),
        "3\nPair { first: C { r: 0 i: 1 } second: C { r: 0 i: 1 } }\n7\n4\nPair { first: 1 second: 1 }\nTagged { tag: 1 value: C { r: 0 i: 2 } }\n2\n"
    );
    // What a `->` says is checked for each type of `T`.
    let bad = "bad T -> T = 1\n\nmain {\n    print(bad(";
    assert_eq!(run(&format!("{bad}2))\n}}\n")), "1\n");
    assert_eq!(
        error(&format!("{bad}I))\n}}\n")),
        "main.hl:4:11: `bad` must give a `C`, but this is an `I64`, in line 1 of `bad` with `T` as `C`"
    );
    assert_eq!(
        error("Tagged { tag: F64 value: T }\n\nmain {\n    print(Tagged { tag: I value: 1 })\n}\n"),
        "main.hl:4:25: an `F64` is needed here, but this is a `C`"
    );
}

#[test]
fn a_template_defined_twice_is_refused() {
    assert_eq!(
        pair_error("Pair {\n    sum = first\n    sum = second\n}\n"),
        "main.hl:4:5: method `sum` is defined twice for `Pair`"
    );
    assert_eq!(
        pair_error("Pair {\n    + Pair = self\n    + Pair = a\n}\n"),
        "main.hl:4:5: `+` is defined twice for these types"
    );
    let function = "main.hl:2:1: function `f` is defined twice";
    assert_eq!(error("f T = a\nf F64 = a\n"), function);
    assert_eq!(error("f F64 = a\nf T = a\n"), function);
}

/// A copy that the body of a copy asks for is told at the use outside
/// every template, where the type came from.
#[test]
fn a_mistake_in_a_copy_of_a_copy_is_told_at_the_first_use() {
    assert_eq!(
        error(
            "Empty {}\ndouble T = a + a\ntwice T = double(double(a))\n\nmain {\n    print(twice(Empty {}))\n}\n"
        ),
        "main.hl:6:11: `+` is not defined for a `Empty` and a `Empty`, in line 2 of `double` with `T` as `Empty`"
    );
}

/// The rules of the language hold in a copy like in any other function.
#[test]
fn a_copy_keeps_the_rules_of_the_language() {
    let source = r"Point { x: F64 y: F64 }

F64 {
    * T = a
}

main {
    p = Pair { first: 1 second: 2 }
    p.first = 5
    if p.first > p.second { print(p) }
    print(2 * Point { x: 1 y: 2 })
    print(2 * 3)
    print(2 * I)
}
";
    assert_eq!(
        run(&format!("{PAIR}{source}")),
        "Pair { first: 5 second: 2 }\nPoint { x: 1 y: 2 }\n6\nC { r: 0 i: 2 }\n"
    );
    assert_eq!(
        run(
            "Counter { count: F64 }\nCounter { bump { count += 1 } }\npush T -> T {\n    a.bump()\n    a\n}\n\nmain {\n    c = Counter { count: 0 }\n    print(push(c))\n    print(c)\n}\n"
        ),
        "Counter { count: 1 }\nCounter { count: 1 }\n"
    );
    assert_eq!(
        error("again T = again(a)\n\nmain {\n    again(1)\n}\n"),
        "main.hl:1:1: cannot tell what `again` gives, every way through it needs what `again` gives. Write its type behind a `->`"
    );
    assert_eq!(
        error("double T = a + a\n\nmain {\n    double(1)\n}\n"),
        "main.hl:4:5: `main` can only give a `U8` exit code, end this line with `;` to discard the value"
    );
    // 2 capital names compared are no type in `< >`.
    assert_eq!(
        run("LOW = 1\nHIGH = 2\n\nmain {\n    print(LOW < HIGH)\n}\n"),
        "true\n"
    );
}

/// A struct is a template too when `T` stands inside the type of a field,
/// like in an array.
#[test]
fn a_struct_with_an_array_of_t_is_a_template() {
    let source = r#"Stack { items: [T] }

main {
    s = Stack { items: [1 2] }
    print(s.items.count)
    print(s)
    t: Stack<Text> = Stack { items: [] }
    t.items.append("x")
    print(t)
}
"#;
    assert_eq!(
        run(source),
        "2\nStack { items: [1 2] }\nStack { items: [\"x\"] }\n"
    );
}

/// A copy of a template struct can hold an array of itself. The values in
/// front of a field say what `T` is for it, so an empty array there needs
/// no type written.
#[test]
fn a_template_struct_holds_an_array_of_itself() {
    let source = r#"Node { value: T kids: [Node] }

Pair { first: T second: T }

main {
    small = Node { value: "x" kids: [] }
    top = Node { value: "y" kids: [small.clone() small] }
    print(top)
    print(top.kids.map(a.value))
    print(Pair { first: [1 2] second: [] })
}
"#;
    assert_eq!(
        run(source),
        "Node { value: \"y\" kids: [Node { value: \"x\" kids: [] } Node { value: \"x\" kids: [] }] }\n[\"x\" \"x\"]\nPair { first: [1 2] second: [] }\n"
    );
    assert_eq!(
        error("Node { value: T by: [Node: F64] }\n\nmain {\n    print(1)\n}\n"),
        "main.hl:1:1: the key of a dictionary cannot hold an array, a dictionary, a function, a heap or a `Weak`"
    );
}

#[test]
fn default_types_follow_earlier_parameters() {
    let source = r#"Pair<A, B = A> {
    first: A
    second: B
}

Choice<A, B = [A]> {
    One(A)
    Many(B)
}

main {
    pair: Pair<I64> = Pair { first: 3 second: 4 }
    mixed: Pair<I64, Text> = Pair { first: 5 second: "six" }
    choice: Choice<I64> = Many([7 8])
    print(pair.second)
    print(mixed.second)
    print(choice)
    print(Choice.One("yes"))
    print(Result.Ok("done"))
}
"#;
    assert_eq!(
        run(source),
        "4\nsix\nMany([7 8])\nOne(\"yes\")\nOk(\"done\")\n"
    );
}

#[test]
fn default_types_reject_invalid_declarations() {
    for (params, message) in [
        ("A = Text, B", "required type"),
        ("A, B = B", "unknown type"),
        ("A, B = Pair<A>", "depend on itself"),
    ] {
        let source = format!("Pair<{params}> {{ first: A second: B }}\nmain {{}}");
        let reason = error(&source);
        assert!(reason.contains(message), "{reason}");
    }
}

#[test]
fn default_types_cannot_hide_a_recursive_field() {
    let source = "Box<A = Node> { item: A }\nNode { next: Box }\nmain {}";
    let reason = error(source);
    assert!(reason.contains("cannot hold itself"), "{reason}");
}

#[test]
fn template_operators_share_the_receiver_type() {
    let source = r"Cell { item: T }
Cell {
    [] I64 -> T { item }
    []= I64 -> T { item = b }
    += T { item = item + a }
    == Cell = item == a.item
    < Cell = item < a.item
}

main {
    cell = Cell { item: 1 }
    cell[0] = 4
    cell += 2
    print(cell[0])
    print(cell == Cell { item: 6 })
    print(cell < Cell { item: 7 })
}
";
    assert_eq!(run(source), "6\ntrue\ntrue\n");
}

#[test]
fn ambiguous_operator_points_at_the_call() {
    let source = r"Boxed { x: I64 }
Boxed {
    + T = x
    + [T] = x
}
main {
    v = Boxed { x: 1 }
    print(v + [1])
}
";
    assert_eq!(error(source), "main.hl:8:13: `+` is defined twice for a `Boxed` and a `[I64]`");
}

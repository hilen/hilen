//! Functions as values: a function written in place, a named function
//! passed by its name, and a call of a function that a value holds.

use super::{error, folder, freed, run, run_in};

#[test]
fn a_function_written_in_place_is_a_value() {
    let source = r#"main {
    half: F64 -> F64 = a / 2
    print(half(5))
    add: (F64, F64) -> F64 = a + b
    print(add(1, 2))
    pick: (Text, I64) -> Text = if b > 0 { a + "{b}" } else { a.clone() }
    print(pick("n", 2))
    print(pick("n", 0))
    print(half)
    print(add)
}
"#;
    assert_eq!(
        run(source),
        "2.5\n3\nn2\nn\nF64 -> F64\n(F64, F64) -> F64\n"
    );
}

/// The function has a copy of each number of the code around it that it
/// uses, as it was when the function was made, and takes each value that
/// moves.
#[test]
fn a_function_keeps_the_names_around_it() {
    let source = r#"main {
    step = 10
    words = ["x" "yy"]
    kept = words.clone()
    add: I64 -> I64 = a + step
    greet: Text -> Text = "hi " + a + " " + kept[1]
    step = 20
    words[1] = "zz"
    print(add(1))
    print(greet("bob"))
    print(step)
}
"#;
    assert_eq!(freed(source), "11\nhi bob yy\n20\n");
}

#[test]
fn a_named_function_is_passed_by_its_name() {
    let source = r"double F64 = 2 * a

apply(f: F64 -> F64, x: F64) = f(x)

main {
    print(apply(double, 4))
    print(apply(sqrt, 16))
    f: F64 -> F64 = double
    print(f(1.5))
    print([4 9].map(F64(a)).map(sqrt))
}
";
    assert_eq!(run(source), "8\n4\n3\n[2 3]\n");
}

#[test]
fn a_struct_an_array_and_a_function_hold_and_give_functions() {
    let source = r#"Op { name: Text apply: F64 -> F64 }

scale F64 -> F64 -> F64 {
    k = a
    k * a
}

main {
    fs: [F64 -> F64] = [a + 1 a * 2]
    f = fs[1].clone()
    print(f(4))
    print(fs)
    triple = scale(3)
    print(triple(5))
    op = Op { name: "half" apply: a / 2 }
    print(op.apply(9))
    print(op)
    grid = [[1 2] [3]]
    print(grid.map(a.map(a * 2)))
}
"#;
    assert_eq!(
        freed(source),
        "8\n[F64 -> F64 F64 -> F64]\n15\n4.5\nOp { name: \"half\" apply: F64 -> F64 }\n[[2 4] [6]]\n"
    );
}

/// The values around the function say what `T` is, and a named function
/// says it in front of a written number.
#[test]
fn a_template_takes_a_function() {
    let source = r"square T = a * a

twice(f: T -> T, x: T) = f(f(x))

main {
    print(twice(a * a, 3))
    print(twice(sqrt, 16))
    print(twice(square(a), 2.5))
}
";
    assert_eq!(run(source), "81\n2\n39.0625\n");
}

/// `a` and `b` are taken only in a function that takes a value by one of
/// them with no name written: a head of only a type, an operator and a
/// function written in place. Where a function is wanted, `a` and `b` are
/// its values, also next to a local of that name.
#[test]
fn a_and_b_are_names_where_no_value_has_them() {
    let source = "f(x: I64) -> I64 {
    a = x + 1
    a
}

main {
    a = 5
    b = 2
    print(a + b)
    print(f(a))
    xs = [1 2 3]
    print(xs.map(2 * a))
    print(xs.map(a * b))
    print(xs.sorted_by(a > b))
    print(a)
}
";
    assert_eq!(run(source), "7\n6\n[2 4 6]\n[2 4 6]\n[3 2 1]\n5\n");
    let taken = "is the name of a value a function takes, so nothing else can have this name";
    assert_eq!(
        error("twice I64 {\n    b = 1\n    a + b\n}\n\nmain {\n    print(twice(1))\n}\n"),
        format!("main.hl:2:5: `b` {taken}")
    );
    assert_eq!(
        error(
            "V { x: I64 }\n\nV {\n    + V {\n        b = a.x\n        V { x: x + b }\n    }\n}\n\nmain {\n    print(V { x: 1 } + V { x: 2 })\n}\n"
        ),
        format!("main.hl:5:9: `b` {taken}")
    );
    assert_eq!(
        error(
            "main {\n    g: I64 -> I64 = if a > 0 { b = a\n        b } else { 0 }\n    print(g(1))\n}\n"
        ),
        format!("main.hl:2:32: `b` {taken}")
    );
    // A parameter written in `( )` can be `a` or `b`, the names of the
    // values of a function.
    assert_eq!(
        run("f(a: F64, b: F64) = a + b\n\nmain {\n    print(f(1, 2))\n}\n"),
        "3\n"
    );
    assert_eq!(
        error("main {\n    print(a)\n}\n"),
        "main.hl:2:11: `a` is a value of a function written in place, and no function is needed here. A name that holds one has its type written, like `f: F64 -> F64 = 2 * a`"
    );
}

#[test]
fn a_function_in_place_changes_nothing_around_it_and_leaves_no_function() {
    assert_eq!(
        error(
            "main {\n    total = 0\n    g: F64 -> F64 = if a > 0 { total = a\n        total } else { a }\n    print(g(1))\n}\n"
        ),
        "main.hl:3:32: `total` is a name of the code around this function and cannot change"
    );
    assert_eq!(
        error("main {\n    g: F64 -> F64 = if a > 0 { return 1 } else { a }\n    print(g(1))\n}\n"),
        "main.hl:2:32: `return` leaves a function, and a function written in place leaves with its value. Write its head, like `fn(a: F64) -> F64 { return 2 * a }`"
    );
    assert_eq!(
        error("main {\n    r: Result<F64> = Ok(1)\n    g: F64 -> F64 = r? + a\n    print(1)\n}\n"),
        "main.hl:3:22: a `?` leaves a named function, a function written in place has none"
    );
}

#[test]
fn a_wrong_function_value_is_refused() {
    assert_eq!(
        error("main {\n    h: (F64, F64, F64) -> F64 = a + b\n    print(1)\n}\n"),
        "main.hl:2:35: a function written in place takes 1 or 2 values, `a` and `b`, but one of 3 values is needed here. Write a named function and pass its name"
    );
    assert_eq!(
        error("main {\n    ws: [I64] = [1 2]\n    print(ws.map(sqrt))\n}\n"),
        "main.hl:3:18: a function that takes an `I64` is needed here, but this is a `F64 -> F64`"
    );
    assert_eq!(
        error("square T = a * a\n\nmain {\n    print([1 2].map(square))\n}\n"),
        "main.hl:4:21: `square` is a template, so its name alone is no value. Write the call, like `square(a)`"
    );
    assert_eq!(
        error("main {\n    f: F64 -> F64 = 5\n    print(1)\n}\n"),
        "main.hl:2:21: `f` is declared as a `F64 -> F64`, but this is an `I64`"
    );
    let half = |line: &str| {
        error(&format!(
            "main {{\n    half: F64 -> F64 = a / 2\n    {line}\n}}\n"
        ))
    };
    assert_eq!(
        half("print(half(1, 2))"),
        "main.hl:3:11: wrong number of arguments for `half`: 1 needed, 2 given"
    );
    assert_eq!(
        half("print(half == half)"),
        "main.hl:3:11: `==` compares 2 numbers, 2 `Bool` values, 2 texts or 2 structs, but this is a `F64 -> F64`"
    );
    assert_eq!(
        half("print(half.x)"),
        "main.hl:3:16: a function has no fields"
    );
    assert_eq!(
        error("main {\n    d: [F64 -> F64: F64] = [:]\n    print(1)\n}\n"),
        "main.hl:2:8: the key of a dictionary cannot hold an array, a dictionary, a function, a heap or a `Weak`"
    );
    assert_eq!(
        error("main {\n    f: () -> F64 = 1\n    print(1)\n}\n"),
        "main.hl:2:8: a function value takes a value, like `F64 -> F64`"
    );
}

/// A copy of a template has its own copy of each function written in it.
#[test]
fn a_template_and_a_constant_hold_functions_in_place() {
    let source = r#"doubled [T] = a.map(a + a)

biggest [T] -> T? {
    best = a.first
    a.fold(best, if a.value_or(b) < b { Some(b) } else { a })
}

SQUARES = [1 2 3].map(a * a)

TWICE: F64 -> F64 = 2 * a

main {
    print(doubled([1 2]))
    print(doubled([1.5]))
    print(doubled(["a" "b"]))
    print(biggest([3 9 4]))
    print(SQUARES)
    print(SQUARES.map(a + 1))
    print(TWICE(4))
    f = TWICE
    print(f(1.5))
}
"#;
    assert_eq!(
        freed(source),
        "[2 4]\n[3]\n[\"aa\" \"bb\"]\nSome(9)\n[1 4 9]\n[2 5 10]\n8\n3\n"
    );
}

/// The other fields of a struct value say what `T` is for a field that
/// holds a function.
#[test]
fn a_template_struct_holds_a_function() {
    let source = r#"Gate { limit: T test: T -> Bool }

main {
    gate = Gate { limit: 3 test: a < 3 }
    print(gate.test(2))
    print(gate.test(gate.limit))
    root = Gate { limit: 2.0 test: sqrt(a) > 1 }
    print(root.test(4))
    print(root)
    words: Gate<Text> = Gate { limit: "" test: a.count > 3 }
    print(words.test("pear"))
}
"#;
    assert_eq!(
        freed(source),
        "true\nfalse\ntrue\nGate { limit: 2 test: F64 -> Bool }\ntrue\n"
    );
    assert_eq!(
        error(
            "Rule { name: Text test: T -> Bool }\n\nmain {\n    small = Rule { name: \"small\" test: a < 3 }\n}\n"
        ),
        "main.hl:4:42: nothing here says what `T` is, so the `a` of this function has no type. Give the function a place whose type is written, like `f: F64 -> F64 = 2 * a`"
    );
}

/// The type of a function can name a copy of a template that no other
/// code asks for. The copy is made for it.
#[test]
fn a_function_type_names_a_copy_of_a_template() {
    let source = r"Pair { first: T second: T }

main {
    g: F64? -> F64 = a.value_or(0)
    print(g(Some(2)))
    h: Pair<I64> -> I64 = a.first + a.second
    print(h(Pair { first: 1 second: 2 }))
}
";
    assert_eq!(run(source), "2\n3\n");
}

#[test]
fn a_list_can_hold_plain_functions_and_closures_together() {
    let source = "double F64 = a * 2

main {
    step = 3
    ops: [F64 -> F64] = [double a + step]
    copy = ops.clone()
    first = copy[0].clone()
    second = copy[1].clone()
    print(first(4))
    print(second(4))
}
";
    assert_eq!(freed(source), "8\n7\n");
}

#[test]
fn a_lookup_distinguishes_a_function_a_closure_and_none() {
    let source = r#"double F64 = a * 2

main {
    step = 3
    ops: [Text: F64 -> F64] = ["double": double "add": a + step]
    for key in ["double" "add" "missing"] {
        ops.get(key) {
            Some(op) print(op(4))
            None print("missing")
        }
    }
}
"#;
    assert_eq!(freed(source), "8\n7\nmissing\n");
}

#[test]
fn a_library_accepts_plain_functions_and_captured_values() {
    let app = "[package]\nname = \"app\"\n\n[dependencies]\ngeo = { path = \"../geo\" }\n";
    let dir = folder(&[
        ("geo/hilen.toml", "[package]\nname = \"geo\"\n"),
        ("geo/export.hl", "apply\n"),
        ("geo/apply.hl", "apply(f: F64 -> F64, x: F64) = f(f(x))\n"),
        ("app/hilen.toml", app),
        (
            "app/main.hl",
            "double F64 = a * 2

main {
    step = 3
    add: F64 -> F64 = a + step
    print(geo.apply(double, 4))
    print(geo.apply(add, 4))
}
",
        ),
    ]);
    assert_eq!(run_in(&dir, "app"), "16\n10\n");
}

#[test]
fn a_list_of_plain_functions_copies_the_pointers() {
    let source = "double F64 = a * 2

main {
    ops: [F64 -> F64] = [double a * a]
    copy = ops.clone()
    first = copy[0].clone()
    second = copy[1].clone()
    print(first(4))
    print(second(4))
}
";
    assert_eq!(freed(source), "8\n16\n");
}

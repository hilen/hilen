use std::fs::read_to_string;

use super::{build, error, freed, run, stops};

/// A writer for any value, which the tests of the formats build on.
const SHOW: &str = r#"show T -> Text = T.type {
    Text "'{a}'"
    Bool "{a}"
    Number(_) "{a}"
    Array(_) {
        parts: [Text] = []
        for item in a {
            parts.append(show(item))
        }
        "[" + parts.join(", ") + "]"
    }
    Option(_) a {
        Some(inner) show(inner)
        None "null"
    }
    Struct(info) {
        parts: [Text] = []
        for field in info.fields {
            parts.append("{field.name}: {show(field.get(a))}")
        }
        "\{" + parts.join(", ") + "}"
    }
    _ refuse("show cannot write {T.type}")
}
"#;

#[test]
fn a_loop_over_the_fields_of_a_struct_runs_while_the_program_is_built() {
    let source = r#"Point {
    x: F64
    y: F64
    name: Text
}

main {
    Point.type {
        Struct(info) {
            print(info.name)
            print(info.fields.count)
            for field in info.fields {
                print("{field.index} {field.name} {field.type}")
            }
        }
        _ print("no struct")
    }
}
"#;
    assert_eq!(run(source), "Point\n3\n0 x F64\n1 y F64\n2 name Text\n");
}

#[test]
fn a_template_writes_any_struct_by_its_fields() {
    let source = format!(
        r#"{SHOW}
Point {{
    x: F64
    y: F64
    name: Text
}}

Line {{
    from: Point
    to: Point
    nick: Text?
}}

main {{
    p = Point {{ x: 1 y: 2 name: "a" }}
    print(show(p))
    print(show([1 2]))
    print(show(Line {{ from: p.clone() to: p nick: None }}))
}}
"#
    );
    assert_eq!(
        freed(&source),
        "{x: 1, y: 2, name: 'a'}\n[1, 2]\n{from: {x: 1, y: 2, name: 'a'}, to: {x: 1, y: 2, name: 'a'}, nick: null}\n"
    );
}

#[test]
fn refuse_stops_the_build_at_the_use_of_the_template() {
    let source = format!(
        r#"{SHOW}
main {{
    double: F64 -> F64 = 2 * a
    print(show(double))
}}
"#
    );
    assert_eq!(
        error(&source),
        "main.hl:28:11: show cannot write F64 -> F64, in line 23 of `show` with `T` as `F64 -> F64`"
    );
}

#[test]
fn a_builder_makes_a_struct_from_fields_in_any_order() {
    let source = r#"Point {
    x: F64
    y: F64
    nick: Text?
}

zeroed T -> T? = T.type {
    Struct(info) {
        draft = info.builder
        for field in info.fields {
            if field.type == F64.type {
                draft.set(field, 0)
            } else {
                draft.set(field, field.get(a).clone())
            }
        }
        draft.build
    }
    _ None
}

main {
    print(zeroed(Point { x: 3 y: 4 nick: Some("p") }))
    Point.type {
        Struct(info) {
            draft = info.builder
            draft.set(info.fields[1], 5)
            print(draft.clone().build)
            draft.set(info.fields[0], 6)
            print(draft.clone().build)
            print(draft.get(info.fields[2]))
        }
        _ {}
    }
}
"#;
    assert_eq!(
        freed(source),
        "Some(Point { x: 0 y: 0 nick: Some(\"p\") })\nNone\nSome(Point { x: 6 y: 5 nick: None })\nNone\n"
    );
}

/// `build` reads a builder in a local where it is, with no copy, and the
/// builder stays as it was.
#[test]
fn a_builder_in_a_local_builds_with_no_copy() {
    let source = r#"Point {
    x: F64
    near: I64?
}

main {
    Point.type {
        Struct(info) {
            draft = info.builder
            draft.set(info.fields[0], 2)
            draft.set(info.fields[1], Some(4))
            print(draft.build)
            print(draft.build)
        }
        _ {}
    }
}
"#;
    let (dir, output) = build(source);
    assert!(
        output.status.success(),
        "{}",
        String::from_utf8_lossy(&output.stderr)
    );
    let c = read_to_string(dir.path().join("target/.c/main/main.c")).unwrap();
    assert!(!c.contains(" value = "), "{c}");
    let built = "Some(Point { x: 2 near: Some(4) })\n";
    assert_eq!(freed(source), built.repeat(2));
}

#[test]
fn methods_are_found_and_called_by_reflection() {
    let source = r#"Point {
    x: F64
    y: F64
}

Point {
    length = sqrt(x^2 + y^2)
    scale F64 = Point { x: x * a y: y * a }
    + Point = Point { x: x + a.x y: y + a.y }
}

main {
    p = Point { x: 3 y: 4 }
    Point.type {
        Struct(info) {
            for method in info.methods {
                print("{method.name} {method.params.count}")
            }
            info.method("length") {
                Some(length) print(length.call(p))
                None print("none")
            }
            info.method("scale") {
                Some(scale) print(scale.call(p, 2))
                None print("none")
            }
            info.method("nope") {
                Some(_) print("found")
                None print("none")
            }
        }
        _ {}
    }
}
"#;
    assert_eq!(
        run(source),
        "length 0\nscale 1\n+ 1\n5\nPoint { x: 6 y: 8 }\nnone\n"
    );
}

#[test]
fn the_methods_of_an_array_run_on_the_fields() {
    let source = r#"Point {
    x: F64
    y: F64
    name: Text
}

main {
    Point.type {
        Struct(info) {
            print(info.fields.map(a.name))
            print(info.fields.filter(a.type == F64.type).count)
            print(info.fields.any(a.type == Text.type))
            print(info.fields.all(a.type == F64.type))
            print(info.fields.map(a.name).join("-"))
            print(info.fields.sorted_by(a.name < b.name).map(a.name))
            print(info.fields.fold(0, a + b.index))
            info.field("y") {
                Some(y) print(y.index)
                None print("none")
            }
        }
        _ {}
    }
}
"#;
    assert_eq!(
        run(source),
        "[\"x\" \"y\" \"name\"]\n2\ntrue\nfalse\nx-y-name\n[\"name\" \"x\" \"y\"]\n3\n1\n"
    );
}

#[test]
fn a_number_type_tells_its_bits_and_its_sign() {
    let source = r#"describe T -> Text = T.type {
    Number(number) "{number.bits} {number.signed} {number.real}"
    _ "no number"
}

main {
    print(describe(U8(3)))
    print(describe(2.5))
    print(describe(-4))
    print(describe("x"))
}
"#;
    assert_eq!(
        run(source),
        "8 false false\n64 true true\n64 true false\nno number\n"
    );
}

#[test]
fn a_break_in_a_loop_over_the_fields_leaves_the_whole_loop() {
    let source = r#"Point {
    x: F64
    y: F64
    z: F64
}

main {
    Point.type {
        Struct(info) {
            for field in info.fields {
                if field.name == "x" {
                    continue
                }
                print(field.name)
                if field.name == "y" {
                    break
                }
            }
        }
        _ {}
    }
}
"#;
    assert_eq!(run(source), "y\n");
}

#[test]
fn a_field_has_no_text() {
    let source = r#"Point {
    x: F64
}

main {
    Point.type {
        Struct(info) print(info.fields[0])
        _ {}
    }
}
"#;
    assert_eq!(
        error(source),
        "main.hl:7:39: a `Field` exists only while the program is built, so it has no text. Write a part of it, like `field.name`"
    );
}

#[test]
fn a_struct_cannot_hold_a_value_of_reflection() {
    assert_eq!(
        error("Holder {\n    field: Field\n}\n"),
        "main.hl:2:12: a struct cannot hold a `Field`, which exists only while the program is built"
    );
    assert_eq!(
        error("Field {\n    x: F64\n}\n"),
        "main.hl:1:1: `Field` is built in and cannot be defined"
    );
}

#[test]
fn a_name_for_a_known_value_cannot_change() {
    let source = r#"Point {
    x: F64
    y: F64
}

main {
    Point.type {
        Struct(info) {
            field = info.fields[0]
            field = info.fields[1]
        }
        _ {}
    }
}
"#;
    assert_eq!(
        error(source),
        "main.hl:10:13: `field` holds a value known while the program is built, so it cannot change"
    );
}

#[test]
fn a_mistake_in_a_loop_over_fields_names_the_field() {
    let source = r#"Point {
    x: F64
    name: Text
}

main {
    p = Point { x: 1 name: "a" }
    Point.type {
        Struct(info) {
            for field in info.fields {
                print(field.get(p) + 1)
            }
        }
        _ {}
    }
}
"#;
    assert_eq!(
        error(source),
        "main.hl:11:36: `+` is not defined for a `Text` and an `F64`, for the field `name`"
    );
}

#[test]
fn a_function_takes_a_field_and_gets_a_copy_for_each_one() {
    let source = r#"Point {
    x: F64
    y: F64
    name: Text
}

labeled(field: Field, value: Point) -> Text = "{field.name}={field.get(value)}"

is_number Field = a.type == F64.type

first_number StructType -> Field = a.fields.find(is_number(a)) {
    Some(found) found
    None a.fields[0]
}

main {
    p = Point { x: 1 y: 2 name: "a" }
    Point.type {
        Struct(info) {
            for field in info.fields {
                if is_number(field) {
                    print(labeled(field, p))
                }
            }
            print(first_number(info).name)
        }
        _ {}
    }
}
"#;
    assert_eq!(run(source), "x=1\ny=2\nx\n");
}

#[test]
fn a_template_takes_its_t_from_the_place_of_the_call_or_from_the_call() {
    let source = r#"Point {
    x: F64
    y: F64
}

zero -> T? = T.type {
    Number(_) Some(0)
    Text Some("")
    Bool Some(false)
    Struct(info) {
        draft = info.builder
        for field in info.fields {
            draft.set(field, zero?)
        }
        draft.build
    }
    _ None
}

only_text -> Result<T> = T.type {
    Text Ok("x")
    _ Err("only a text")
}

twice Text -> Result<Text> {
    first: Text = only_text?
    Ok(first + a)
}

main {
    p: Point? = zero
    print(p)
    print(zero<F64>())
    print(zero<[F64]>())
    print(twice("y"))
}
"#;
    assert_eq!(
        run(source),
        "Some(Point { x: 0 y: 0 })\nSome(0)\nNone\nOk(\"xy\")\n"
    );
}

#[test]
fn a_template_method_takes_its_t_from_the_place_or_from_the_call() {
    let source = r#"Point {
    x: F64
    y: F64
}

Reader {
    items: [F64]
    at: I64
}

Reader {
    next -> Result<T> = T.type {
        Number(_) {
            if at >= items.count {
                return Err("no item at {at}")
            }
            value = items[at]
            at += 1
            Ok(value)
        }
        Struct(info) {
            draft = info.builder
            for field in info.fields {
                draft.set(field, next?)
            }
            draft.build {
                Some(done) Ok(done)
                None Err("a field is missing")
            }
        }
        _ refuse("next cannot read {T.type}")
    }

    pair -> Result<[Point]> {
        first: Point = next?
        Ok([first next<Point>()?])
    }
}

main {
    reader = Reader { items: [1 2 3 4 5 6 7] at: 0 }
    whole: Result<Point> = reader.next
    print(whole)
    print(reader.next<F64>())
    print(reader.pair)
    print(reader.next<Point>())
}
"#;
    assert_eq!(
        run(source),
        "Ok(Point { x: 1 y: 2 })\nOk(3)\nOk([Point { x: 4 y: 5 } Point { x: 6 y: 7 }])\nErr(\"no item at 7\")\n"
    );
}

#[test]
fn a_type_in_a_method_call_needs_a_template_method() {
    let source = r#"Point {
    x: F64
}

Point {
    twice = x * 2
}

main {
    p = Point { x: 1 }
    print(p.twice<F64>())
}
"#;
    assert_eq!(
        error(source),
        "main.hl:11:19: `twice` is no template method, so no `< >` stands behind it"
    );
}

#[test]
fn the_try_of_a_template_finds_a_wrong_name_with_no_use() {
    let source = r#"show T -> Text = T.type {
    Struct(info) {
        for field in info.fields {
            print(feld.name)
        }
        ""
    }
    _ ""
}

main {
}
"#;
    assert_eq!(error(source), "main.hl:4:19: unknown name `feld`");
}

#[test]
fn a_branch_for_another_type_of_field_is_not_checked() {
    let source = r#"Point {
    x: F64
    name: Text
}

main {
    p = Point { x: 1 name: "a" }
    Point.type {
        Struct(info) {
            for field in info.fields {
                if field.type == F64.type {
                    print(field.get(p) + 1)
                } else {
                    print(field.get(p) + "!")
                }
            }
        }
        _ {}
    }
}
"#;
    assert_eq!(run(source), "2\na!\n");
}

#[test]
fn a_field_is_picked_only_by_a_known_index() {
    let source = r#"Point {
    x: F64
}

pick(info: StructType, at: I64) -> Field = info.fields[at]

main {
    Point.type {
        Struct(info) print(pick(info, 0).name)
        _ {}
    }
}
"#;
    assert_eq!(
        error(source),
        "main.hl:9:28: `pick` gives a `Field`, which exists only while the program is built, so its body has to give a value known then"
    );
}

#[test]
fn a_type_in_a_call_needs_a_template() {
    assert_eq!(
        error("main {\n    print(sqrt<F64>(2))\n}\n"),
        "main.hl:2:16: `sqrt` is no template, so no `< >` stands behind it"
    );
}

#[test]
fn a_template_struct_has_the_methods_of_its_copy() {
    let source = r#"Pair {
    first: T
    second: T
}

Pair {
    swapped = Pair { first: second second: first }
}

names T -> [Text] = T.type {
    Struct(info) info.methods.map(a.name)
    _ []
}

main {
    print(names(Pair { first: 1 second: 2 }))
}
"#;
    assert_eq!(run(source), "[\"swapped\"]\n");
}

/// An enum with cases that hold 2 values, 1 value and none.
const MOVE: &str = r#"Move {
    Step(F64 F64)
    Turn(F64)
    Stop
}
"#;

#[test]
fn an_enum_gives_its_cases_and_the_fields_of_each() {
    let source = format!(
        r#"{MOVE}
describe T -> Text = T.type {{
    Enum(info) {{
        parts: [Text] = []
        for case in info.cases {{
            parts.append("{{case.index}} {{case.name}} {{case.fields.map(a.name)}}")
        }}
        "{{info.name}}: " + parts.join(", ")
    }}
    _ ""
}}

main {{
    print(describe(Move.Stop))
    Move.type {{
        Enum(info) {{
            info.case("Turn") {{
                Some(turn) print(turn.fields[0].type)
                None print("no Turn")
            }}
            info.case("Jump") {{
                Some(_) print("Jump")
                None print("no Jump")
            }}
        }}
        _ {{}}
    }}
}}
"#
    );
    assert_eq!(
        run(&source),
        "Move: 0 Step [\"0\" \"1\"], 1 Turn [\"0\"], 2 Stop []\nF64\nno Jump\n"
    );
}

#[test]
fn a_template_writes_and_makes_any_case_of_an_enum() {
    let source = format!(
        r#"{MOVE}
show T -> Text = T.type {{
    Number(_) "{{a}}"
    Enum(info) {{
        out = ""
        for case in info.cases {{
            if case.is(a) {{
                out += case.name
                if not case.fields.is_empty {{
                    parts: [Text] = []
                    for field in case.fields {{
                        parts.append(show(field.get(a)))
                    }}
                    out += "(" + parts.join(" ") + ")"
                }}
            }}
        }}
        out
    }}
    _ refuse("show cannot write {{T.type}}")
}}

by_name(name: Text, value: F64) -> T? = T.type {{
    Enum(info) {{
        for case in info.cases {{
            if case.name == name {{
                draft = case.builder
                for field in case.fields {{
                    draft.set(field, value)
                }}
                return draft.build
            }}
        }}
        None
    }}
    _ None
}}

main {{
    for step in [Move.Step(1 2) Move.Turn(90) Move.Stop] {{
        print(show(step))
    }}
    turn: Move? = by_name("Turn", 45)
    print(turn)
    stop: Move? = by_name("Stop", 0)
    print(stop)
    jump: Move? = by_name("Jump", 0)
    print(jump)
}}
"#
    );
    assert_eq!(
        freed(&source),
        "Step(1 2)\nTurn(90)\nStop\nSome(Turn(45))\nSome(Stop)\nNone\n"
    );
}

#[test]
fn a_field_of_a_case_reads_only_a_value_of_that_case() {
    let source = format!(
        r#"{MOVE}
main {{
    Move.type {{
        Enum(info) {{
            info.case("Turn") {{
                Some(turn) {{
                    print(turn.fields[0].get(Move.Turn(30)))
                    print(turn.fields[0].get(Move.Stop))
                }}
                None {{}}
            }}
        }}
        _ {{}}
    }}
}}
"#
    );
    let (printed, told) = stops(&source);
    assert_eq!(printed, "30\n");
    assert_eq!(
        told,
        "main.hl:13:51: `get` reads the field `0` of `Move.Turn`, but the value is another case\n"
    );
}

#[test]
fn a_template_is_checked_for_each_t_and_not_for_one_it_does_not_know() {
    let source = r#"convert F64 -> T = if T.type == F32.type { F32(a) } else { a }

total T -> F64 = T.type {
    Array(_) {
        sum = 0.0
        for index = 0..a.count {
            sum += a[index]
        }
        sum
    }
    _ 0
}

main {
    x: F32 = convert(0.5)
    y: F64 = convert(1.5)
    print(x + 1)
    print(y)
    print(total([1.5 2 3]))
}
"#;
    assert_eq!(run(source), "1.5\n1.5\n6.5\n");
}

/// A type is no value. Its `Type` is written behind it with `.type`, also
/// for a copy of a template and for a list type.
#[test]
fn a_type_gives_its_type_only_behind_type() {
    let source = r"Pair {
    first: T
    second: T
}

main {
    print(F64.type)
    print(F64.type == I64.type)
    print(Pair<I64>.type)
    print(Array<F64>.type)
    print(Dictionary<Text, I64>.type)
}
";
    assert_eq!(run(source), "F64\nfalse\nPair<I64>\n[F64]\n[Text: I64]\n");
    assert_eq!(
        error("main {\n    print(F64)\n}\n"),
        "main.hl:2:11: `F64` is a type, its `Type` is `F64.type`"
    );
    assert_eq!(
        error(
            "Point {\n    x: F64\n}\n\nmain {\n    Point {\n        Struct(info) print(info.name)\n        _ {}\n    }\n}\n"
        ),
        "main.hl:6:5: `Point` is a type, its `Type` is `Point.type`"
    );
}

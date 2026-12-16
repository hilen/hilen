//! JSON of the standard library: `json`, `pretty_json` and `from_json`.

use super::{error, freed, stops};

/// The types most of the tests write and read.
const TYPES: &str = r#"Ip {
    V4
    V6
}

Move {
    Step(F64 F64)
    Turn(F64)
    Stop
}

Point {
    x: F64
    y: F64
}

Server {
    name: Text
    ip: Ip
    ports: [U16]
    tags: [Text: F64]
    moves: [Move]
    corner: Point
    note: Text?
}
"#;

#[test]
fn json_writes_any_value_on_1_line_and_reads_it_back() {
    let source = format!(
        r#"{TYPES}
main {{
    s = Server {{
        name: "a \"b\"\n\tc é"
        ip: V6
        ports: [80 443]
        tags: ["x": 1.5]
        moves: [Move.Step(1 2) Move.Turn(90) Move.Stop]
        corner: Point {{ x: 1 y: -2 }}
        note: None
    }}
    text = json(s)
    print(text)
    back: Server = from_json(text)?
    print(back)
    print(json(back) == text)
}}
"#
    );
    assert_eq!(
        freed(&source),
        r#"{"name":"a \"b\"\n\tc é","ip":"V6","ports":[80,443],"tags":{"x":1.5},"moves":[{"Step":[1,2]},{"Turn":90},"Stop"],"corner":{"x":1,"y":-2}}
Server { name: "a \"b\"\n\tc é" ip: V6 ports: [80 443] tags: ["x": 1.5] moves: [Step(1 2) Turn(90) Stop] corner: Point { x: 1 y: -2 } note: None }
true
"#
    );
}

#[test]
fn pretty_json_puts_each_value_on_its_own_line() {
    let source = format!(
        r#"{TYPES}
main {{
    print(pretty_json(Point {{ x: 1 y: 2 }}))
    print(pretty_json([[1] []]))
    print(pretty_json(Move.Step(1 2)))
    print(pretty_json(["a": true]))
}}
"#
    );
    assert_eq!(
        freed(&source),
        r#"{
  "x": 1,
  "y": 2
}
[
  [
    1
  ],
  []
]
{
  "Step": [
    1,
    2
  ]
}
{
  "a": true
}
"#
    );
}

#[test]
fn a_struct_with_a_method_json_writes_itself() {
    let source = r#"Person {
    first_name: Text
}

Person {
    json = "\{\"firstName\":{json(first_name)}}"
}

main {
    print(json([Person { first_name: "Ann" }]))
}
"#;
    assert_eq!(freed(source), "[{\"firstName\":\"Ann\"}]\n");
}

#[test]
fn a_text_gets_an_escape_for_each_byte_json_does_not_hold() {
    let source = r#"main {
    print(json("q\" s\\ n\n t\t r{letter(13)} b{letter(8)} f{letter(12)} {letter(1)} / é"))
    print(from_json<Text>("\"\\\" \\\\ \\/ \\b\\f\\n\\r\\t \\u0041\\u00e9 \\ud83d\\ude00\"")?.size)
    print(from_json<Text>("\"\\u0041\\u00e9\\ud83d\\ude00\""))
}
"#;
    assert_eq!(
        freed(source),
        "\"q\\\" s\\\\ n\\n t\\t r\\r b\\b f\\f \\u0001 / é\"\n20\nOk(\"Aé😀\")\n"
    );
}

#[test]
fn a_whole_number_is_read_only_when_it_is_whole_and_fits() {
    let source = r#"main {
    print(from_json<U8>("255"))
    print(from_json<U8>("256"))
    print(from_json<U8>("-0"))
    print(from_json<U8>("-1"))
    print(from_json<I8>("-128"))
    print(from_json<I8>("128"))
    print(from_json<U64>("18446744073709551615"))
    print(from_json<U128>("340282366920938463463374607431768211456"))
    print(from_json<I128>("-170141183460469231731687303715884105728"))
    print(from_json<I64>("1e3"))
    print(from_json<I64>("2.5"))
    print(from_json<F32>("0.25"))
    print(from_json<F64>("-1.5e-3"))
}
"#;
    assert_eq!(
        freed(source),
        r#"Ok(255)
Err("1:1: expected a number that fits in U8, found 256")
Ok(0)
Err("1:1: expected a number that fits in U8, found -1")
Ok(-128)
Err("1:1: expected a number that fits in I8, found 128")
Ok(18446744073709551615)
Err("1:1: expected a number that fits in U128, found 340282366920938463463374607431768211456")
Ok(-170141183460469231731687303715884105728)
Ok(1000)
Err("1:1: expected a whole number, found 2.5")
Ok(0.25)
Ok(-0.0015)
"#
    );
}

#[test]
fn from_json_skips_a_key_no_field_has_and_fills_an_optional_one_with_none() {
    let source = format!(
        r#"{TYPES}
Pick {{
    id: I64
    nick: Text?
}}

main {{
    print(from_json<Pick>("\{{ \"skip\": [1, \{{\"a\": [true, null]}}, \"x\"], \"id\": 3 }}"))
    print(from_json<Pick>("\{{\"id\": 3, \"nick\": null}}"))
    print(from_json<Pick>("\{{\"id\": 3, \"nick\": \"n\"}}"))
    print(from_json<[Ip: I64]>("\{{\"V4\": 4}}"))
    print(from_json<[I64: Text]>("\{{\"7\": \"seven\"}}"))
}}
"#
    );
    assert_eq!(
        freed(&source),
        r#"Ok(Pick { id: 3 nick: None })
Ok(Pick { id: 3 nick: None })
Ok(Pick { id: 3 nick: Some("n") })
Ok([V4: 4])
Ok([7: "seven"])
"#
    );
}

#[test]
fn an_error_of_from_json_names_the_path_the_line_and_the_column() {
    let source = format!(
        r#"{TYPES}
Shape {{
    points: [Point]
}}

main {{
    print(from_json<Shape>("\{{\"points\": [\{{\"x\": 1, \"y\": 2}},\n  \{{\"x\": 3, \"y\": \"a\"}}]}}"))
    print(from_json<Shape>("\{{\"points\": [\{{\"x\": 1}}]}}"))
    print(from_json<Point>("\{{\"x\": 1, \"y\": null}}"))
    print(from_json<Point>("\{{\"x\": 1, \"y\": 2}} 3"))
    print(from_json<[F64]>("[1, 2"))
    print(from_json<Ip>("\"V5\""))
    print(from_json<Move>("\{{\"Step\": [1]}}"))
    print(from_json<[I64: F64]>("\{{\"a\": 1}}"))
    print(from_json<Text>("\"é\n\""))
}}
"#
    );
    assert_eq!(
        freed(&source),
        r#"Err("points[1].y at 2:17: expected a number, found \"\"\"")
Err("points[0] at 1:13: the key \"y\" is missing")
Err("y at 1:15: expected a number, found \"n\"")
Err("1:18: expected the end of the text, found \"3\"")
Err("[1] at 1:6: expected `,` or `]`, found the end of the text")
Err("1:1: expected a case of Ip with no value, found \"\"\"")
Err("Step[0] at 1:12: expected `,`, found \"]\"")
Err("1:2: expected a key that is a number of the type I64, found \"a\"")
Err("1:3: a text holds a byte below 32 only as an escape, found the byte 10")
"#
    );
}

#[test]
fn json_stops_at_a_number_it_cannot_write() {
    let source = format!(
        r#"{TYPES}
main {{
    print(json(Point {{ x: 1 y: 2 }}))
    print(json([Point {{ x: 1 y: exp(1000) }}]))
}}
"#
    );
    let (printed, told) = stops(&source);
    assert_eq!(printed, "{\"x\":1,\"y\":2}\n");
    assert_eq!(told, "error: json cannot write inf, at [0].y\n");
}

#[test]
fn json_refuses_a_type_it_cannot_write_while_the_program_is_built() {
    assert_eq!(
        error("main {\n    half: F64 -> F64 = a / 2\n    print(json(half))\n}\n"),
        "main.hl:3:11: json cannot write F64 -> F64, in line 176 of `value` with `T` as `F64 -> F64`"
    );
    assert_eq!(
        error("main {\n    x: Option<Text?> = None\n    print(json(x))\n}\n"),
        "main.hl:3:11: json cannot write an option inside an option, Text??, in line 95 of `value` with `T` as `Text??`"
    );
    assert_eq!(
        error("Shape {\n    Circle(F64)\n}\n\nmain {\n    print(json([Shape.Circle(1): 1]))\n}\n"),
        "main.hl:6:11: json writes a key of an enum only when no case holds a value, and a case of Shape holds one, in line 70 of `value` with `T` as `[Shape: I64]`"
    );
}

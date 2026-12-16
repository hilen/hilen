//! Enums: a type whose value is 1 of its cases, the values a case holds,
//! the methods of an enum, and a match, which runs the arm of the case.

use std::fs::read_to_string;

use super::{build, error, folder, freed, hilen, run, run_in};

/// The enum most of the tests on mistakes work with. It takes 5 lines.
const IP: &str = "Ip {\n    V4\n    V6\n}\n\n";

/// An enum whose cases hold values. It takes 6 lines.
const SHAPE: &str = "Shape {\n    Circle(F64)\n    Rect(F64 F64)\n    Dot\n}\n\n";

#[test]
fn a_match_gives_the_value_of_the_arm_of_its_case() {
    let source = r"Ip {
    V4
    V6
}

main {
    ip = Ip.V4
    number: F64 = ip {
        V4 4
        V6 6
    }
    print(number)
    ip {
        V4 {
            print(ip)
        }
        V6 {
            print(0)
        }
    }
    print(Ip.V6 { V4 4 V6 6 })
}
";
    assert_eq!(run(source), "4\nV4\n6\n");
}

/// Like the ones of a struct, the methods of an enum stand in a block of
/// their own.
#[test]
fn an_enum_has_its_methods_in_a_block_of_their_own() {
    let source = r"Ip {
    V4
    V6
}

Ip {
    bits = self {
        V4 32
        V6 128
    }

    bigger Ip {
        if bits > a.bits { self } else { a }
    }

    flip {
        self = self {
            V4 V6
            V6 V4
        }
    }
}

Ip {
    - = self {
        V4 V6
        V6 V4
    }
}

main {
    ip = Ip.V4
    other: Ip = V6
    print(ip.bits)
    print(ip.bigger(V6))
    print(other.bits)
    ip.flip()
    print(ip)
    print(-ip)
}
";
    assert_eq!(run(source), "32\nV6\n128\nV6\nV4\n");
    assert_eq!(
        error("Ip {\n    V4\n    V6\n\n    bits = 32\n}\n"),
        "main.hl:5:5: a method of `Ip` stands in a block of its own, `Ip { .. }` with no cases"
    );
    assert_eq!(
        error(&format!("{IP}Ip {{\n    bits = 32\n    V8\n}}\n")),
        "main.hl:8:5: a case of `Ip` stands in the block of its cases, `Ip { .. }` with no methods"
    );
    assert_eq!(
        error("Ip {\n    V4\n    x: F64\n}\n"),
        "main.hl:3:5: an enum holds cases, each starts with a capital letter, like `V4`"
    );
}

#[test]
fn a_case_holds_values_and_its_arm_names_them() {
    let source = r"Shape {
    Circle(F64)
    Rect(F64 F64)
    Dot
}

Shape {
    area = self {
        Circle(r) 3 * r^2
        Rect(w h) w * h
        Dot 0
    }

    scaled F64 {
        self {
            Circle(r) Circle(r * a)
            Rect(w h) Rect(w * a h * a)
            Dot Dot
        }
    }

    * F64 = scaled(a)
}

main {
    s = Shape.Rect(3 4)
    print(s)
    print(s.area)
    print(s.scaled(2))
    print(s * 2)
    print(Shape.Circle(2).area)
    print(Shape.Dot)
    s {
        Circle(r) print(r)
        Rect(_ h) print(h)
        _ print(0)
    }
    s {
        Circle(r) print(r)
        _ print(0)
    }
}
";
    assert_eq!(
        run(source),
        "Rect(3 4)\n12\nRect(6 8)\nRect(6 8)\n12\nDot\n4\n0\n"
    );
}

/// The values of a case have no `,` between them. So a `-` with a space
/// in front of it and none behind it starts the next value.
#[test]
fn a_minus_right_at_a_value_of_a_case_starts_it() {
    let source = format!(
        "{SHAPE}main {{
    print(Shape.Rect(3 -4))
    print(Shape.Rect(3 - 4 2))
    print(Shape.Rect(3-4 -2))
    print(Shape.Rect(-3 (-4)))
}}
"
    );
    assert_eq!(
        run(&source),
        "Rect(3 -4)\nRect(-1 2)\nRect(-1 -2)\nRect(-3 -4)\n"
    );
}

#[test]
fn a_template_enum_takes_its_t_from_its_values_or_its_place() {
    let source = r"Maybe {
    Some(T)
    None
    Kukareku(F64)
}

Maybe {
    value_or T = self {
        Some(v) v
        None a
        Kukareku(_) a
    }
}

describe(o: Maybe<F64>, base: F64) {
    o {
        Some(v) v + base
        None base
        Kukareku(k) -k
    }
}

main {
    some = Maybe.Some(5)
    print(some)
    print(describe(some, 1))
    print(describe(None, 1))
    print(describe(Kukareku(2), 1))
    print(some.value_or(0))
    nothing: Maybe<C> = None
    print(nothing.value_or(2i))
    print(nothing)
    print(Maybe.Some(3 + 4i))
}
";
    assert_eq!(
        run(source),
        "Some(5)\n6\n1\n-2\n5\nC { r: 0 i: 2 }\nNone\nSome(C { r: 3 i: 4 })\n"
    );
}

#[test]
fn enums_and_structs_hold_each_other() {
    let source = r"Point {
    x: F64
    y: F64
}

Shape {
    Circle(F64)
    Dot
}

Body {
    shape: Shape
    at: Point
}

Event {
    Moved(Point)
    Hit(Body F64)
    Quit
}

main {
    ball = Body { shape: Circle(1) at: Point { x: 2 y: 3 } }
    print(ball)
    e = Event.Hit(ball 10)
    print(e)
    e {
        Moved(p) print(p)
        Hit(body force) {
            body.shape {
                Circle(r) print(r * force)
                Dot print(0)
            }
        }
        Quit print(0)
    }
    print(Event.Moved(Point { x: 1 y: 2 }))
    print(Event.Quit)
}
";
    assert_eq!(
        run(source),
        "Body { shape: Circle(1) at: Point { x: 2 y: 3 } }
Hit(Body { shape: Circle(1) at: Point { x: 2 y: 3 } } 10)
10
Moved(Point { x: 1 y: 2 })
Quit
"
    );
}

/// A case with no enum in front of it takes its enum from its place: the
/// type behind a `->`, and the other block of an `if`.
#[test]
fn a_bare_case_takes_its_enum_from_its_place() {
    let source = r"Sign {
    Negative
    Zero
    Positive
}

sign_of(x: F64, y: F64) -> Sign {
    if x < y { Negative } else if x == y { Zero } else { Positive }
}

steps F64 = if a <= 0 { Sign.Zero } else if a > 100 { Positive } else { steps(a - 1) }

main {
    print(sign_of(-2, 0))
    print(sign_of(0, 0))
    print(sign_of(5, 0))
    print(steps(3))
    print(steps(300))
}
";
    assert_eq!(run(source), "Negative\nZero\nPositive\nZero\nPositive\n");
}

#[test]
fn a_match_has_1_arm_for_each_case() {
    let main = |arms: &str| format!("{IP}main {{\n    ip = Ip.V4\n    ip {{\n{arms}    }}\n}}\n");
    assert_eq!(
        error(&main("        V4 print(4)\n")),
        "main.hl:8:8: this match has no arm for `V6`, add one, or `_` for every case that is left"
    );
    assert_eq!(
        error(&main("        V4 print(4)\n        V4 print(5)\n")),
        "main.hl:10:9: `V4` has an arm already"
    );
    assert_eq!(
        error(&main("        _ print(0)\n        V6 print(6)\n")),
        "main.hl:10:9: `_` stands for every case that is left, so no arm stands behind it"
    );
    assert_eq!(
        error(&main("        V5 print(5)\n")),
        "main.hl:9:9: `Ip` has no case `V5`"
    );
    assert_eq!(
        error(&main("        V4\n        4\n        V6 6\n")),
        "main.hl:9:9: an arm has its value on the line of its case, like `V4 4` or `V4 { .. }`"
    );
    assert_eq!(
        error(&format!(
            "{IP}main {{\n    ip = Ip.V4\n    x = ip {{\n        V4 1\n        V6 print(1)\n    }}\n}}\n"
        )),
        "main.hl:10:12: this arm gives no value, but the arm before it gives an `I64`"
    );
    assert_eq!(
        error(&format!(
            "{IP}main {{\n    x = 3\n    x {{\n        V4 print(1)\n    }}\n}}\n"
        )),
        "main.hl:8:7: a number has no cases, only the value of an enum has arms"
    );
    assert_eq!(
        error(&format!(
            "{IP}N = Ip.V4 {{\n    V4 1\n    V6 2\n}}\n\nmain {{\n    print(N)\n}}\n"
        )),
        "main.hl:6:11: the value of a constant has no arms, a function can have them"
    );
}

#[test]
fn an_arm_names_every_value_of_its_case() {
    let arm = |arm: &str| {
        error(&format!(
            "{SHAPE}main {{\n    s = Shape.Dot\n    s {{\n        {arm}\n        _ 0\n    }}\n}}\n"
        ))
    };
    assert_eq!(
        arm("Rect(w) w"),
        "main.hl:10:9: `Rect` holds 2 values, but this arm names 1"
    );
    assert_eq!(
        arm("Circle 1"),
        "main.hl:10:9: `Circle` holds 1 value, so its arm has a name for each right behind it, like `Circle(x)`, with `_` for one it does not use"
    );
    assert_eq!(
        arm("Dot(d) 1"),
        "main.hl:10:9: `Dot` holds no value, so its arm has no `()`"
    );
    assert_eq!(
        arm("Rect(w, h) w"),
        "main.hl:10:15: the names of a case have no `,` between them"
    );
}

#[test]
fn a_case_gets_as_many_values_as_it_holds() {
    let value = |expr: &str| error(&format!("{SHAPE}main {{\n    print({expr})\n}}\n"));
    assert_eq!(
        value("Shape.Rect(1)"),
        "main.hl:8:17: `Rect` holds 2 values, but 1 is given"
    );
    assert_eq!(
        value("Shape.Circle"),
        "main.hl:8:17: `Circle` holds 1 value, write it in `()` behind it, like `Circle(..)`"
    );
    assert_eq!(
        value("Shape.Rect(1, 2)"),
        "main.hl:8:23: the values of a case have no `,` between them"
    );
    assert_eq!(
        value("Shape.Dot()"),
        "main.hl:8:20: `Dot` holds no value here, so it has no `()`"
    );
    assert_eq!(
        value("Shape.Square(1)"),
        "main.hl:8:17: `Shape` has no case `Square`"
    );
}

/// A match can be written like Rust: `match` in front of the value, the
/// enum in front of a case and a `=>` behind it. Each of them can stand
/// or not, in any arm.
#[test]
fn a_match_can_write_match_its_enums_and_arrows() {
    let source = r"Shape {
    Circle(F64)
    Rect(F64 F64)
}

main {
    shape = Shape.Rect(3 4)
    match shape {
        Shape.Circle(r: F64) => { print(r) }
        Shape.Rect(w h) => {
            print(w * h)
        }
    }
    area = match shape {
        Circle(r) => PI * r^2
        Rect(w h) w * h
    }
    print(area)
    shape {
        Shape.Circle(_) => print(0)
        _ print(1)
    }
    found: I64? = 7
    match found {
        Option<I64>.Some(n) => print(n)
        Option.None => {}
    }
    match Shape.type {
        Type.Enum(info) => print(info.cases.count)
        _ {}
    }
}
";
    assert_eq!(run(source), "12\n12\n1\n7\n2\n");
}

#[test]
fn an_arm_names_only_the_enum_of_the_value() {
    assert_eq!(
        error(&format!(
            "{IP}{SHAPE}main {{\n    match Ip.V4 {{\n        Shape.Dot => print(1)\n        _ => print(2)\n    }}\n}}\n"
        )),
        "main.hl:14:9: the value of this match is `Ip`, so its arms have no case of `Shape`"
    );
    assert_eq!(
        error(&format!(
            "{IP}main {{\n    match Ip.type {{\n        Ip.Enum(info) => print(1)\n        _ => print(2)\n    }}\n}}\n"
        )),
        "main.hl:8:9: a match on a type has the cases of `Type`, so its arms have no case of `Ip`"
    );
}

#[test]
fn a_case_needs_its_enum_where_the_type_is_not_known() {
    assert_eq!(
        error(&format!("{IP}main {{\n    x = V4\n}}\n")),
        "main.hl:7:9: `V4` is a case of `Ip`, write `Ip.V4` where the type is not known"
    );
    assert_eq!(
        error(&format!("{IP}main {{\n    print(Ip {{ }})\n}}\n")),
        "main.hl:7:11: `Ip` is an enum, a value of it is 1 of its cases, like `Ip.V4`"
    );
    assert_eq!(
        error("Point { x: F64 y: F64 }\n\nmain {\n    print(Point.X)\n}\n"),
        "main.hl:4:11: `Point` is a struct, only an enum has cases"
    );
}

#[test]
fn an_enum_has_each_case_once_and_never_holds_itself() {
    assert_eq!(
        error("Ip {\n    V4\n    V4\n}\n"),
        "main.hl:3:5: case `V4` is defined twice"
    );
    assert_eq!(
        error("List {\n    Cons(F64 List)\n    Empty\n}\n"),
        "main.hl:2:5: an enum cannot hold itself, its value would never end, but `List` holds itself through this case"
    );
    assert_eq!(
        error("Shape {\n    Rect(F64, F64)\n}\n"),
        "main.hl:2:13: the types of a case have no `,` between them"
    );
}

/// The cases of an enum of a library and its methods, with the comments
/// above them.
const GEO_SHAPES: &str = "// A shape of the plane.
Shape {
    // A circle by its radius.
    Circle(F64)
    Square(F64)
}

Shape {
    // The area.
    area = self {
        Circle(r) 3 * r^2
        Square(s) s^2
    }
}
";

#[test]
fn a_library_gives_its_enums_with_their_methods() {
    let dir = folder(&[
        ("geo/hilen.toml", "[package]\nname = \"geo\"\n"),
        ("geo/shapes.hl", GEO_SHAPES),
        ("geo/export.hl", "Shape\n"),
        (
            "app/hilen.toml",
            "[package]\nname = \"app\"\n\n[dependencies]\ngeo = { path = \"../geo\" }\n",
        ),
        (
            "app/main.hl",
            "main {
    s = geo.Shape.Square(3)
    print(s.area)
    print(s)
    s {
        Circle(r) print(r)
        Square(side) print(side)
    }
}
",
        ),
    ]);
    assert_eq!(run_in(&dir, "app"), "9\nSquare(3)\n3\n");
    let output = hilen(&dir, &["export", "geo"]);
    assert!(output.status.success());
    assert_eq!(
        String::from_utf8(output.stdout).unwrap(),
        "// A shape of the plane.
Shape {
    // A circle by its radius.
    Circle(F64)
    Square(F64)
}

Shape {
    // The area.
    area -> F64 = self {
        Circle(r) 3 * r^2
        Square(s) s^2
    }
}
"
    );
}

/// An enum whose cases hold no values is an enum of C, 1 byte wide. Its
/// spare values are the `None` of an `Option` of it.
#[test]
fn an_enum_with_no_values_is_an_enum_of_c() {
    let source = r"Season {
    Winter
    Spring
    Summer
    Fall
}

Day {
    season: Season
    warm: Bool
}

main {
    now = Season.Summer
    print(now)
    later: Season? = None
    print(later)
    later = Season.Fall
    print(later)
    print(Day { season: Season.Spring warm: true })
    rain: [Season: F64] = [Winter: 90 Fall: 120]
    print(rain[Fall])
    print(rain.contains(Summer))
}
";
    let (dir, output) = build(source);
    assert!(
        output.status.success(),
        "{}",
        String::from_utf8_lossy(&output.stderr)
    );
    let c = read_to_string(dir.path().join("target/.c/main/main.c")).unwrap();
    assert!(
        c.contains(
            "typedef enum Season : uint8_t {\n    SEASON_WINTER,\n    SEASON_SPRING,\n    SEASON_SUMMER,\n    SEASON_FALL\n} Season;\n"
        ),
        "{c}"
    );
    assert!(!c.contains(".tag"), "{c}");
    assert_eq!(
        run(source),
        "Summer\nNone\nSome(Fall)\nDay { season: Spring warm: true }\n120\nfalse\n"
    );
}

/// A match is a `switch` of C. A `break` in an arm leaves the loop around
/// the match, not only the `switch`, in each kind of loop.
#[test]
fn a_match_is_a_switch_and_its_break_leaves_the_loop() {
    let source = r"Step {
    Go
    Skip
    Stop
}

Shape {
    Circle(F64)
    Rect(F64 F64)
}

main {
    steps = [Step.Go Step.Skip Step.Go Step.Stop Step.Go]
    gone = 0
    for step in steps {
        step {
            Go { gone += 1 }
            Skip { continue }
            Stop { break }
        }
    }
    print(gone)
    turns = 0
    while turns < 10 {
        turns += 1
        now = if turns == 3 { Step.Stop } else { Step.Go }
        now {
            Stop { break }
            _ {}
        }
    }
    print(turns)
    last = 0
    for i = 1..=10 {
        last = i
        at = if i == 4 { Step.Stop } else { Step.Skip }
        at {
            Stop { break }
            _ {}
        }
    }
    print(last)
    shape = Shape.Rect(2 3)
    area = shape {
        Circle(r) 3 * r^2
        Rect(w h) w * h
    }
    print(area)
}
";
    let (dir, output) = build(source);
    assert!(
        output.status.success(),
        "{}",
        String::from_utf8_lossy(&output.stderr)
    );
    let c = read_to_string(dir.path().join("target/.c/main/main.c")).unwrap();
    assert!(c.contains("case STEP_STOP: {"), "{c}");
    assert!(c.contains(".tag) {"), "{c}");
    assert!(c.contains("goto done"), "{c}");
    assert_eq!(run(source), "2\n3\n4\n6\n");
}

/// A match on a local or a field of one reads it where it is, with no
/// copy. An arm that changes the local still has the parts of the case it
/// matched.
#[test]
fn a_match_on_a_local_or_a_field_reads_it_with_no_copy() {
    let source = r#"Season {
    Winter
    Spring
}

Season {
    name = self {
        Winter "Winter"
        Spring "Spring"
    }
}

Note {
    Blank
    Said(Text)
}

Day {
    season: Season
    note: Note
}

Day {
    warm = self.season {
        Winter false
        Spring true
    }
}

Shape {
    Circle(F64)
    Rect(F64 F64)
}

main {
    season = Season.Spring
    print(season.name)
    day = Day { season: Season.Winter note: Note.Said("snow") }
    print(day.warm)
    day.note {
        Blank print("blank")
        Said(text) print(text)
    }
    shape = Shape.Rect(2 3)
    area = shape {
        Circle(r) 3 * r^2
        Rect(w h) {
            shape = Shape.Circle(10)
            w * h
        }
    }
    print(area)
    print(shape)
}
"#;
    let (dir, output) = build(source);
    assert!(
        output.status.success(),
        "{}",
        String::from_utf8_lossy(&output.stderr)
    );
    let c = read_to_string(dir.path().join("target/.c/main/main.c")).unwrap();
    for read in [
        "switch (self) {",
        "switch (self->season) {",
        "switch (day.note.tag) {",
        "switch (shape.tag) {",
    ] {
        assert!(c.contains(read), "{read}: {c}");
    }
    assert!(!c.contains(" value = "), "{c}");
    assert_eq!(freed(source), "Spring\nfalse\nsnow\n6\nCircle(10)\n");
}

/// The case of an enum with values is of an enum of C of its own, and so is
/// the one of an `Option` or a `Result` of the standard library, so the C
/// names each case.
#[test]
fn the_case_of_an_enum_with_values_is_an_enum_of_c() {
    let source = r#"Valued {
    A
    SomeInteger(I32)
    SomeText(Text)
}

main {
    valued = Valued.SomeText("hi")
    valued {
        A {}
        SomeInteger(integer) print(integer)
        SomeText(text) print(text)
    }
    small: I32? = Some(3)
    print(small)
    xs = [4 5]
    xs.first {
        Some(x) print(x)
        None print("none")
    }
    read_file("no/such/file.txt") {
        Ok(text) print(text)
        Err(_) print("no file")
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
    for named in [
        "typedef enum Valued_Case : uint8_t {",
        "    Valued_Case tag;",
        "case VALUED_SOME_TEXT: {",
        "OPTION_SOME",
        "RESULT_OK",
    ] {
        assert!(c.contains(named), "{named}: {c}");
    }
    assert!(!c.contains("OPTION_I32_"), "{c}");
    assert!(!c.contains(".tag == 0") && !c.contains("case 0:"), "{c}");
    assert_eq!(run(source), "hi\nSome(3)\n4\nno file\n");
}

#[test]
fn nested_cases_fall_through_and_bind_only_on_success() {
    let source = r"Shape {
    Circle(I64)
    Rect(I64 I64)
    Dot
}

size(value: Shape?) -> I64 = value {
    Some(Circle(radius)) radius
    Some(Rect(w h)) w * h
    _ 0
}

main {
    print(size(Some(Circle(7))))
    print(size(Some(Rect(3 4))))
    print(size(Some(Dot)))
    print(size(None))
}";
    assert_eq!(run(source), "7\n12\n0\n0\n");
    let missing = source.replace("_ 0", "None 0");
    assert!(error(&missing).contains("no arm for `Dot`"));
}

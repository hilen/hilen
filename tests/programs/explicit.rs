//! Explicit code: the same program with every name, type and step the
//! compiler finds written out. Every explicit text is implicit code too,
//! so each form here builds as it stands.

use std::{path::Path, process::Command};

use tempfile::tempdir;

use super::{compiler_path, error, error_in, folder, freed, hilen, run};

#[test]
fn functions_have_their_whole_head() {
    let source = r"fn double(a: F64) -> F64 {
    return 2.0 * a
}

fn twice(f: F64 -> F64, x: F64) -> F64 {
    return f(f(x))
}

fn moved(mut a: F64) -> F64 {
    a += 1.0
    return a
}

fn named(x: F64) -> F64 {
    return x * 10.0
}

fn main() -> Void {
    print(double(4.0))
    print(twice(double, 3.0))
    print(moved(1.0))
    print(named(2.0))
}
";
    assert_eq!(run(source), "8\n12\n2\n20\n");
}

#[test]
fn a_function_made_in_place_has_its_head_written() {
    let source = r#"fn twice(f: F64 -> F64, x: F64) -> F64 {
    return f(f(x))
}

fn main() -> Void {
    let half: F64 -> F64 = fn(a: F64) -> F64 { return a / 2.0 }
    print(half(5.0))
    print(twice(fn(a: F64) -> F64 { return a + 1.0 }, 3.0))
    let step: F64 = 10.0
    let add: (F64, F64) -> F64 = fn[step](a: F64, b: F64) -> F64 { return a + b + step }
    print(add(1.0, 2.0))
    let prices: [F64] = [3.5 1.0 2.0]
    print(prices.map(fn(a: F64) -> F64 { return 2.0 * a }))
    print(prices.map(fn(a: F64) -> Text { return "<{a}>" }))
    print(prices.sorted_by(fn(x: F64, y: F64) -> Bool { return x > y }))
}
"#;
    assert_eq!(
        run(source),
        "2.5\n5\n13\n[7 2 4]\n[\"<3.5>\" \"<1>\" \"<2>\"]\n[3.5 2 1]\n"
    );
}

#[test]
fn types_say_what_they_are() {
    let source = r"struct Point {
    x: F64
    y: F64
}

impl Point {
    fn length(self: Point) -> F64 {
        return sqrt(self.x * self.x + self.y * self.y)
    }

    fn shift(mut self: Point, a: F64) -> Void {
        self.x += a
    }

    static fn origin() -> Point {
        return Point { x: 0.0 y: 0.0 }
    }
}

enum Shape {
    Circle(F64)
    Rect(F64 F64)
}

impl Shape {
    fn area(self: Shape) -> F64 {
        return self {
            Circle(r: F64) PI * r * r
            Rect(w: F64 h: F64) w * h
        }
    }
}

const HALF: F64 = 0.5

fn main() -> Void {
    let p: Point = Point { x: 3.0 y: 4.0 }
    print(p.length())
    p.shift(1.0)
    print(p)
    print(Point.origin())
    let shape: Shape = Shape.Rect(3.0 4.0)
    print(shape.area())
    print(HALF)
    for i: I64 = 1..=2 {
        print(i)
    }
    for x: F64 in [1.5 2.5] {
        print(x)
    }
}
";
    assert_eq!(
        run(source),
        "5\nPoint { x: 4 y: 4 }\nPoint { x: 0 y: 0 }\n12\n0.5\n1\n2\n1.5\n2.5\n"
    );
}

#[test]
fn templates_write_their_types_at_each_use() {
    let source = r"struct Pair<T> {
    first: T
    second: T
}

fn square<T>(a: T) -> T {
    return a * a
}

fn main() -> Void {
    let pair: Pair<I64> = Pair<I64> { first: 1 second: 2 }
    print(pair)
    print(square<F64>(1.5))
    let x: Option<F64> = Option<F64>.Some(5.0)
    print(x)
    let none: Option<I64> = Option<I64>.None
    print(none)
}
";
    assert_eq!(
        run(source),
        "Pair { first: 1 second: 2 }\n2.25\nSome(5)\nNone\n"
    );
}

#[test]
fn clones_drops_and_weak_values_are_calls() {
    let source = r#"struct File {
    name: Text
}

impl File {
    fn drop(self: File) -> Void {
        print("close {self.name}")
    }
}

struct Ticket {
    number: I64
}

impl Ticket {
    fn clone(self: Ticket) -> Void {
        print("clone of ticket {self.number}")
    }
}

struct Node {
    name: Text
    parent: Weak<Node>
}

fn main() -> Void {
    let file: File = File { name: "notes.txt" }
    let kept: File = file
    print("open {kept.name}")
    let ticket: Ticket = Ticket { number: 7 }
    let again: Ticket = ticket.clone()
    print(again.number)
    kept.drop()
    print("after")
    let root: Heap<Node> = Heap.new<Node>(Node { name: "root" parent: Weak.empty<Node>() })
    let kid: Heap<Node> = Heap.new<Node>(Node { name: "kid" parent: Weak.new(root) })
    print(kid.parent.alive())
    kid.drop()
    root.drop()
}
"#;
    assert_eq!(
        freed(source),
        "open notes.txt\nclone of ticket 7\n7\nclose notes.txt\nafter\ntrue\n"
    );
}

#[test]
fn let_makes_a_new_name() {
    let source = r"fn main() -> Void {
    let count = 1
    let total: F64 = 2.0
    let found: I64 = [1: 5].get(1) else { 0 }
    print(count + found)
    print(total)
}
";
    assert_eq!(run(source), "6\n2\n");
    assert_eq!(
        error("main {\n    let x = 1\n    let x = 2\n}\n"),
        "main.hl:3:9: `x` is already defined in this function"
    );
}

#[test]
fn a_test_has_a_head_like_a_function() {
    let source = r"fn add(x: F64, y: F64) -> F64 {
    return x + y
}

test fn adds() -> Void {
    expect(add(2.0, 2.0) == 4.0)
}

fn main() -> Void {
    print(add(1.0, 2.0))
}
";
    assert_eq!(run(source), "3\n");
    let dir = folder(&[("main.hl", "test fn adds() -> F64 {\n    expect(true)\n}\n")]);
    assert_eq!(
        error_in(&dir, &["test", "main.hl"]),
        "main.hl:1:19: test `adds` gives no value, so its head writes `-> Void` or nothing"
    );
}

#[test]
fn a_written_piece_has_to_be_right() {
    let point = "struct Point {\n    x: F64\n}\n\n";
    assert_eq!(
        error(&format!(
            "{point}impl Point {{\n    fn x2(mut self: Point) -> F64 {{\n        return self.x * 2.0\n    }}\n}}\n"
        )),
        "main.hl:6:15: `x2` does not change its value, so its `self` has no `mut`"
    );
    assert_eq!(
        error(&format!(
            "{point}impl Point {{\n    fn grow(self: Point) -> Void {{\n        self.x += 1.0\n    }}\n}}\n"
        )),
        "main.hl:6:13: `grow` changes its value, so its head writes `mut self`"
    );
    assert_eq!(
        error(&format!(
            "{point}impl Point {{\n    fn x2(self: Text) -> F64 {{\n        return self.x\n    }}\n}}\n"
        )),
        "main.hl:6:17: `self` of `x2` is a `Point`, but it is written as a `Text`"
    );
    assert_eq!(
        error("fn same(mut a: F64) -> F64 {\n    return a\n}\n"),
        "main.hl:1:13: `same` does not change `a`, so `a` has no `mut`"
    );
    assert_eq!(
        error("main {\n    for x: I64 in [1.5] {\n        print(x)\n    }\n}\n"),
        "main.hl:2:12: `x` is an `F64`, but it is written as an `I64`"
    );
}

#[test]
fn the_copies_of_a_function_made_in_place_are_listed_right() {
    assert_eq!(
        error(
            "main {\n    step = 1.0\n    f: F64 -> F64 = fn[step](a: F64) -> F64 { return a }\n    print(f(1.0))\n}\n"
        ),
        "main.hl:3:24: the function does not use `step` of the code around it, so `step` does not stand in its `[ ]`"
    );
    assert_eq!(
        error(
            "main {\n    step = 1.0\n    f: F64 -> F64 = fn[](a: F64) -> F64 { return a + step }\n    print(f(1.0))\n}\n"
        ),
        "main.hl:3:21: the function uses `step` of the code around it, so `step` stands in its `[ ]`"
    );
}

#[test]
fn clone_and_drop_fit_their_value() {
    assert_eq!(
        error(
            "File {\n    name: Text\n}\n\nFile {\n    drop {}\n}\n\nmain {\n    f = File { name: \"a\" }\n    g = f.clone()\n}\n"
        ),
        "main.hl:11:11: a `File` cannot be cloned, `File` has `drop` code and no `clone` code, so it is never copied"
    );
    assert_eq!(
        error("main {\n    x = 5\n    x.drop()\n}\n"),
        "main.hl:3:7: an `I64` has no `drop` of its own, so no code runs when it goes"
    );
    assert_eq!(
        error("main {\n    w = Weak.new(5)\n}\n"),
        "main.hl:2:18: a `Heap<T>` is needed here, but this is an `I64`"
    );
}

#[test]
fn a_builder_has_its_type_written() {
    let source = r#"struct Point {
    x: F64
}

enum Move {
    Turn(F64)
    Stop
}

fn main() -> Void {
    Point.type {
        Struct(info: StructType) {
            let draft: Builder<Point> = info.builder()
            draft.set(info.fields[0], 3.0)
            print(draft.build())
        }
        _ {}
    }
    Move.type {
        Enum(info) {
            info.case("Turn") {
                Some(turn) {
                    let draft: Builder<Move.Turn> = turn.builder()
                    draft.set(turn.fields[0], 90.0)
                    print(draft.build())
                }
                None {}
            }
        }
        _ {}
    }
}
"#;
    assert_eq!(run(source), "Some(Point { x: 3 })\nSome(Turn(90))\n");
    assert_eq!(
        error(
            "main {\n    Point.type {\n        Struct(info) {\n            d: Builder<Text> = info.builder\n        }\n        _ {}\n    }\n}\n\nPoint {\n    x: F64\n}\n"
        ),
        "main.hl:4:24: a `Builder` builds a struct or a case of an enum"
    );
    assert_eq!(
        error(
            "main {\n    Point.type {\n        Struct(info) {\n            d = info.builder()\n            print(d.build(1))\n        }\n        _ {}\n    }\n}\n\nPoint {\n    x: F64\n}\n"
        ),
        "main.hl:5:21: wrong number of arguments for `build`: 0 needed, 1 given"
    );
}

#[test]
fn a_function_on_a_known_list_has_its_head_written() {
    let source = r#"struct Point {
    x: F64
    y: F64
}

fn main() -> Void {
    Point.type {
        Struct(info: StructType) {
            print(info.fields.map(fn(a: Field) -> Text { return a.name }))
            print(info.fields.filter(fn(a: Field) -> Bool { return a.type == F64.type }).count())
            print(info.fields.map(fn(field: Field) -> I64 { return field.index }))
        }
        _ {}
    }
}
"#;
    assert_eq!(run(source), "[\"x\" \"y\"]\n2\n[0 1]\n");
    assert_eq!(
        error(
            "Point {\n    x: F64\n}\n\nmain {\n    Point.type {\n        Struct(info) {\n            print(info.fields.map(fn(a: Field) -> Text {\n                b = a.name\n                return b\n            }))\n        }\n        _ {}\n    }\n}\n"
        ),
        "main.hl:8:35: this array is known while the program is built, so its method runs then, with a function that gives 1 value, like `fn(a: Field) -> Text { return a.name }`"
    );
}

#[test]
fn a_number_of_a_template_has_its_type_written() {
    let source = "fn half<T>(a: T) -> T {\n    return a / T(2)\n}\n\nfn below<T>(a: T) -> T {\n    return a - T(-1)\n}\n\nfn main() -> Void {\n    print(half<I64>(9))\n    print(half<F64>(9.0))\n    print(below<F64>(9.5))\n}\n";
    assert_eq!(run(source), "4\n4.5\n10.5\n");
    assert_eq!(
        error("twice T -> T = a * T(2)\n\nmain {\n    print(twice(\"x\"))\n}\n"),
        "main.hl:4:11: `T(..)` gives a number, but `T` is a `Text` here, in line 1 of `twice` with `T` as `Text`"
    );
}

#[test]
fn drops_are_calls_where_they_run() {
    let source = r#"struct File {
    name: Text
}

impl File {
    fn drop(self: File) -> Void {
        print("close {self.name}")
    }
}

fn half(a: F64) -> Result<F64> {
    return if a >= 0.0 {
        Result<F64>.Ok(a / 2.0)
    } else {
        Result<F64>.Err("{a} is below 0")
    }
}

fn twice(a: F64) -> Result<F64> {
    let f: File = File { name: "kept" }
    let h: F64 = half(a) {
        Ok(found: F64) found
        Err(why: Text) {
            f.drop()
            return Result<F64>.Err(why)
        }
    }
    f.drop()
    return Result<F64>.Ok(h * 4.0)
}

fn label(a: I64) -> Text {
    let f: File = File { name: "notes {a}" }
    let value: Text = f.name.clone()
    f.drop()
    return value
}

fn main() -> Void {
    for i: I64 = 1..=2 {
        let round: File = File { name: "round {i}" }
        if i == 2 {
            round.drop()
            break
        }
        print("in round {i}")
        round.drop()
    }
    print(twice(-1.0))
    print(label(7))
}
"#;
    assert_eq!(
        run(source),
        "in round 1\nclose round 1\nclose round 2\nclose kept\nErr(\"-1 is below 0\")\nclose notes 7\nnotes 7\n"
    );
}

/// Explicit code writes each drop where it runs: in an `else` for a value
/// that moved in the other branch, behind the line of a value with no
/// name, at the end of an arm for the names it gives, and for a value that
/// holds one with a `drop`.
#[test]
fn drops_are_written_where_they_run() {
    let file = Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/sources/line_drops.hl");
    let kept = tempdir().unwrap();
    let written = Command::new(compiler_path())
        .args(["explicit", file.to_str().unwrap()])
        .current_dir(kept.path())
        .env("XDG_CACHE_HOME", kept.path())
        .output()
        .unwrap();
    assert!(
        written.status.success(),
        "{}",
        String::from_utf8_lossy(&written.stderr)
    );
    assert_eq!(String::from_utf8(written.stdout).unwrap(), LINE_DROPS);
}

const LINE_DROPS: &str = r#"struct File {
    name: Text
}

impl File {
    fn drop(self: File) -> Void {
        print("close {self.name}")
    }
}

struct Folder {
    file: File
}

fn make(a: Text) -> File {
    return File { name: a }
}

fn open(a: Bool) -> Void {
    let f: File = File { name: "kept" }
    if a {
        let taken: File = f
        print("taken {taken.name}")
        taken.drop()
    } else {
        f.drop()
    }
    print("end of open")
}

fn main() -> Void {
    open(false)
    let value: File = make("no name")
    print(value.name)
    value.drop()
    make("not used").drop()
    let folder: Folder = Folder { file: File { name: "in folder" } }
    let kept: Option<File> = Option<File>.Some(File { name: "in option" })
    match kept {
        Option<File>.Some(held: File) => {
            print("held {held.name}")
            held.drop()
        }
        Option<File>.None => {
            print("none")
            kept.drop()
        }
    }
    print("end of main")
    folder.drop()
}
"#;

/// A match is written like Rust: `match` in front of the value, each case
/// with its enum in front of it and `=>` behind it, and the value of each
/// arm in `{ }`. An arm on 1 line of the source stays on 1 line, so the 2
/// sides keep the same lines.
#[test]
fn a_match_is_written_like_rust() {
    let dir = folder(&[("main.hl", MATCHES)]);
    let written = hilen(&dir, &["explicit", "main.hl"]);
    assert!(
        written.status.success(),
        "{}",
        String::from_utf8_lossy(&written.stderr)
    );
    assert_eq!(String::from_utf8(written.stdout).unwrap(), MATCHES_EXPLICIT);
}

const MATCHES: &str = r#"Shape {
    Circle(F64)
    Rect(F64 F64)
}

File {
    name: Text
}

File {
    drop {
        print("close {name}")
    }
}

area Shape -> F64 = a {
    Circle(r) PI * r^2
    Rect(w h) { w * h }
}

half F64 -> Result<F64> = if a >= 0 { Ok(a / 2) } else { Err("{a} is below 0") }

twice F64 -> Result<F64> {
    f = File { name: "kept" }
    h = half(a)?
    Ok(h * 4)
}

main {
    shape = Shape.Rect(3 4)
    shape {
        Circle(r) print(r)
        Rect(_ h) {
            print(h)
        }
    }
    print(area(shape))
    Shape.type {
        Enum(info) print(info.cases.count)
        _ {}
    }
    print(twice(-1))
}
"#;

const MATCHES_EXPLICIT: &str = r#"enum Shape {
    Circle(F64)
    Rect(F64 F64)
}

struct File {
    name: Text
}

impl File {
    fn drop(self: File) -> Void {
        print("close {self.name}")
    }
}

fn area(a: Shape) -> F64 {
    return match a {
        Shape.Circle(r: F64) => { PI * r^2.0 }
        Shape.Rect(w: F64 h: F64) => { w * h }
    }
}

fn half(a: F64) -> Result<F64> {
    return if a >= 0.0 {
        Result<F64>.Ok(a / 2.0)
    } else {
        Result<F64>.Err("{a} is below 0")
    }
}

fn twice(a: F64) -> Result<F64> {
    let f: File = File { name: "kept" }
    let h: F64 = match half(a) {
        Result<F64>.Ok(found: F64) => { found }
        Result<F64>.Err(why: Text) => {
            f.drop()
            return Result<F64>.Err(why)
        }
    }
    f.drop()
    return Result<F64>.Ok(h * 4.0)
}

fn main() -> Void {
    let shape: Shape = Shape.Rect(3.0 4.0)
    match shape {
        Shape.Circle(r: F64) => { print(r) }
        Shape.Rect(_ h: F64) => {
            print(h)
        }
    }
    print(area(shape))
    match Shape.type {
        Type.Enum(info: EnumType) => { print(info.cases.count()) }
        _ => {}
    }
    print(twice(-1.0))
}
"#;

/// An empty line stands between 2 items only where the source has one, so
/// both sides keep the same lines.
#[test]
fn an_empty_line_stands_between_items_only_where_the_source_has_one() {
    let source = "TAU = 2 * PI
HALF: F64 = 0.5
// A quarter of a whole.
QUARTER = HALF / 2

double F64 = 2 * a
main {
    print(double(QUARTER))
}
";
    let dir = folder(&[("main.hl", source)]);
    let written = hilen(&dir, &["explicit", "main.hl"]);
    assert!(
        written.status.success(),
        "{}",
        String::from_utf8_lossy(&written.stderr)
    );
    assert_eq!(
        String::from_utf8(written.stdout).unwrap(),
        "const TAU = 2 * PI
const HALF: F64 = 0.5
// A quarter of a whole.
const QUARTER = HALF / 2

fn double(a: F64) -> F64 {
    return 2.0 * a
}
fn main() -> Void {
    print(double(QUARTER))
}
"
    );
}

/// An array and a dictionary have their long names: the types `Array<T>`
/// and `Dictionary<K, V>`, and the values made by `new` and `empty`.
#[test]
fn a_list_is_written_with_its_long_names() {
    let dir = folder(&[("main.hl", LISTS)]);
    let written = hilen(&dir, &["explicit", "main.hl"]);
    assert!(
        written.status.success(),
        "{}",
        String::from_utf8_lossy(&written.stderr)
    );
    assert_eq!(String::from_utf8(written.stdout).unwrap(), LISTS_EXPLICIT);
}

const LISTS: &str = r#"main {
    primes = [2 3 5]
    empty: [I64] = []
    grid = [[1 0] [0 1]]
    ages = ["ann": 30 "john": 40]
    none: [Text: I64] = [:]
    print(primes)
    print(empty.count + none.count)
    print(grid[1])
    print(ages["ann"])
}
"#;

const LISTS_EXPLICIT: &str = r#"fn main() -> Void {
    let primes: Array<I64> = Array.new(2, 3, 5)
    let empty: Array<I64> = Array.empty()
    let grid: Array<Array<I64>> = Array.new(Array.new(1, 0), Array.new(0, 1))
    let ages: Dictionary<Text, I64> = Dictionary.new("ann": 30, "john": 40)
    let none: Dictionary<Text, I64> = Dictionary.empty()
    print(primes)
    print(empty.count() + none.count())
    print(grid[1])
    print(ages["ann"])
}
"#;

#[test]
fn typed_errors_keep_their_type_when_a_question_mark_expands() {
    let source = r#"File { name: Text }
File {
    drop { print(name) }
}

parse I64 -> Result<I64, I64> = Err(a)

read I64 -> Result<Void, I64> {
    f = File { name: "closed" }
    parse(a)?
    Ok
}

main {
    print(read(4))
}
"#;
    let dir = folder(&[("main.hl", source)]);
    let written = hilen(&dir, &["explicit", "main.hl"]);
    assert!(
        written.status.success(),
        "{}",
        String::from_utf8_lossy(&written.stderr)
    );
    let explicit = String::from_utf8(written.stdout).unwrap();
    assert!(explicit.contains("Err(why: I64)"), "{explicit}");
    assert_eq!(run(&explicit), "closed\nErr(4)\n");
}

//! Explicit code: the same program with every name, type and step the
//! compiler finds written out. Every explicit text is implicit code too,
//! so each form here builds as it stands.

use std::{
    fs::{copy, read_dir, write},
    path::Path,
    process::Command,
};

use tempfile::tempdir;

use super::{basics::programs, error, error_in, folder, freed, math, run};

#[test]
fn functions_have_their_whole_head() {
    let source = r"fn double(a: R) -> R {
    return 2.0 * a
}

fn twice(f: R -> R, x: R) -> R {
    return f(f(x))
}

fn moved(mut a: R) -> R {
    a += 1.0
    return a
}

fn named(x: R) -> R {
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
    let source = r#"fn twice(f: R -> R, x: R) -> R {
    return f(f(x))
}

fn main() -> Void {
    let half: R -> R = fn(a: R) -> R { return a / 2.0 }
    print(half(5.0))
    print(twice(fn(a: R) -> R { return a + 1.0 }, 3.0))
    let step: R = 10.0
    let add: (R, R) -> R = fn[step](a: R, b: R) -> R { return a + b + step }
    print(add(1.0, 2.0))
    let prices: [R] = [3.5 1.0 2.0]
    print(prices.map(fn(a: R) -> R { return 2.0 * a }))
    print(prices.map(fn(a: R) -> Text { return "<{a}>" }))
    print(prices.sorted_by(fn(x: R, y: R) -> Bool { return x > y }))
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
    x: R
    y: R
}

impl Point {
    fn length(self: Point) -> R {
        return sqrt(self.x * self.x + self.y * self.y)
    }

    fn shift(mut self: Point, a: R) -> Void {
        self.x += a
    }

    static fn origin() -> Point {
        return Point { x: 0.0 y: 0.0 }
    }
}

enum Shape {
    Circle(R)
    Rect(R R)
}

impl Shape {
    fn area(self: Shape) -> R {
        return self {
            Circle(r: R) PI * r * r
            Rect(w: R h: R) w * h
        }
    }
}

const HALF: R = 0.5

fn main() -> Void {
    let p: Point = Point { x: 3.0 y: 4.0 }
    print(p.length())
    p.shift(1.0)
    print(p)
    print(Point.origin())
    let shape: Shape = Shape.Rect(3.0 4.0)
    print(shape.area())
    print(HALF)
    for i: Z = 1..=2 {
        print(i)
    }
    for x: R in [1.5 2.5] {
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
    let pair: Pair<Z> = Pair<Z> { first: 1 second: 2 }
    print(pair)
    print(square<R>(1.5))
    let x: Option<R> = Option<R>.Some(5.0)
    print(x)
    let none: Option<Z> = Option<Z>.None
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
    number: Z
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
    let total: R = 2.0
    let found: Z = [1: 5].get(1) else { 0 }
    print(count + found)
    print(total)
}
";
    assert_eq!(run(source), "6\n2\n");
    assert_eq!(
        error("main {\n    let x = 1\n    let x = 2\n}\n"),
        "main.math:3:9: `x` is already defined in this function"
    );
}

#[test]
fn a_test_has_a_head_like_a_function() {
    let source = r"fn add(x: R, y: R) -> R {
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
    let dir = folder(&[("main.math", "test fn adds() -> R {\n    expect(true)\n}\n")]);
    assert_eq!(
        error_in(&dir, &["test", "main.math"]),
        "main.math:1:19: test `adds` gives no value, so its head writes `-> Void` or nothing"
    );
}

#[test]
fn a_written_piece_has_to_be_right() {
    let point = "struct Point {\n    x: R\n}\n\n";
    assert_eq!(
        error(&format!(
            "{point}impl Point {{\n    fn x2(mut self: Point) -> R {{\n        return self.x * 2.0\n    }}\n}}\n"
        )),
        "main.math:6:15: `x2` does not change its value, so its `self` has no `mut`"
    );
    assert_eq!(
        error(&format!(
            "{point}impl Point {{\n    fn grow(self: Point) -> Void {{\n        self.x += 1.0\n    }}\n}}\n"
        )),
        "main.math:6:13: `grow` changes its value, so its head writes `mut self`"
    );
    assert_eq!(
        error(&format!(
            "{point}impl Point {{\n    fn x2(self: Text) -> R {{\n        return self.x\n    }}\n}}\n"
        )),
        "main.math:6:17: `self` of `x2` is a `Point`, but it is written as a `Text`"
    );
    assert_eq!(
        error("fn same(mut a: R) -> R {\n    return a\n}\n"),
        "main.math:1:13: `same` does not change `a`, so `a` has no `mut`"
    );
    assert_eq!(
        error("main {\n    for x: Z in [1.5] {\n        print(x)\n    }\n}\n"),
        "main.math:2:12: `x` is an `R`, but it is written as a `Z`"
    );
}

#[test]
fn the_copies_of_a_function_made_in_place_are_listed_right() {
    assert_eq!(
        error(
            "main {\n    step = 1.0\n    f: R -> R = fn[step](a: R) -> R { return a }\n    print(f(1.0))\n}\n"
        ),
        "main.math:3:20: the function does not use `step` of the code around it, so `step` does not stand in its `[ ]`"
    );
    assert_eq!(
        error(
            "main {\n    step = 1.0\n    f: R -> R = fn[](a: R) -> R { return a + step }\n    print(f(1.0))\n}\n"
        ),
        "main.math:3:17: the function uses `step` of the code around it, so `step` stands in its `[ ]`"
    );
}

#[test]
fn clone_and_drop_fit_their_value() {
    assert_eq!(
        error(
            "File {\n    name: Text\n}\n\nFile {\n    drop {}\n}\n\nmain {\n    f = File { name: \"a\" }\n    g = f.clone()\n}\n"
        ),
        "main.math:11:11: a `File` cannot be cloned, `File` has `drop` code and no `clone` code, so it is never copied"
    );
    assert_eq!(
        error("main {\n    x = 5\n    x.drop()\n}\n"),
        "main.math:3:7: a `Z` has no `drop` of its own, so no code runs when it goes"
    );
    assert_eq!(
        error("main {\n    w = Weak.new(5)\n}\n"),
        "main.math:2:18: a `Heap<T>` is needed here, but this is a `Z`"
    );
}

#[test]
fn a_builder_has_its_type_written() {
    let source = r#"struct Point {
    x: R
}

enum Move {
    Turn(R)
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
            "main {\n    Point.type {\n        Struct(info) {\n            d: Builder<Text> = info.builder\n        }\n        _ {}\n    }\n}\n\nPoint {\n    x: R\n}\n"
        ),
        "main.math:4:24: a `Builder` builds a struct or a case of an enum"
    );
    assert_eq!(
        error(
            "main {\n    Point.type {\n        Struct(info) {\n            d = info.builder()\n            print(d.build(1))\n        }\n        _ {}\n    }\n}\n\nPoint {\n    x: R\n}\n"
        ),
        "main.math:5:21: wrong number of arguments for `build`: 0 needed, 1 given"
    );
}

#[test]
fn a_function_on_a_known_list_has_its_head_written() {
    let source = r#"struct Point {
    x: R
    y: R
}

fn main() -> Void {
    Point.type {
        Struct(info: StructType) {
            print(info.fields.map(fn(a: Field) -> Text { return a.name }))
            print(info.fields.filter(fn(a: Field) -> Bool { return a.type == R.type }).count())
            print(info.fields.map(fn(field: Field) -> Z { return field.index }))
        }
        _ {}
    }
}
"#;
    assert_eq!(run(source), "[\"x\" \"y\"]\n2\n[0 1]\n");
    assert_eq!(
        error(
            "Point {\n    x: R\n}\n\nmain {\n    Point.type {\n        Struct(info) {\n            print(info.fields.map(fn(a: Field) -> Text {\n                b = a.name\n                return b\n            }))\n        }\n        _ {}\n    }\n}\n"
        ),
        "main.math:8:35: this array is known while the program is built, so its method runs then, with a function that gives 1 value, like `fn(a: Field) -> Text { return a.name }`"
    );
}

#[test]
fn a_number_of_a_template_has_its_type_written() {
    let source = "fn half<T>(a: T) -> T {\n    return a / T(2)\n}\n\nfn below<T>(a: T) -> T {\n    return a - T(-1)\n}\n\nfn main() -> Void {\n    print(half<Z>(9))\n    print(half<R>(9.0))\n    print(below<R>(9.5))\n}\n";
    assert_eq!(run(source), "4\n4.5\n10.5\n");
    assert_eq!(
        error("twice T -> T = a * T(2)\n\nmain {\n    print(twice(\"x\"))\n}\n"),
        "main.math:4:11: `T(..)` gives a number, but `T` is a `Text` here, in line 1 of `twice` with `T` as `Text`"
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

fn half(a: R) -> Result<R> {
    return if a >= 0.0 {
        Result<R>.Ok(a / 2.0)
    } else {
        Result<R>.Err("{a} is below 0")
    }
}

fn twice(a: R) -> Result<R> {
    let f: File = File { name: "kept" }
    let h: R = half(a) {
        Ok(found: R) found
        Err(why: Text) {
            f.drop()
            return Result<R>.Err(why)
        }
    }
    f.drop()
    return Result<R>.Ok(h * 4.0)
}

fn label(a: Z) -> Text {
    let f: File = File { name: "notes {a}" }
    let value: Text = f.name.clone()
    f.drop()
    return value
}

fn main() -> Void {
    for i: Z = 1..=2 {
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
    let file = Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/sources/line_drops.math");
    let kept = tempdir().unwrap();
    let written = Command::new(env!("CARGO_BIN_EXE_math"))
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

/// The explicit code of each example that stands alone builds, and prints
/// what the example prints.
#[test]
fn every_example_runs_the_same_in_explicit_code() {
    let root = Path::new(env!("CARGO_MANIFEST_DIR")).join("examples");
    let kept = tempdir().unwrap();
    let math = |words: &[&str]| {
        Command::new(env!("CARGO_BIN_EXE_math"))
            .args(words)
            .current_dir(kept.path())
            .env("XDG_CACHE_HOME", kept.path())
            .output()
            .unwrap()
    };
    let mut found = Vec::new();
    programs(&root, &root, &mut found);
    found.sort();
    let mut wrong = Vec::new();
    for path in found.iter().filter(|path| !path.starts_with("libraries")) {
        let file = root.join(path);
        let file = file.to_str().unwrap();
        let implicit = math(&["run", file]);
        let written = math(&["explicit", file]);
        if !written.status.success() {
            wrong.push(format!(
                "{path}: {}",
                String::from_utf8_lossy(&written.stderr)
            ));
            continue;
        }
        let text = String::from_utf8(written.stdout).unwrap();
        let project = tempdir().unwrap();
        let folder = Path::new(file).parent().unwrap();
        let manifest = folder.join("math.toml");
        if manifest.is_file() {
            copy(manifest, project.path().join("math.toml")).unwrap();
            for entry in read_dir(folder).unwrap() {
                let source = entry.unwrap().path();
                if source.extension().is_some_and(|ext| ext == "math") && source != Path::new(file)
                {
                    let other = math(&["explicit", source.to_str().unwrap()]);
                    assert!(
                        other.status.success(),
                        "{}",
                        String::from_utf8_lossy(&other.stderr)
                    );
                    write(
                        project.path().join(source.file_name().unwrap()),
                        other.stdout,
                    )
                    .unwrap();
                }
            }
        }
        let main = project.path().join(Path::new(file).file_name().unwrap());
        write(&main, &text).unwrap();
        let explicit = math(&["run", main.to_str().unwrap()]);
        if explicit.stdout != implicit.stdout || !explicit.status.success() {
            wrong.push(format!(
                "{path}:\n{}\n{text}",
                String::from_utf8_lossy(&explicit.stderr)
            ));
        }
    }
    assert!(
        wrong.is_empty(),
        "{} of {}:\n{}",
        wrong.len(),
        found.len(),
        wrong.join("\n")
    );
}

/// A match is written like Rust: `match` in front of the value, each case
/// with its enum in front of it and `=>` behind it, and the value of each
/// arm in `{ }`. An arm on 1 line of the source stays on 1 line, so the 2
/// sides keep the same lines.
#[test]
fn a_match_is_written_like_rust() {
    let dir = folder(&[("main.math", MATCHES)]);
    let written = math(&dir, &["explicit", "main.math"]);
    assert!(
        written.status.success(),
        "{}",
        String::from_utf8_lossy(&written.stderr)
    );
    assert_eq!(String::from_utf8(written.stdout).unwrap(), MATCHES_EXPLICIT);
}

const MATCHES: &str = r#"Shape {
    Circle(R)
    Rect(R R)
}

File {
    name: Text
}

File {
    drop {
        print("close {name}")
    }
}

area Shape -> R = a {
    Circle(r) PI * r^2
    Rect(w h) { w * h }
}

half R -> Result<R> = if a >= 0 { Ok(a / 2) } else { Err("{a} is below 0") }

twice R -> Result<R> {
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
    Circle(R)
    Rect(R R)
}

struct File {
    name: Text
}

impl File {
    fn drop(self: File) -> Void {
        print("close {self.name}")
    }
}

fn area(a: Shape) -> R {
    return match a {
        Shape.Circle(r: R) => { PI * r^2.0 }
        Shape.Rect(w: R h: R) => { w * h }
    }
}

fn half(a: R) -> Result<R> {
    return if a >= 0.0 {
        Result<R>.Ok(a / 2.0)
    } else {
        Result<R>.Err("{a} is below 0")
    }
}

fn twice(a: R) -> Result<R> {
    let f: File = File { name: "kept" }
    let h: R = match half(a) {
        Result<R>.Ok(found: R) => { found }
        Result<R>.Err(why: Text) => {
            f.drop()
            return Result<R>.Err(why)
        }
    }
    f.drop()
    return Result<R>.Ok(h * 4.0)
}

fn main() -> Void {
    let shape: Shape = Shape.Rect(3.0 4.0)
    match shape {
        Shape.Circle(r: R) => { print(r) }
        Shape.Rect(_ h: R) => {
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
HALF: R = 0.5
// A quarter of a whole.
QUARTER = HALF / 2

double R = 2 * a
main {
    print(double(QUARTER))
}
";
    let dir = folder(&[("main.math", source)]);
    let written = math(&dir, &["explicit", "main.math"]);
    assert!(
        written.status.success(),
        "{}",
        String::from_utf8_lossy(&written.stderr)
    );
    assert_eq!(
        String::from_utf8(written.stdout).unwrap(),
        "const TAU = 2 * PI
const HALF: R = 0.5
// A quarter of a whole.
const QUARTER = HALF / 2

fn double(a: R) -> R {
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
    let dir = folder(&[("main.math", LISTS)]);
    let written = math(&dir, &["explicit", "main.math"]);
    assert!(
        written.status.success(),
        "{}",
        String::from_utf8_lossy(&written.stderr)
    );
    assert_eq!(String::from_utf8(written.stdout).unwrap(), LISTS_EXPLICIT);
}

const LISTS: &str = r#"main {
    primes = [2 3 5]
    empty: [Z] = []
    grid = [[1 0] [0 1]]
    ages = ["ann": 30 "john": 40]
    none: [Text: Z] = [:]
    print(primes)
    print(empty.count + none.count)
    print(grid[1])
    print(ages["ann"])
}
"#;

const LISTS_EXPLICIT: &str = r#"fn main() -> Void {
    let primes: Array<Z> = Array.new(2, 3, 5)
    let empty: Array<Z> = Array.empty()
    let grid: Array<Array<Z>> = Array.new(Array.new(1, 0), Array.new(0, 1))
    let ages: Dictionary<Text, Z> = Dictionary.new("ann": 30, "john": 40)
    let none: Dictionary<Text, Z> = Dictionary.empty()
    print(primes)
    print(empty.count() + none.count())
    print(grid[1])
    print(ages["ann"])
}
"#;

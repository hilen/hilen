//! Projects and libraries: a folder with a `math.toml`, every source file
//! of it as 1 program, and the libraries it names.

use std::fs::{remove_file, write};
#[cfg(unix)]
use std::{
    env::var,
    fs::{Permissions, set_permissions},
    os::unix::fs::PermissionsExt,
    process::Command,
};

use tempfile::TempDir;

use super::{error_in, folder, math, run_in};

const GEO: &str = "[package]\nname = \"geo\"\n";
const BY_PATH: &str = "[package]\nname = \"app\"\n\n[dependencies]\ngeo = { path = \"../geo\" }\n";
const BY_FILE: &str =
    "[package]\nname = \"app\"\n\n[dependencies]\ngeo = { lib = \"../geo/geo.mathlib\" }\n";

/// A value too big for a function that is taken into its callers: the sum
/// of 1 to 30 times `a`.
fn sum() -> String {
    let terms: Vec<String> = (1..=30).map(|at| format!("a * {at}")).collect();
    terms.join(" + ")
}

/// A function too big to be taken into its callers.
fn big(name: &str) -> String {
    format!("{name} R = {}\n", sum())
}

fn shapes() -> String {
    format!(
        "// A point of the plane.
Point {{
    x: R
    y: R
}}

Point {{
    // The distance from the origin.
    length = sqrt(x^2 + y^2)

    + Point = Point {{ x: x + a.x y: y + a.y }}

    // Moves the point a long way.
    far_away R {{
        x += {}
    }}
}}

// A full turn.
TAU = 2 * PI

area(width: R, height: R) -> R {{
    width * height
}}

square T = a * a

{}",
        sum(),
        big("big")
    )
}

const USES_GEO: &str = "main {
    p = Point { x: 3 y: 4 }
    print(p.length)
    print(area(2, 3))
    print(geo.area(2, 3))
    print(floor(TAU))
    print(square(3))
    print(p + p)
    print(big(1))
    q = geo.Point { x: 1 y: 2 }
    q.far_away(1)
    print(q)
    print(geo.TAU - TAU)
}
";

const USES_GEO_PRINTS: &str = "5\n6\n6\n6\n9\nPoint { x: 6 y: 8 }\n465\nPoint { x: 466 y: 2 }\n0\n";

#[test]
fn every_source_file_of_a_project_is_a_part_of_it() {
    let dir = folder(&[
        ("app/math.toml", "[package]\nname = \"app\"\n"),
        ("app/a.math", "HALF = 0.5\n\ndouble R = 2 * a\n"),
        ("app/b.math", "main {\n    print(double(HALF))\n}\n"),
        ("app/notes.txt", "no source"),
    ]);
    assert_eq!(run_in(&dir, "app"), "1\n");
    // A source file of the project names the project too.
    assert_eq!(run_in(&dir, "app/a.math"), "1\n");
    // A build with no `run` puts the program into the `target` folder of
    // the project, by its name.
    assert!(math(&dir, &["app"]).status.success());
    assert!(dir.path().join("app/target/app").is_file());
}

#[test]
fn a_mistake_in_a_project_names_its_file() {
    let dir = folder(&[
        ("app/math.toml", "[package]\nname = \"app\"\n"),
        ("app/a.math", "double R = 2 * a\n"),
        ("app/b.math", "main {\n    print(nope)\n}\n"),
    ]);
    assert_eq!(
        error_in(&dir, &["run", "app"]),
        "app/b.math:2:11: unknown name `nope`"
    );
    write(
        dir.path().join("app/b.math"),
        "double R = 3 * a\nmain { }\n",
    )
    .unwrap();
    assert_eq!(
        error_in(&dir, &["run", "app"]),
        "app/b.math:1:1: function `double` is defined twice"
    );
}

#[test]
fn a_constant_sees_the_constants_of_the_other_files() {
    let dir = folder(&[
        ("app/math.toml", "[package]\nname = \"app\"\n"),
        ("app/a.math", "A = B + 1\n"),
        ("app/b.math", "B = 2\nmain {\n    print(A)\n}\n"),
    ]);
    assert_eq!(run_in(&dir, "app"), "3\n");
    // In its own file a constant still sees only the ones above it.
    write(dir.path().join("app/a.math"), "A = LATER + B\nLATER = 1\n").unwrap();
    assert_eq!(
        error_in(&dir, &["run", "app"]),
        "app/a.math:1:5: unknown name `LATER`"
    );
    write(dir.path().join("app/a.math"), "A = B + 1\n").unwrap();
    write(
        dir.path().join("app/b.math"),
        "B = A + 1\nmain {\n    print(A)\n}\n",
    )
    .unwrap();
    assert_eq!(
        error_in(&dir, &["run", "app"]),
        "app/b.math:1:5: `A` needs `B` and `B` needs `A`, a constant cannot be defined through itself"
    );
}

#[test]
fn a_program_uses_a_library_by_the_folder_of_its_project() {
    let dir = folder(&[
        ("geo/math.toml", GEO),
        ("geo/shapes.math", &shapes()),
        ("app/math.toml", BY_PATH),
        ("app/main.math", USES_GEO),
    ]);
    assert_eq!(run_in(&dir, "app"), USES_GEO_PRINTS);
}

#[test]
fn the_header_of_a_library_is_what_it_gives_as_math_code() {
    let dir = folder(&[("geo/math.toml", GEO), ("geo/shapes.math", &shapes())]);
    let output = math(&dir, &["header", "geo"]);
    assert!(output.status.success());
    assert_eq!(
        String::from_utf8(output.stdout).unwrap(),
        "// The header of the library `geo`. The compiler writes it from the source.

// A point of the plane.
Point {
    x: R
    y: R
}

Point {
    // The distance from the origin.
    length -> R = sqrt(x^2 + y^2)

    + Point -> Point = Point { x: x + a.x y: y + a.y }

    // Moves the point a long way.
    far_away R { self = .. }
}

// A full turn.
TAU = 2 * PI

area(width: R, height: R) -> R {
    width * height
}

square T = a * a

big R -> R { .. }
"
    );
}

#[test]
fn a_library_file_needs_no_source_of_the_library() {
    let dir = folder(&[
        ("geo/math.toml", GEO),
        ("geo/shapes.math", &shapes()),
        ("app/math.toml", BY_FILE),
        ("app/main.math", USES_GEO),
    ]);
    // A build of a library project makes its library file.
    assert!(math(&dir, &["geo"]).status.success());
    remove_file(dir.path().join("geo/shapes.math")).unwrap();
    remove_file(dir.path().join("geo/math.toml")).unwrap();
    assert_eq!(run_in(&dir, "app"), USES_GEO_PRINTS);
    // The header of a library file is in the file.
    let output = math(&dir, &["header", "geo/geo.mathlib"]);
    let header = String::from_utf8(output.stdout).unwrap();
    assert!(header.contains("\nbig R -> R { .. }\n"), "{header}");
}

#[test]
fn a_changed_library_is_built_again() {
    let dir = folder(&[
        ("geo/math.toml", GEO),
        ("geo/shapes.math", &big("scale")),
        ("app/math.toml", BY_PATH),
        ("app/main.math", "main {\n    print(scale(1))\n}\n"),
    ]);
    assert_eq!(run_in(&dir, "app"), "465\n");
    assert_eq!(run_in(&dir, "app"), "465\n");
    write(dir.path().join("geo/shapes.math"), "scale R = 2 * a\n").unwrap();
    assert_eq!(run_in(&dir, "app"), "2\n");
}

#[test]
fn the_same_name_in_2_libraries_needs_the_library_in_front() {
    let libraries = "[package]\nname = \"app\"\n\n[dependencies]\ngeo = { path = \"../geo\" }\nshapes = { path = \"../shapes\" }\n";
    let dir = folder(&[
        ("geo/math.toml", GEO),
        (
            "geo/a.math",
            "Point { x: R y: R }\narea(w: R, h: R) -> R = w * h\nonly_geo R = a\n",
        ),
        ("shapes/math.toml", "[package]\nname = \"shapes\"\n"),
        (
            "shapes/a.math",
            "Point { x: R }\narea(w: R, h: R) -> R = w * h / 2\n",
        ),
        ("app/math.toml", libraries),
        ("app/main.math", "main {\n    print(area(2, 3))\n}\n"),
    ]);
    assert_eq!(
        error_in(&dir, &["run", "app"]),
        "app/main.math:2:11: `area` is in the libraries `geo` and `shapes`, write `geo.area` or `shapes.area`"
    );
    let long = "main {
    print(geo.area(2, 3))
    print(shapes.area(2, 3))
    print(only_geo(7))
    p: geo.Point = geo.Point { x: 1 y: 2 }
    print(p)
    print(shapes.Point { x: 5 })
}
";
    write(dir.path().join("app/main.math"), long).unwrap();
    assert_eq!(
        run_in(&dir, "app"),
        "6\n3\n7\nPoint { x: 1 y: 2 }\nPoint { x: 5 }\n"
    );
    write(
        dir.path().join("app/main.math"),
        "main {\n    print(Point { x: 5 })\n}\n",
    )
    .unwrap();
    assert_eq!(
        error_in(&dir, &["run", "app"]),
        "app/main.math:2:11: `Point` is in the libraries `geo` and `shapes`, write `geo.Point` or `shapes.Point`"
    );
    // A local name comes before a library of the same name.
    let local = "Box { area: R }\nmain {\n    geo = Box { area: 9 }\n    print(geo.area)\n}\n";
    write(dir.path().join("app/main.math"), local).unwrap();
    assert_eq!(run_in(&dir, "app"), "9\n");
    write(
        dir.path().join("app/main.math"),
        "main {\n    print(geo.nope(1))\n    print(far.area(1, 2))\n}\n",
    )
    .unwrap();
    assert_eq!(
        error_in(&dir, &["run", "app"]),
        "app/main.math:2:15: the library `geo` has no function `nope`"
    );
}

#[test]
fn a_program_cannot_define_a_name_of_a_library_it_uses() {
    let dir = folder(&[
        ("geo/math.toml", GEO),
        (
            "geo/a.math",
            "Point { x: R y: R }\nLIMIT = 3\narea(w: R, h: R) -> R = w * h\n",
        ),
        ("app/math.toml", BY_PATH),
        ("app/main.math", "area R = a\nmain { }\n"),
    ]);
    let taken = "belongs to the library `geo`, a program cannot define it";
    assert_eq!(
        error_in(&dir, &["run", "app"]),
        format!("app/main.math:1:1: `area` {taken}")
    );
    write(
        dir.path().join("app/main.math"),
        "Point { z: R }\nmain { }\n",
    )
    .unwrap();
    assert_eq!(
        error_in(&dir, &["run", "app"]),
        format!("app/main.math:1:1: `Point` {taken}")
    );
    write(dir.path().join("app/main.math"), "LIMIT = 4\nmain { }\n").unwrap();
    assert_eq!(
        error_in(&dir, &["run", "app"]),
        format!("app/main.math:1:1: `LIMIT` {taken}")
    );
    // A method for the struct of a library is fine, a second one of the
    // same name is not.
    let method = "Point {\n    sum = x + y\n}\nmain {\n    print(Point { x: 1 y: 2 }.sum)\n}\n";
    write(dir.path().join("app/main.math"), method).unwrap();
    assert_eq!(run_in(&dir, "app"), "3\n");
}

#[test]
fn a_library_has_no_main_and_only_a_header_hides_a_body() {
    let dir = folder(&[
        ("geo/math.toml", GEO),
        ("geo/a.math", "area(w: R, h: R) -> R = w * h\nmain { }\n"),
        ("app/math.toml", BY_PATH),
        ("app/main.math", "main {\n    print(area(1, 2))\n}\n"),
    ]);
    assert_eq!(
        error_in(&dir, &["run", "app"]),
        "app: app/../geo: `geo` has a `main`, so it is a program and no library"
    );
    write(
        dir.path().join("geo/a.math"),
        "area(w: R, h: R) -> R = w * h\n",
    )
    .unwrap();
    assert_eq!(
        error_in(&dir, &["run", "geo"]),
        "geo: this project has no `main`, so it is a library and cannot run"
    );
    write(
        dir.path().join("app/main.math"),
        "hidden R -> R { .. }\nmain { }\n",
    )
    .unwrap();
    assert_eq!(
        error_in(&dir, &["run", "app"]),
        "app/main.math:1:1: a body of `..` stands only in the header of a library"
    );
    // The name in the project file is the name of the library.
    let other = "[package]\nname = \"app\"\n\n[dependencies]\nshapes = { path = \"../geo\" }\n";
    write(dir.path().join("app/math.toml"), other).unwrap();
    assert_eq!(
        error_in(&dir, &["run", "app"]),
        "app: app/../geo: this is the project `geo`, the project file calls it `shapes`"
    );
}

#[test]
fn a_library_can_use_a_library() {
    let geo = "[package]\nname = \"geo\"\n\n[dependencies]\nbase = { path = \"../base\" }\n";
    let dir = folder(&[
        ("base/math.toml", "[package]\nname = \"base\"\n"),
        (
            "base/v.math",
            "V { x: R y: R }\nV {\n    + V = V { x: x + a.x y: y + a.y }\n}\n",
        ),
        ("geo/math.toml", geo),
        (
            "geo/a.math",
            &format!(
                "start = V {{ x: 1 y: 2 }}\nshift(v: V, by: R) = v + V {{ x: by y: by }}\n{}",
                big("big")
            ),
        ),
        ("app/math.toml", BY_PATH),
        (
            "app/main.math",
            "main {\n    print(shift(start, 1))\n    print(big(1))\n}\n",
        ),
    ]);
    // The program names only `geo`, and `geo` brings `base` with it.
    assert_eq!(run_in(&dir, "app"), "V { x: 2 y: 3 }\n465\n");
    let output = math(&dir, &["header", "geo"]);
    let header = String::from_utf8(output.stdout).unwrap();
    // What a function gives is written with the library of its struct.
    assert!(
        header.contains("\nstart -> base.V = V { x: 1 y: 2 }\n"),
        "{header}"
    );
    assert!(
        header.contains("\nshift(v: V, by: R) -> base.V = "),
        "{header}"
    );
    // The program does not use `base`, so it cannot name its struct.
    write(
        dir.path().join("app/main.math"),
        "main {\n    print(V { x: 1 y: 2 })\n}\n",
    )
    .unwrap();
    assert_eq!(
        error_in(&dir, &["run", "app"]),
        "app/main.math:2:11: unknown struct `V`"
    );
}

#[test]
fn a_second_build_takes_the_kept_code_and_makes_the_same_program() {
    let dir = folder(&[
        ("geo/math.toml", GEO),
        ("geo/shapes.math", &shapes()),
        ("app/math.toml", BY_PATH),
        ("app/main.math", USES_GEO),
    ]);
    assert_eq!(run_in(&dir, "app"), USES_GEO_PRINTS);
    let kept = dir.path().join(".cache/math/functions");
    let entries = || kept.read_dir().unwrap().count();
    let first = entries();
    assert!(first > 0);
    // The second build compiles no function and keeps no new code.
    assert_eq!(run_in(&dir, "app"), USES_GEO_PRINTS);
    assert_eq!(entries(), first);
}

/// The first build of a folder asks `cc` how this system links. The next
/// one starts the linker itself, and the runtime is kept, so it needs no
/// `cc` at all.
#[cfg(unix)]
#[test]
fn a_second_build_links_with_no_cc() {
    let dir = folder(&[
        ("one.math", "main {\n    print(2 ^ 3)\n}\n"),
        ("bin/cc", "#!/bin/sh\nexit 1\n"),
    ]);
    assert_eq!(run_in(&dir, "one.math"), "8\n");
    // A `cc` that always fails now stands first on the path.
    let bin = dir.path().join("bin");
    set_permissions(bin.join("cc"), Permissions::from_mode(0o755)).unwrap();
    let path = format!("{}:{}", bin.display(), var("PATH").unwrap());
    let output = Command::new(env!("CARGO_BIN_EXE_math"))
        .args(["run", "one.math"])
        .current_dir(dir.path())
        .env("XDG_CACHE_HOME", dir.path().join(".cache"))
        .env("PATH", path)
        .output()
        .unwrap();
    let said = String::from_utf8_lossy(&output.stderr);
    assert!(output.status.success(), "{said}");
    assert_eq!(String::from_utf8_lossy(&output.stdout), "8\n");
    // Another program in the same folder links the same way.
    write(
        dir.path().join("one.math"),
        "main {\n    print(sqrt(16))\n}\n",
    )
    .unwrap();
    let output = Command::new(env!("CARGO_BIN_EXE_math"))
        .args(["run", "one.math"])
        .current_dir(dir.path())
        .env("XDG_CACHE_HOME", dir.path().join(".cache"))
        .env(
            "PATH",
            format!("{}:{}", bin.display(), var("PATH").unwrap()),
        )
        .output()
        .unwrap();
    let said = String::from_utf8_lossy(&output.stderr);
    assert!(output.status.success(), "{said}");
    assert_eq!(String::from_utf8_lossy(&output.stdout), "4\n");
}

/// `math run` with a function behind the path starts the program in that
/// function. It takes no value, and what it gives is printed. A project
/// with no `main` runs a function that way too.
#[test]
fn run_starts_the_function_it_names() {
    let dir = folder(&[
        (
            "one.math",
            "main {\n    print(1)\n}\n\nhello {\n    print(\"hello\")\n}\n\nanswer = 6 * 7\n\nsquare R = a * a\n",
        ),
        ("geo/math.toml", GEO),
        ("geo/shapes.math", "area = 3 * 4\n"),
    ]);
    assert_eq!(run_in(&dir, "one.math"), "1\n");
    let started = |words: &[&str]| {
        let output = math(&dir, words);
        assert!(
            output.status.success(),
            "{}",
            String::from_utf8_lossy(&output.stderr)
        );
        String::from_utf8(output.stdout).unwrap()
    };
    assert_eq!(started(&["run", "one.math", "hello"]), "hello\n");
    assert_eq!(started(&["run", "one.math", "answer"]), "42\n");
    assert_eq!(started(&["run", "geo", "area"]), "12\n");
    assert_eq!(
        error_in(&dir, &["run", "one.math", "square"]),
        "one.math:11:1: `square` takes values, only a function that takes none can run"
    );
    assert_eq!(
        error_in(&dir, &["run", "one.math", "nope"]),
        "one.math: no function `nope` to run, the program has none of that name"
    );
}

/// What `math run` says on stderr after the program ended.
fn told_after_run(dir: &TempDir, words: &[&str]) -> String {
    let output = math(dir, words);
    assert!(
        output.status.success(),
        "{}",
        String::from_utf8_lossy(&output.stderr)
    );
    String::from_utf8(output.stderr).unwrap()
}

/// A program stays in the `target` folder of its project. A run whose
/// sources, libraries and start did not change starts it and builds
/// nothing. A change of any of them builds it again, written over the same
/// file.
#[test]
fn a_run_with_no_change_starts_the_kept_program() {
    let dir = folder(&[
        ("geo/math.toml", GEO),
        ("geo/shapes.math", &shapes()),
        ("app/math.toml", BY_PATH),
        (
            "app/main.math",
            "main {\n    print(big(1))\n}\n\nhello {\n    print(2)\n}\n",
        ),
    ]);
    let built = |told: &str| told.starts_with("built in ");
    let kept = |told: &str| told.starts_with("no change since the last build, ran in ");
    assert!(built(&told_after_run(&dir, &["run", "app"])));
    assert!(kept(&told_after_run(&dir, &["run", "app"])));
    // Another start function is another program, kept beside the first.
    assert!(built(&told_after_run(&dir, &["run", "app", "hello"])));
    assert!(kept(&told_after_run(&dir, &["run", "app", "hello"])));
    assert!(kept(&told_after_run(&dir, &["run", "app"])));
    let program = dir.path().join("app/target/app");
    assert!(program.is_file());
    assert!(dir.path().join("app/target/app-hello").is_file());
    // The machine code of each function is kept in the `target` too.
    assert!(dir.path().join("app/target/.functions").is_dir());
    #[cfg(unix)]
    let file = {
        use std::os::unix::fs::MetadataExt;
        program.metadata().unwrap().ino()
    };
    // A change behind the header of the library changes the program.
    write(
        dir.path().join("geo/shapes.math"),
        shapes().replace("a * 30", "a * 31"),
    )
    .unwrap();
    assert!(built(&told_after_run(&dir, &["run", "app"])));
    assert_eq!(run_in(&dir, "app"), "466\n");
    #[cfg(unix)]
    {
        use std::os::unix::fs::MetadataExt;
        assert_eq!(program.metadata().unwrap().ino(), file);
    }
    // So does a change of the program itself.
    write(
        dir.path().join("app/main.math"),
        "main {\n    print(3)\n}\n",
    )
    .unwrap();
    assert!(built(&told_after_run(&dir, &["run", "app"])));
    assert!(kept(&told_after_run(&dir, &["run", "app"])));
}

#[test]
fn a_library_gives_heaps_and_takes_them() {
    let tree = "[package]\nname = \"tree\"\n";
    let app =
        "[package]\nname = \"app\"\n\n[dependencies]\ntree = { lib = \"../tree/tree.mathlib\" }\n";
    let nodes = "Node {
    value: Z
    parent: Weak<Node>
    kids: [Heap<Node>]
}

Node {
    adopt Heap<Node> {
        kids.append(a)
    }

    static leaf Z -> Node = Node { value: a parent: Weak.empty kids: [] }

    static zero -> Node = Node { value: 0 parent: Weak.empty kids: [] }
}

total Weak<Node> -> Z {
    sum = a.value
    for kid in a.kids {
        sum += total(kid)
    }
    sum
}
";
    let main = "main {
    root = Heap.new(tree.Node { value: 1 parent: Weak.empty kids: [] })
    root.adopt(Heap.new(tree.Node { value: 2 parent: root kids: [] }))
    print(tree.total(root))
    print(tree.Node.leaf(5).value)
    print(tree.Node.zero.value)
}
";
    let dir = folder(&[
        ("tree/math.toml", tree),
        ("tree/nodes.math", nodes),
        ("app/math.toml", app),
        ("app/main.math", main),
    ]);
    assert!(math(&dir, &["tree"]).status.success());
    remove_file(dir.path().join("tree/nodes.math")).unwrap();
    remove_file(dir.path().join("tree/math.toml")).unwrap();
    let output = math(&dir, &["header", "tree/tree.mathlib"]);
    let header = String::from_utf8(output.stdout).unwrap();
    assert!(
        header.contains("    parent: Weak<Node>\n    kids: [Heap<Node>]\n"),
        "{header}"
    );
    assert!(
        header.contains("    adopt Heap<Node> {\n        kids.append(a)\n    }\n"),
        "{header}"
    );
    assert!(
        header.contains("\ntotal Weak<Node> -> Z { .. }\n"),
        "{header}"
    );
    assert!(header.contains("\n    static leaf Z -> Node"), "{header}");
    assert_eq!(run_in(&dir, "app"), "3\n5\n0\n");
}

#[test]
fn behind_a_type_of_a_library_stands_a_static_function() {
    let dir = folder(&[
        ("geo/math.toml", GEO),
        ("geo/shapes.math", &shapes()),
        ("app/math.toml", BY_PATH),
        ("app/main.math", "main {\n    print(geo.Point.type)\n}\n"),
    ]);
    assert_eq!(run_in(&dir, "app"), "Point\n");
    write(
        dir.path().join("app/main.math"),
        "main {\n    print(geo.Point.nope)\n}\n",
    )
    .unwrap();
    assert_eq!(
        error_in(&dir, &["run", "app"]),
        "app/main.math:2:21: `geo.Point` has no `static` function `nope`"
    );
}

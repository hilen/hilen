//! Projects and libraries: a folder with a `hilen.toml`, every source file
//! of it as 1 program, and the libraries it names.

use std::fs::{read_to_string, remove_file, write};
#[cfg(unix)]
use std::{
    env::var,
    fs::{Permissions, set_permissions},
    os::unix::fs::PermissionsExt,
    process::Command,
};

use tempfile::TempDir;

use super::{error_in, folder, hilen, run_in};

const GEO: &str = "[package]\nname = \"geo\"\n";
const BY_PATH: &str = "[package]\nname = \"app\"\n\n[dependencies]\ngeo = { path = \"../geo\" }\n";
const BY_FILE: &str =
    "[package]\nname = \"app\"\n\n[dependencies]\ngeo = { lib = \"../geo/geo.hllib\" }\n";

/// A value too big for a function that is taken into its callers: the sum
/// of 1 to 30 times `a`.
fn sum() -> String {
    let terms: Vec<String> = (1..=30).map(|at| format!("a * {at}")).collect();
    terms.join(" + ")
}

/// A function too big to be taken into its callers.
fn big(name: &str) -> String {
    format!("{name} F64 = {}\n", sum())
}

fn shapes() -> String {
    format!(
        "// A point of the plane.
Point {{
    x: F64
    y: F64
}}

Point {{
    // The distance from the origin.
    length = sqrt(x^2 + y^2)

    + Point = Point {{ x: x + a.x y: y + a.y }}

    // Moves the point a long way.
    far_away F64 {{
        x += {}
    }}
}}

// A full turn.
TAU = 2 * PI

area(width: F64, height: F64) -> F64 {{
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

/// What `geo` of `shapes()` gives.
const SHAPES_EXPORT: &str = "Point\nTAU\narea\nsquare\nbig\n";

#[test]
fn every_source_file_of_a_project_is_a_part_of_it() {
    let dir = folder(&[
        ("app/hilen.toml", "[package]\nname = \"app\"\n"),
        ("app/a.hl", "HALF = 0.5\n\ndouble F64 = 2 * a\n"),
        ("app/b.hl", "main {\n    print(double(HALF))\n}\n"),
        ("app/notes.txt", "no source"),
    ]);
    assert_eq!(run_in(&dir, "app"), "1\n");
    // A source file of the project names the project too.
    assert_eq!(run_in(&dir, "app/a.hl"), "1\n");
    // A build with no `run` puts the program into the `target` folder of
    // the project, by its name.
    assert!(hilen(&dir, &["app"]).status.success());
    assert!(dir.path().join("app/target/app").is_file());
}

#[test]
fn a_mistake_in_a_project_names_its_file() {
    let dir = folder(&[
        ("app/hilen.toml", "[package]\nname = \"app\"\n"),
        ("app/a.hl", "double F64 = 2 * a\n"),
        ("app/b.hl", "main {\n    print(nope)\n}\n"),
    ]);
    assert_eq!(
        error_in(&dir, &["run", "app"]),
        "app/b.hl:2:11: unknown name `nope`"
    );
    write(
        dir.path().join("app/b.hl"),
        "double F64 = 3 * a\nmain { }\n",
    )
    .unwrap();
    assert_eq!(
        error_in(&dir, &["run", "app"]),
        "app/b.hl:1:1: function `double` is defined twice"
    );
}

#[test]
fn a_constant_sees_the_constants_of_the_other_files() {
    let dir = folder(&[
        ("app/hilen.toml", "[package]\nname = \"app\"\n"),
        ("app/a.hl", "A = B + 1\n"),
        ("app/b.hl", "B = 2\nmain {\n    print(A)\n}\n"),
    ]);
    assert_eq!(run_in(&dir, "app"), "3\n");
    // In its own file a constant still sees only the ones above it.
    write(dir.path().join("app/a.hl"), "A = LATER + B\nLATER = 1\n").unwrap();
    assert_eq!(
        error_in(&dir, &["run", "app"]),
        "app/a.hl:1:5: unknown name `LATER`"
    );
    write(dir.path().join("app/a.hl"), "A = B + 1\n").unwrap();
    write(
        dir.path().join("app/b.hl"),
        "B = A + 1\nmain {\n    print(A)\n}\n",
    )
    .unwrap();
    assert_eq!(
        error_in(&dir, &["run", "app"]),
        "app/b.hl:1:5: `A` needs `B` and `B` needs `A`, a constant cannot be defined through itself"
    );
}

#[test]
fn a_program_uses_a_library_by_the_folder_of_its_project() {
    let dir = folder(&[
        ("geo/hilen.toml", GEO),
        ("geo/shapes.hl", &shapes()),
        ("geo/export.hl", SHAPES_EXPORT),
        ("app/hilen.toml", BY_PATH),
        ("app/main.hl", USES_GEO),
    ]);
    assert_eq!(run_in(&dir, "app"), USES_GEO_PRINTS);
}

#[test]
fn the_export_of_a_library_is_what_it_gives_as_hilen_code() {
    let dir = folder(&[
        ("geo/hilen.toml", GEO),
        ("geo/shapes.hl", &shapes()),
        ("geo/export.hl", SHAPES_EXPORT),
    ]);
    let output = hilen(&dir, &["export", "geo"]);
    assert!(output.status.success());
    assert_eq!(
        String::from_utf8(output.stdout).unwrap(),
        "// A point of the plane.
Point {
    x: F64
    y: F64
}

Point {
    // The distance from the origin.
    length -> F64 = sqrt(x^2 + y^2)

    + Point -> Point = Point { x: x + a.x y: y + a.y }

    // Moves the point a long way.
    far_away F64 { self = .. }
}

// A full turn.
TAU = 2 * PI

area(width: F64, height: F64) -> F64 {
    width * height
}

square T = a * a

big F64 -> F64 { .. }
"
    );
}

#[test]
fn a_library_file_needs_no_source_of_the_library() {
    let dir = folder(&[
        ("geo/hilen.toml", GEO),
        ("geo/shapes.hl", &shapes()),
        ("geo/export.hl", SHAPES_EXPORT),
        ("app/hilen.toml", BY_FILE),
        ("app/main.hl", USES_GEO),
    ]);
    // A build of a library project makes its library file.
    assert!(hilen(&dir, &["geo"]).status.success());
    remove_file(dir.path().join("geo/shapes.hl")).unwrap();
    remove_file(dir.path().join("geo/hilen.toml")).unwrap();
    assert_eq!(run_in(&dir, "app"), USES_GEO_PRINTS);
    // The export of a library file is in the file.
    let output = hilen(&dir, &["export", "geo/geo.hllib"]);
    let export = String::from_utf8(output.stdout).unwrap();
    assert!(export.contains("\nbig F64 -> F64 { .. }\n"), "{export}");
}

#[test]
fn a_changed_library_is_built_again() {
    let dir = folder(&[
        ("geo/hilen.toml", GEO),
        ("geo/shapes.hl", &big("scale")),
        ("geo/export.hl", "scale\n"),
        ("app/hilen.toml", BY_PATH),
        ("app/main.hl", "main {\n    print(scale(1))\n}\n"),
    ]);
    assert_eq!(run_in(&dir, "app"), "465\n");
    assert_eq!(run_in(&dir, "app"), "465\n");
    write(dir.path().join("geo/shapes.hl"), "scale F64 = 2 * a\n").unwrap();
    assert_eq!(run_in(&dir, "app"), "2\n");
}

#[test]
fn the_same_name_in_2_libraries_needs_the_library_in_front() {
    let libraries = "[package]\nname = \"app\"\n\n[dependencies]\ngeo = { path = \"../geo\" }\nshapes = { path = \"../shapes\" }\n";
    let dir = folder(&[
        ("geo/hilen.toml", GEO),
        (
            "geo/a.hl",
            "Point { x: F64 y: F64 }\narea(w: F64, h: F64) -> F64 = w * h\nonly_geo F64 = a\n",
        ),
        ("geo/export.hl", "Point\narea\nonly_geo\n"),
        ("shapes/hilen.toml", "[package]\nname = \"shapes\"\n"),
        (
            "shapes/a.hl",
            "Point { x: F64 }\narea(w: F64, h: F64) -> F64 = w * h / 2\n",
        ),
        ("shapes/export.hl", "Point\narea\n"),
        ("app/hilen.toml", libraries),
        ("app/main.hl", "main {\n    print(area(2, 3))\n}\n"),
    ]);
    assert_eq!(
        error_in(&dir, &["run", "app"]),
        "app/main.hl:2:11: `area` is in the libraries `geo` and `shapes`, write `geo.area` or `shapes.area`"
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
    write(dir.path().join("app/main.hl"), long).unwrap();
    assert_eq!(
        run_in(&dir, "app"),
        "6\n3\n7\nPoint { x: 1 y: 2 }\nPoint { x: 5 }\n"
    );
    write(
        dir.path().join("app/main.hl"),
        "main {\n    print(Point { x: 5 })\n}\n",
    )
    .unwrap();
    assert_eq!(
        error_in(&dir, &["run", "app"]),
        "app/main.hl:2:11: `Point` is in the libraries `geo` and `shapes`, write `geo.Point` or `shapes.Point`"
    );
    // A local name comes before a library of the same name.
    let local = "Box { area: F64 }\nmain {\n    geo = Box { area: 9 }\n    print(geo.area)\n}\n";
    write(dir.path().join("app/main.hl"), local).unwrap();
    assert_eq!(run_in(&dir, "app"), "9\n");
    write(
        dir.path().join("app/main.hl"),
        "main {\n    print(geo.nope(1))\n    print(far.area(1, 2))\n}\n",
    )
    .unwrap();
    assert_eq!(
        error_in(&dir, &["run", "app"]),
        "app/main.hl:2:15: the library `geo` has no function `nope`"
    );
}

#[test]
fn a_program_cannot_define_a_name_of_a_library_it_uses() {
    let dir = folder(&[
        ("geo/hilen.toml", GEO),
        (
            "geo/a.hl",
            "Point { x: F64 y: F64 }\nLIMIT = 3\narea(w: F64, h: F64) -> F64 = w * h\n",
        ),
        ("geo/export.hl", "Point\nLIMIT\narea\n"),
        ("app/hilen.toml", BY_PATH),
        ("app/main.hl", "area F64 = a\nmain { }\n"),
    ]);
    let taken = "belongs to the library `geo`, a program cannot define it";
    assert_eq!(
        error_in(&dir, &["run", "app"]),
        format!("app/main.hl:1:1: `area` {taken}")
    );
    write(
        dir.path().join("app/main.hl"),
        "Point { z: F64 }\nmain { }\n",
    )
    .unwrap();
    assert_eq!(
        error_in(&dir, &["run", "app"]),
        format!("app/main.hl:1:1: `Point` {taken}")
    );
    write(dir.path().join("app/main.hl"), "LIMIT = 4\nmain { }\n").unwrap();
    assert_eq!(
        error_in(&dir, &["run", "app"]),
        format!("app/main.hl:1:1: `LIMIT` {taken}")
    );
    // A method for the struct of a library is fine, a second one of the
    // same name is not.
    let method = "Point {\n    sum = x + y\n}\nmain {\n    print(Point { x: 1 y: 2 }.sum)\n}\n";
    write(dir.path().join("app/main.hl"), method).unwrap();
    assert_eq!(run_in(&dir, "app"), "3\n");
}

#[test]
fn a_library_has_no_main_and_only_an_export_hides_a_body() {
    let dir = folder(&[
        ("geo/hilen.toml", GEO),
        (
            "geo/a.hl",
            "area(w: F64, h: F64) -> F64 = w * h\nmain { }\n",
        ),
        ("geo/export.hl", "area\n"),
        ("app/hilen.toml", BY_PATH),
        ("app/main.hl", "main {\n    print(area(1, 2))\n}\n"),
    ]);
    assert_eq!(
        error_in(&dir, &["run", "app"]),
        "app: app/../geo/export.hl: `geo` has a `main`, so it is a program, which exports nothing"
    );
    remove_file(dir.path().join("geo/export.hl")).unwrap();
    assert_eq!(
        error_in(&dir, &["run", "app"]),
        "app: app/../geo: `geo` has a `main`, so it is a program and no library"
    );
    write(dir.path().join("geo/export.hl"), "area\n").unwrap();
    write(
        dir.path().join("geo/a.hl"),
        "area(w: F64, h: F64) -> F64 = w * h\n",
    )
    .unwrap();
    assert_eq!(
        error_in(&dir, &["run", "geo"]),
        "geo: this project has no `main`, so it is a library and cannot run"
    );
    write(
        dir.path().join("app/main.hl"),
        "hidden F64 -> F64 { .. }\nmain { }\n",
    )
    .unwrap();
    assert_eq!(
        error_in(&dir, &["run", "app"]),
        "app/main.hl:1:1: a body of `..` stands only in the export of a library"
    );
    // The name in the project file is the name of the library.
    let other = "[package]\nname = \"app\"\n\n[dependencies]\nshapes = { path = \"../geo\" }\n";
    write(dir.path().join("app/hilen.toml"), other).unwrap();
    assert_eq!(
        error_in(&dir, &["run", "app"]),
        "app: app/../geo: this is the project `geo`, the project file calls it `shapes`"
    );
}

#[test]
fn a_library_can_use_a_library() {
    let geo = "[package]\nname = \"geo\"\n\n[dependencies]\nbase = { path = \"../base\" }\n";
    let dir = folder(&[
        ("base/hilen.toml", "[package]\nname = \"base\"\n"),
        (
            "base/v.hl",
            "V { x: F64 y: F64 }\nV {\n    + V = V { x: x + a.x y: y + a.y }\n}\n",
        ),
        ("base/export.hl", "V\n"),
        ("geo/hilen.toml", geo),
        (
            "geo/a.hl",
            &format!(
                "start = V {{ x: 1 y: 2 }}\nshift(v: V, by: F64) = v + V {{ x: by y: by }}\n{}",
                big("big")
            ),
        ),
        ("geo/export.hl", "start\nshift\nbig\n"),
        ("app/hilen.toml", BY_PATH),
        (
            "app/main.hl",
            "main {\n    print(shift(start, 1))\n    print(big(1))\n}\n",
        ),
    ]);
    // The program names only `geo`, and `geo` brings `base` with it.
    assert_eq!(run_in(&dir, "app"), "V { x: 2 y: 3 }\n465\n");
    let output = hilen(&dir, &["export", "geo"]);
    let export = String::from_utf8(output.stdout).unwrap();
    // What a function gives is written with the library of its struct.
    assert!(
        export.starts_with("start -> base.V = V { x: 1 y: 2 }\n"),
        "{export}"
    );
    assert!(
        export.contains("\nshift(v: V, by: F64) -> base.V = "),
        "{export}"
    );
    // The program does not use `base`, so it cannot name its struct.
    write(
        dir.path().join("app/main.hl"),
        "main {\n    print(V { x: 1 y: 2 })\n}\n",
    )
    .unwrap();
    assert_eq!(
        error_in(&dir, &["run", "app"]),
        "app/main.hl:2:11: unknown struct `V`"
    );
}

#[test]
fn a_second_build_takes_the_kept_code_and_makes_the_same_program() {
    let dir = folder(&[
        ("geo/hilen.toml", GEO),
        ("geo/shapes.hl", &shapes()),
        ("geo/export.hl", SHAPES_EXPORT),
        ("app/hilen.toml", BY_PATH),
        ("app/main.hl", USES_GEO),
    ]);
    assert_eq!(run_in(&dir, "app"), USES_GEO_PRINTS);
    let kept = dir.path().join("app/target/.c/app");
    let entries = || kept.read_dir().unwrap().count();
    let first = entries();
    assert!(first > 0);
    // The second build compiles no C file and keeps no new object.
    assert_eq!(run_in(&dir, "app"), USES_GEO_PRINTS);
    assert_eq!(entries(), first);
}

/// The first build of a folder asks `cc` how this system links. The next ones
/// start the linker itself, and the objects of the standard library and of each
/// C file are kept, so a build of code whose objects are kept needs no `cc` at
/// all.
#[cfg(unix)]
#[test]
fn a_build_of_kept_objects_links_with_no_cc() {
    let first = "main {\n    print(2 ^ 3)\n}\n";
    let dir = folder(&[("one.hl", first), ("bin/cc", "#!/bin/sh\nexit 1\n")]);
    assert_eq!(run_in(&dir, "one.hl"), "8\n");
    write(
        dir.path().join("one.hl"),
        "main {\n    print(sqrt(16))\n}\n",
    )
    .unwrap();
    assert_eq!(run_in(&dir, "one.hl"), "4\n");
    // The first program is built again from its kept object, while a `cc`
    // that always fails stands first on the path.
    write(dir.path().join("one.hl"), first).unwrap();
    let bin = dir.path().join("bin");
    set_permissions(bin.join("cc"), Permissions::from_mode(0o755)).unwrap();
    let output = Command::new(env!("CARGO_BIN_EXE_hl"))
        .args(["run", "one.hl"])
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
    assert!(said.starts_with("built in "), "{said}");
    assert_eq!(String::from_utf8_lossy(&output.stdout), "8\n");
}

/// `hl run` with a function behind the path starts the program in that
/// function. It takes no value, and what it gives is printed. A project
/// with no `main` runs a function that way too.
#[test]
fn run_starts_the_function_it_names() {
    let dir = folder(&[
        (
            "one.hl",
            "main {\n    print(1)\n}\n\nhello {\n    print(\"hello\")\n}\n\nanswer = 6 * 7\n\nsquare F64 = a * a\n",
        ),
        ("geo/hilen.toml", GEO),
        ("geo/shapes.hl", "area = 3 * 4\n"),
    ]);
    assert_eq!(run_in(&dir, "one.hl"), "1\n");
    let started = |words: &[&str]| {
        let output = hilen(&dir, words);
        assert!(
            output.status.success(),
            "{}",
            String::from_utf8_lossy(&output.stderr)
        );
        String::from_utf8(output.stdout).unwrap()
    };
    assert_eq!(started(&["run", "one.hl", "hello"]), "hello\n");
    assert_eq!(started(&["run", "one.hl", "answer"]), "42\n");
    assert_eq!(started(&["run", "geo", "area"]), "12\n");
    assert_eq!(
        error_in(&dir, &["run", "one.hl", "square"]),
        "one.hl:11:1: `square` takes values, only a function that takes none can run"
    );
    assert_eq!(
        error_in(&dir, &["run", "one.hl", "nope"]),
        "one.hl: no function `nope` to run, the program has none of that name"
    );
}

/// What `hl run` says on stderr after the program ended.
fn told_after_run(dir: &TempDir, words: &[&str]) -> String {
    let output = hilen(dir, words);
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
        ("geo/hilen.toml", GEO),
        ("geo/shapes.hl", &shapes()),
        ("geo/export.hl", SHAPES_EXPORT),
        ("app/hilen.toml", BY_PATH),
        (
            "app/main.hl",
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
    // The C of each Hilen file and its object are kept in the `target` too.
    assert!(dir.path().join("app/target/.c/app/main.c").is_file());
    #[cfg(unix)]
    let file = {
        use std::os::unix::fs::MetadataExt;
        program.metadata().unwrap().ino()
    };
    // A change behind the export of the library changes the program.
    write(
        dir.path().join("geo/shapes.hl"),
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
    write(dir.path().join("app/main.hl"), "main {\n    print(3)\n}\n").unwrap();
    assert!(built(&told_after_run(&dir, &["run", "app"])));
    assert!(kept(&told_after_run(&dir, &["run", "app"])));
}

#[test]
fn a_library_gives_heaps_and_takes_them() {
    let tree = "[package]\nname = \"tree\"\n";
    let app =
        "[package]\nname = \"app\"\n\n[dependencies]\ntree = { lib = \"../tree/tree.hllib\" }\n";
    let nodes = "Node {
    value: I64
    parent: Weak<Node>
    kids: [Heap<Node>]
}

Node {
    adopt Heap<Node> {
        kids.append(a)
    }

    static leaf I64 -> Node = Node { value: a parent: Weak.empty kids: [] }

    static zero -> Node = Node { value: 0 parent: Weak.empty kids: [] }
}

total Weak<Node> -> I64 {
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
        ("tree/hilen.toml", tree),
        ("tree/nodes.hl", nodes),
        ("tree/export.hl", "Node\ntotal\n"),
        ("app/hilen.toml", app),
        ("app/main.hl", main),
    ]);
    assert!(hilen(&dir, &["tree"]).status.success());
    remove_file(dir.path().join("tree/nodes.hl")).unwrap();
    remove_file(dir.path().join("tree/hilen.toml")).unwrap();
    let output = hilen(&dir, &["export", "tree/tree.hllib"]);
    let export = String::from_utf8(output.stdout).unwrap();
    assert!(
        export.contains("    parent: Weak<Node>\n    kids: [Heap<Node>]\n"),
        "{export}"
    );
    assert!(
        export.contains("    adopt Heap<Node> {\n        kids.append(a)\n    }\n"),
        "{export}"
    );
    assert!(
        export.contains("\ntotal Weak<Node> -> I64 { .. }\n"),
        "{export}"
    );
    assert!(export.contains("\n    static leaf I64 -> Node"), "{export}");
    assert_eq!(run_in(&dir, "app"), "3\n5\n0\n");
}

#[test]
fn behind_a_type_of_a_library_stands_a_static_function() {
    let dir = folder(&[
        ("geo/hilen.toml", GEO),
        ("geo/shapes.hl", &shapes()),
        ("geo/export.hl", SHAPES_EXPORT),
        ("app/hilen.toml", BY_PATH),
        ("app/main.hl", "main {\n    print(geo.Point.type)\n}\n"),
    ]);
    assert_eq!(run_in(&dir, "app"), "Point\n");
    write(
        dir.path().join("app/main.hl"),
        "main {\n    print(geo.Point.nope)\n}\n",
    )
    .unwrap();
    assert_eq!(
        error_in(&dir, &["run", "app"]),
        "app/main.hl:2:21: `geo.Point` has no `static` function `nope`"
    );
}

/// The project file of a program that uses the libraries `a` and `a_b`.
const USES_A_AND_A_B: &str = "[package]\nname = \"app\"\n\n[dependencies]\na = { path = \"../a\" }\na_b = { path = \"../a_b\" }\n";

/// 2 functions of 1 link whose C names would meet stop the build: 2 that
/// libraries give, 1 that only the library file of `a` holds, and 1 of
/// the program that its other file calls.
#[test]
fn functions_whose_c_names_would_meet_are_refused() {
    let given = folder(&[
        ("a/hilen.toml", "[package]\nname = \"a\"\n"),
        ("a/a.hl", "b_c -> I64 = 1\n"),
        ("a/export.hl", "b_c\n"),
        ("a_b/hilen.toml", "[package]\nname = \"a_b\"\n"),
        ("a_b/a_b.hl", "c -> I64 = 2\n"),
        ("a_b/export.hl", "c\n"),
        ("app/hilen.toml", USES_A_AND_A_B),
        (
            "app/main.hl",
            "main {\n    print(b_c())\n    print(c())\n}\n",
        ),
    ]);
    assert_eq!(
        error_in(&given, &["run", "app"]),
        "app: `a.b_c` and `a_b.c` get the same C name `hilen_fn_a_b_c`, so one of them needs another name"
    );
    let inside = folder(&[
        ("a/hilen.toml", "[package]\nname = \"a\"\n"),
        ("a/a.hl", "b_c -> I64 = 1\n\nx -> I64 = b_c() + 1\n"),
        ("a/export.hl", "x\n"),
        ("a_b/hilen.toml", "[package]\nname = \"a_b\"\n"),
        ("a_b/a_b.hl", "c -> I64 = 3\n"),
        ("a_b/export.hl", "c\n"),
        ("app/hilen.toml", USES_A_AND_A_B),
        ("app/main.hl", "main {\n    print(x())\n    print(c())\n}\n"),
    ]);
    assert_eq!(
        error_in(&inside, &["run", "app"]),
        "app: `a_b.c` and `a.b_c` get the same C name `hilen_fn_a_b_c`, so one of them needs another name"
    );
    let program = folder(&[
        ("gm/hilen.toml", "[package]\nname = \"gm\"\n"),
        ("gm/gm.hl", "hello -> I64 = 4\n"),
        ("gm/export.hl", "hello\n"),
        (
            "app/hilen.toml",
            "[package]\nname = \"app\"\n\n[dependencies]\ngm = { path = \"../gm\" }\n",
        ),
        (
            "app/main.hl",
            "main {\n    print(hello())\n    print(gm_hello())\n}\n",
        ),
        ("app/more.hl", "gm_hello -> I64 = 5\n"),
    ]);
    assert_eq!(
        error_in(&program, &["run", "app"]),
        "app/more.hl:1:1: `gm.hello` and `gm_hello` get the same C name `hilen_fn_gm_hello`, so one of them needs another name"
    );
}

/// The header of a project defines the structs 2 of its C files name and
/// declares the functions 1 Hilen file calls from another, also when 2
/// files use the structs of each other. No C file defines or declares any
/// of it again.
#[test]
fn a_project_shares_its_structs_and_functions_in_1_header() {
    let dir = folder(&[
        ("app/hilen.toml", "[package]\nname = \"app\"\n"),
        (
            "app/a.hl",
            "Point {\n    x: F64\n    y: F64\n}\n\nlength_of(l: Line) -> F64 = sqrt((l.end.x - l.start.x)^2 + (l.end.y - l.start.y)^2)\n",
        ),
        (
            "app/b.hl",
            "Line {\n    start: Point\n    end: Point\n}\n\nline_to(p: Point) -> Line = Line { start: Point { x: 0 y: 0 } end: p }\n",
        ),
        (
            "app/main.hl",
            "main {\n    print(length_of(line_to(Point { x: 3 y: 4 })))\n}\n",
        ),
    ]);
    assert_eq!(run_in(&dir, "app"), "5\n");
    let c = dir.path().join("app/target/.c/app");
    let header = read_to_string(c.join("app.h")).unwrap();
    for part in [
        "#ifndef HILEN_PROJECT_APP_H\n",
        "typedef struct Point {",
        "typedef struct Line {",
        "double hilen_fn_length_of(Line);",
        "Line hilen_fn_line_to(Point);",
    ] {
        assert!(header.contains(part), "{part} is not in:\n{header}");
    }
    for file in ["a.c", "b.c", "main.c"] {
        let text = read_to_string(c.join(file)).unwrap();
        assert!(text.contains("#include \"app.h\"\n"), "{file}:\n{text}");
        for part in [
            "typedef struct",
            "hilen_fn_line_to(Point);",
            "hilen_fn_length_of(Line);",
        ] {
            assert!(!text.contains(part), "{part} is in {file}:\n{text}");
        }
    }
}

/// A library gets a header in a folder named like it, with its structs
/// the program names and its functions the program calls.
#[test]
fn a_library_gives_its_structs_and_functions_in_its_header() {
    let dir = folder(&[
        ("geo/hilen.toml", GEO),
        ("geo/shapes.hl", &shapes()),
        ("geo/export.hl", SHAPES_EXPORT),
        ("app/hilen.toml", BY_PATH),
        ("app/main.hl", USES_GEO),
    ]);
    assert_eq!(run_in(&dir, "app"), USES_GEO_PRINTS);
    let c = dir.path().join("app/target/.c/app");
    let header = read_to_string(c.join("geo/geo.h")).unwrap();
    for part in [
        "#ifndef HILEN_PROJECT_GEO_H\n",
        "typedef struct Point {",
        "hilen_fn_geo_big(double);",
    ] {
        assert!(header.contains(part), "{part} is not in:\n{header}");
    }
    let main = read_to_string(c.join("main.c")).unwrap();
    assert!(main.contains("#include \"geo/geo.h\"\n"), "{main}");
    assert!(!main.contains("typedef struct Point"), "{main}");
}

#[test]
fn typed_errors_cross_a_library_boundary() {
    let dir = folder(&[
        ("geo/hilen.toml", GEO),
        ("geo/export.hl", "Problem\ncheck\n"),
        (
            "geo/check.hl",
            r#"Problem { code: I64 }

check I64 -> Result<Void, Problem> {
    if a < 0 {
        return Err(Problem { code: a })
    }
    Ok
}
"#,
        ),
        ("app/hilen.toml", BY_FILE),
        ("app/main.hl", "main {\n    print(check(-5))\n}\n"),
    ]);
    let output = hilen(&dir, &["geo"]);
    assert!(
        output.status.success(),
        "{}",
        String::from_utf8_lossy(&output.stderr)
    );
    assert_eq!(run_in(&dir, "app"), "Err(Problem { code: -5 })\n");
}

//! `export.hl`: the names of what a library gives. A struct alone gives
//! the struct with all its fields and methods, a struct with a list gives
//! only the methods of the list. Everything else stays in the library.

use std::fs::{remove_file, write};

use tempfile::TempDir;

use super::{error_in, folder, hilen, run_in};

const GEO: &str = "Point { x: F64 y: F64 }

Point {
    length = sqrt(x^2 + y^2)
    scale F64 = Point { x: x * a y: y * a }
}

Shape { side: F64 }

area(w: F64, h: F64) -> F64 = w * h

helper F64 = a + 1

uses F64 = helper(a) * 2

make -> Shape = Shape { side: 1 }

twice T = helper(a)
";

/// A library `geo` that gives what `export` names, and an app that uses
/// it with `main`.
fn project(export: &str, main: &str) -> TempDir {
    folder(&[
        ("geo/hilen.toml", "[package]\nname = \"geo\"\n"),
        ("geo/a.hl", GEO),
        ("geo/export.hl", export),
        (
            "app/hilen.toml",
            "[package]\nname = \"app\"\n\n[dependencies]\ngeo = { path = \"../geo\" }\n",
        ),
        ("app/main.hl", main),
    ])
}

#[test]
fn a_library_gives_only_what_its_export_names() {
    // The program has its own `helper`, the one of the library is not
    // given.
    let main = "main {
    p = geo.Point { x: 3 y: 4 }
    print(p.length)
    print(p.x)
    print(area(2, 3))
    print(uses(1))
    print(helper(1))
}

helper F64 = a * 10
";
    let dir = project("Point { length }\narea\nuses\n", main);
    assert_eq!(run_in(&dir, "app"), "5\n3\n6\n4\n10\n");
    let output = hilen(&dir, &["export", "geo"]);
    assert_eq!(
        String::from_utf8(output.stdout).unwrap(),
        "Point { x: F64 y: F64 }

Point {
    length -> F64 = sqrt(x^2 + y^2)
}

area(w: F64, h: F64) -> F64 = w * h

uses F64 -> F64 { .. }
"
    );
    write(
        dir.path().join("app/main.hl"),
        "main {\n    print(geo.helper(1))\n}\n",
    )
    .unwrap();
    assert_eq!(
        error_in(&dir, &["run", "app"]),
        "app/main.hl:2:15: the library `geo` has no function `helper`"
    );
    write(
        dir.path().join("app/main.hl"),
        "main {\n    p = geo.Point { x: 3 y: 4 }\n    print(p.scale(2))\n}\n",
    )
    .unwrap();
    assert_eq!(
        error_in(&dir, &["run", "app"]),
        "app/main.hl:3:13: `Point` has no method `scale`"
    );
    // A struct alone gives every method.
    write(dir.path().join("geo/export.hl"), "Point\n").unwrap();
    assert_eq!(run_in(&dir, "app"), "Point { x: 6 y: 8 }\n");
}

#[test]
fn a_library_needs_its_export_file() {
    let dir = project("area\n", "main {\n    print(area(2, 3))\n}\n");
    assert_eq!(run_in(&dir, "app"), "6\n");
    remove_file(dir.path().join("geo/export.hl")).unwrap();
    assert_eq!(
        error_in(&dir, &["run", "app"]),
        "app: app/../geo/export.hl: the library `geo` has no such file, which names what it gives"
    );
    assert_eq!(
        error_in(&dir, &["geo"]),
        "geo: geo/export.hl: the library `geo` has no such file, which names what it gives"
    );
}

#[test]
fn a_program_has_no_export_file() {
    let dir = project("area\n", "main {\n    print(area(2, 3))\n}\n");
    write(dir.path().join("app/export.hl"), "main\n").unwrap();
    assert_eq!(
        error_in(&dir, &["run", "app"]),
        "app: app/export.hl: `app` has a `main`, so it is a program, which exports nothing"
    );
}

#[test]
fn each_name_of_the_export_file_is_a_thing_of_the_library() {
    let main = "main {\n    print(area(2, 3))\n}\n";
    let dir = project("area\nnope\n", main);
    assert_eq!(
        error_in(&dir, &["run", "app"]),
        "app: app/../geo/export.hl: the library `geo` has no struct, function or constant `nope`"
    );
    write(dir.path().join("geo/export.hl"), "area\nPoint { size }\n").unwrap();
    assert_eq!(
        error_in(&dir, &["run", "app"]),
        "app: app/../geo/export.hl: `Point` has no method `size`"
    );
}

/// A program could get a value of a struct it cannot name, so a function
/// that gives one is not exported.
#[test]
fn an_exported_function_gives_only_exported_structs() {
    let dir = project("area\nmake\n", "main {\n    print(area(2, 3))\n}\n");
    assert_eq!(
        error_in(&dir, &["run", "app"]),
        "app/../geo/a.hl:16:1: `make` is exported, but it gives a `Shape`, which export.hl does not name"
    );
    write(dir.path().join("geo/export.hl"), "area\nmake\nShape\n").unwrap();
    assert_eq!(run_in(&dir, "app"), "6\n");
}

/// Each program makes its own copy of a template, so its code can name
/// only what the library gives.
#[test]
fn an_exported_template_names_only_what_the_library_gives() {
    let dir = project("twice\n", "main {\n    print(twice(2.5))\n}\n");
    assert_eq!(
        error_in(&dir, &["run", "app"]),
        "app/../geo/a.hl:18:1: export.hl gives `twice`, but its code names `helper`, which export.hl does not give"
    );
    write(dir.path().join("geo/export.hl"), "twice\nhelper\n").unwrap();
    assert_eq!(run_in(&dir, "app"), "3.5\n");
}

#[test]
fn a_hidden_function_changes_its_callers_value() {
    let dir = project(
        "grow\n",
        "main {\n    xs = [1]\n    grow(xs)\n    print(xs)\n}\n",
    );
    write(
        dir.path().join("geo/a.hl"),
        "helper F64 = a + 1\ngrow [F64] { a.append(helper(1)) }\n",
    )
    .unwrap();
    let output = hilen(&dir, &["export", "geo"]);
    let shown = String::from_utf8(output.stdout).unwrap();
    assert!(shown.contains("{ .. mut a }"), "{shown}");
    assert_eq!(run_in(&dir, "app"), "[1 2]\n");
}

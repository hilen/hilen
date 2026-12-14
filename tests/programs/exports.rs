//! `export.math`: the names of what a library gives. A struct alone gives
//! the struct with all its fields and methods, a struct with a list gives
//! only the methods of the list. Everything else stays in the library.

use std::fs::{remove_file, write};

use tempfile::TempDir;

use super::{error_in, folder, math, run_in};

const GEO: &str = "Point { x: R y: R }

Point {
    length = sqrt(x^2 + y^2)
    scale R = Point { x: x * a y: y * a }
}

Shape { side: R }

area(w: R, h: R) -> R = w * h

helper R = a + 1

uses R = helper(a) * 2

make -> Shape = Shape { side: 1 }

twice T = helper(a)
";

/// A library `geo` that gives what `export` names, and an app that uses
/// it with `main`.
fn project(export: &str, main: &str) -> TempDir {
    folder(&[
        ("geo/math.toml", "[package]\nname = \"geo\"\n"),
        ("geo/a.math", GEO),
        ("geo/export.math", export),
        (
            "app/math.toml",
            "[package]\nname = \"app\"\n\n[dependencies]\ngeo = { path = \"../geo\" }\n",
        ),
        ("app/main.math", main),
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

helper R = a * 10
";
    let dir = project("Point { length }\narea\nuses\n", main);
    assert_eq!(run_in(&dir, "app"), "5\n3\n6\n4\n10\n");
    let output = math(&dir, &["export", "geo"]);
    assert_eq!(
        String::from_utf8(output.stdout).unwrap(),
        "Point { x: R y: R }

Point {
    length -> R = sqrt(x^2 + y^2)
}

area(w: R, h: R) -> R = w * h

uses R -> R { .. }
"
    );
    write(
        dir.path().join("app/main.math"),
        "main {\n    print(geo.helper(1))\n}\n",
    )
    .unwrap();
    assert_eq!(
        error_in(&dir, &["run", "app"]),
        "app/main.math:2:15: the library `geo` has no function `helper`"
    );
    write(
        dir.path().join("app/main.math"),
        "main {\n    p = geo.Point { x: 3 y: 4 }\n    print(p.scale(2))\n}\n",
    )
    .unwrap();
    assert_eq!(
        error_in(&dir, &["run", "app"]),
        "app/main.math:3:13: `Point` has no method `scale`"
    );
    // A struct alone gives every method.
    write(dir.path().join("geo/export.math"), "Point\n").unwrap();
    assert_eq!(run_in(&dir, "app"), "Point { x: 6 y: 8 }\n");
}

#[test]
fn a_library_needs_its_export_file() {
    let dir = project("area\n", "main {\n    print(area(2, 3))\n}\n");
    assert_eq!(run_in(&dir, "app"), "6\n");
    remove_file(dir.path().join("geo/export.math")).unwrap();
    assert_eq!(
        error_in(&dir, &["run", "app"]),
        "app: app/../geo/export.math: the library `geo` has no such file, which names what it gives"
    );
    assert_eq!(
        error_in(&dir, &["geo"]),
        "geo: geo/export.math: the library `geo` has no such file, which names what it gives"
    );
}

#[test]
fn a_program_has_no_export_file() {
    let dir = project("area\n", "main {\n    print(area(2, 3))\n}\n");
    write(dir.path().join("app/export.math"), "main\n").unwrap();
    assert_eq!(
        error_in(&dir, &["run", "app"]),
        "app: app/export.math: `app` has a `main`, so it is a program, which exports nothing"
    );
}

#[test]
fn each_name_of_the_export_file_is_a_thing_of_the_library() {
    let main = "main {\n    print(area(2, 3))\n}\n";
    let dir = project("area\nnope\n", main);
    assert_eq!(
        error_in(&dir, &["run", "app"]),
        "app: app/../geo/export.math: the library `geo` has no struct, function or constant `nope`"
    );
    write(dir.path().join("geo/export.math"), "area\nPoint { size }\n").unwrap();
    assert_eq!(
        error_in(&dir, &["run", "app"]),
        "app: app/../geo/export.math: `Point` has no method `size`"
    );
}

/// A program could get a value of a struct it cannot name, so a function
/// that gives one is not exported.
#[test]
fn an_exported_function_gives_only_exported_structs() {
    let dir = project("area\nmake\n", "main {\n    print(area(2, 3))\n}\n");
    assert_eq!(
        error_in(&dir, &["run", "app"]),
        "app/../geo/a.math:16:1: `make` is exported, but it gives a `Shape`, which export.math does not name"
    );
    write(dir.path().join("geo/export.math"), "area\nmake\nShape\n").unwrap();
    assert_eq!(run_in(&dir, "app"), "6\n");
}

/// Each program makes its own copy of a template, so its code can name
/// only what the library gives.
#[test]
fn an_exported_template_names_only_what_the_library_gives() {
    let dir = project("twice\n", "main {\n    print(twice(2.5))\n}\n");
    assert_eq!(
        error_in(&dir, &["run", "app"]),
        "app/../geo/a.math:18:1: export.math gives `twice`, but its code names `helper`, which export.math does not give"
    );
    write(dir.path().join("geo/export.math"), "twice\nhelper\n").unwrap();
    assert_eq!(run_in(&dir, "app"), "3.5\n");
}

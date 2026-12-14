//! Tests: `expect`, the `test` blocks, and `math test`.

use super::{error_in, folder, freed, math, run, stops};

#[test]
fn a_failed_expect_names_its_place_its_code_and_both_values() {
    let (out, err) =
        stops("main {\n    x = 4\n    print(x)\n    expect(x + 0 == 5)\n    print(\"never\")\n}\n");
    assert_eq!(out, "4\n");
    assert_eq!(
        err,
        "main.math:4:5: expect(x + 0 == 5) failed, left is 4, right is 5\n"
    );
    let (_, err) = stops("main {\n    name = \"London\"\n    expect(name != \"London\")\n}\n");
    assert_eq!(
        err,
        "main.math:3:5: expect(name != \"London\") failed, left is \"London\", right is \"London\"\n"
    );
}

#[test]
fn a_failed_expect_with_no_comparison_writes_no_values() {
    let (_, err) = stops("main {\n    ready = false\n    expect(ready)\n}\n");
    assert_eq!(err, "main.math:3:5: expect(ready) failed\n");
}

/// A chain stops at the first pair that does not hold, so a value behind
/// that pair is never computed, and it is not written.
#[test]
fn a_failed_chain_writes_the_values_it_computed() {
    let chain = |x: &str| {
        stops(&format!(
            "main {{\n    x = {x}\n    expect(0 <= x < 1)\n}}\n"
        ))
        .1
    };
    assert_eq!(
        chain("5"),
        "main.math:3:5: expect(0 <= x < 1) failed, the values are 0, 5 and 1\n"
    );
    assert_eq!(
        chain("-1"),
        "main.math:3:5: expect(0 <= x < 1) failed, the values are 0 and -1\n"
    );
    let (out, err) = stops(
        "step R {\n    print(a)\n    a\n}\n\nmain {\n    expect(step(2) < step(1) < step(3))\n}\n",
    );
    assert_eq!(out, "2\n1\n");
    assert_eq!(
        err,
        "main.math:7:5: expect(step(2) < step(1) < step(3)) failed, the values are 2 and 1\n"
    );
}

#[test]
fn an_expect_that_holds_does_nothing_and_frees_its_values() {
    let source = "main {
    name = \"a\"
    expect(name == \"a\")
    expect(name + \"b\" != \"a\")
    expect(1 < 2)
    expect(\"a\" < name + \"b\" < \"z\")
    print(\"done\")
}
";
    assert_eq!(freed(source), "done\n");
}

const TESTED: &str = "add(x: R, y: R) = x + y

test adds {
    expect(add(2, 2) == 4)
}

test fails {
    print(\"before\")
    eprint(\"to stderr\")
    expect(add(2, 2) == 5)
    print(\"never\")
}

test after {
    expect(add(1, 1) == 2)
}
";

#[test]
fn math_test_runs_each_test_and_shows_what_a_failed_one_printed() {
    let dir = folder(&[("calc.math", TESTED)]);
    let output = math(&dir, &["test", "calc.math"]);
    assert_eq!(output.status.code(), Some(1));
    assert_eq!(
        String::from_utf8(output.stdout).unwrap(),
        "ok adds
failed fails
    before
    to stderr
    calc.math:10:5: expect(add(2, 2) == 5) failed, left is 4, right is 5
ok after
2 passed, 1 failed
"
    );
}

#[test]
fn math_test_passes_when_every_test_does() {
    let dir = folder(&[
        (
            "calc.math",
            "test one {\n    expect(1 + 1 == 2)\n    expect(args.is_empty)\n}\n\nmain {\n}\n",
        ),
        ("plain.math", "main {\n    print(1)\n}\n"),
    ]);
    let output = math(&dir, &["test", "calc.math"]);
    assert!(output.status.success());
    assert_eq!(
        String::from_utf8(output.stdout).unwrap(),
        "ok one\n1 passed, 0 failed\n"
    );
    let output = math(&dir, &["test", "plain.math"]);
    assert!(output.status.success());
    assert_eq!(String::from_utf8(output.stdout).unwrap(), "no tests\n");
}

#[test]
fn math_test_runs_the_tests_of_every_file_of_a_library() {
    let dir = folder(&[
        ("shapes/math.toml", "[package]\nname = \"shapes\"\n"),
        (
            "shapes/area.math",
            "square R = a * a\n\ntest squares {\n    expect(square(3) == 9)\n}\n",
        ),
        (
            "shapes/more.math",
            "double R = 2 * a\n\ntest doubles {\n    expect(double(2) == 5)\n}\n",
        ),
        ("shapes/export.math", "square\ndouble\n"),
    ]);
    let output = math(&dir, &["test", "shapes"]);
    assert_eq!(output.status.code(), Some(1));
    assert_eq!(
        String::from_utf8(output.stdout).unwrap(),
        "ok squares
failed doubles
    more.math:4:5: expect(double(2) == 5) failed, left is 4, right is 5
1 passed, 1 failed
"
    );
}

/// A mistake in a test stops only `math test`.
#[test]
fn a_normal_build_leaves_the_tests_out() {
    let source = "test broken {\n    expect(nope == 1)\n}\n\nmain {\n    print(1)\n}\n";
    assert_eq!(run(source), "1\n");
    let dir = folder(&[("main.math", source)]);
    assert_eq!(
        error_in(&dir, &["test", "main.math"]),
        "main.math:2:12: unknown name `nope`"
    );
}

/// `test` is a word only in front of the name of a test, so a function
/// can still be named `test`. A test cannot have the name of a function:
/// `math run` starts both by the name alone.
#[test]
fn a_test_has_a_name_that_no_function_has() {
    let source =
        "test {\n    print(1)\n}\n\ntest checks {\n    test()\n}\n\nmain {\n    test()\n}\n";
    assert_eq!(run(source), "1\n");
    let dir = folder(&[("main.math", source)]);
    let output = math(&dir, &["test", "main.math"]);
    assert_eq!(
        String::from_utf8(output.stdout).unwrap(),
        "ok checks\n1 passed, 0 failed\n"
    );
    let clash = folder(&[(
        "main.math",
        "add R = a + 1\n\ntest add {\n    expect(add(1) == 2)\n}\n",
    )]);
    assert_eq!(
        error_in(&clash, &["test", "main.math"]),
        "main.math:3:6: test `add` has the name of a function, `math run` would start the function"
    );
}

/// The run button of an editor starts 1 test with `math run` and its name.
#[test]
fn math_run_starts_a_test_by_its_name() {
    let dir = folder(&[("calc.math", TESTED)]);
    let passed = math(&dir, &["run", "calc.math", "adds"]);
    assert!(passed.status.success());
    assert_eq!(String::from_utf8(passed.stdout).unwrap(), "ok adds\n");
    let failed = math(&dir, &["run", "calc.math", "fails"]);
    assert_eq!(failed.status.code(), Some(1));
    assert_eq!(String::from_utf8(failed.stdout).unwrap(), "before\n");
    let told = String::from_utf8(failed.stderr).unwrap();
    assert!(
        told.starts_with(
            "to stderr\ncalc.math:10:5: expect(add(2, 2) == 5) failed, left is 4, right is 5\n"
        ),
        "{told}"
    );
}

#[test]
fn a_test_is_checked_like_main() {
    let twice = folder(&[(
        "main.math",
        "test one {\n    expect(true)\n}\n\ntest one {\n    expect(true)\n}\n",
    )]);
    assert_eq!(
        error_in(&twice, &["test", "main.math"]),
        "main.math:5:6: test `one` is defined twice"
    );
    let value = folder(&[("main.math", "test one {\n    5\n}\n")]);
    assert_eq!(
        error_in(&value, &["test", "main.math"]),
        "main.math:2:5: a test gives no value, end this line with `;`"
    );
    let capital = folder(&[("main.math", "test one_Two {\n    expect(true)\n}\n")]);
    assert_eq!(
        error_in(&capital, &["test", "main.math"]),
        "main.math:1:6: test `one_Two` is written in small letters, like `one_two`"
    );
}

/// The export of a library has no copy of a function that calls `expect`,
/// so the code in the library runs, and its message names the file of the
/// library.
#[test]
fn a_failed_expect_in_a_library_names_the_file_of_the_library() {
    let dir = folder(&[
        ("geo/math.toml", "[package]\nname = \"geo\"\n"),
        (
            "geo/checks.math",
            "positive R -> R {\n    expect(a > 0)\n    a\n}\n",
        ),
        ("geo/export.math", "positive\n"),
        (
            "app/math.toml",
            "[package]\nname = \"app\"\n\n[dependencies]\ngeo = { path = \"../geo\" }\n",
        ),
        (
            "app/main.math",
            "main {\n    print(geo.positive(2))\n    print(geo.positive(-1))\n}\n",
        ),
    ]);
    let output = math(&dir, &["run", "app"]);
    assert_eq!(output.status.code(), Some(1));
    assert_eq!(String::from_utf8(output.stdout).unwrap(), "2\n");
    let told = String::from_utf8(output.stderr).unwrap();
    assert_eq!(
        told.lines().next(),
        Some("checks.math:2:5: expect(a > 0) failed, left is -1, right is 0")
    );
    let export = math(&dir, &["export", "geo"]);
    let export = String::from_utf8(export.stdout).unwrap();
    assert!(export.contains("positive R -> R { .. }"), "{export}");
}

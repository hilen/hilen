use std::{fs::write, process::Command};

use tempfile::tempdir;

use super::{error, run, values};

/// A formula, and a number with more digits than a real holds.
const FORMULA: &str = r"f R = a^2 + 3*a

main {
    print(f(4) / 2)
    print(5344535435783465346875643584368954369853469854365983476534987564398756)
}
";

/// What `FORMULA` prints.
const FORMULA_PRINTS: &str = "14\n5.344535435783466e+69\n";

/// The example of the repo has every feature of the language in 1 small
/// project: a program of 3 source files and the library it uses.
#[test]
fn the_example_runs() {
    let example = concat!(env!("CARGO_MANIFEST_DIR"), "/examples");
    // What the compiler keeps goes into a folder of the test.
    let kept = tempdir().unwrap();
    let math = |words: &[&str]| {
        let output = Command::new(env!("CARGO_BIN_EXE_math"))
            .args(words)
            .env("XDG_CACHE_HOME", kept.path())
            .output()
            .unwrap();
        assert!(
            output.status.success(),
            "{}",
            String::from_utf8_lossy(&output.stderr)
        );
        String::from_utf8(output.stdout).unwrap()
    };
    let prints = "20\n2\n120\n-1\n6\n5\nPoint { x: 3 y: 0 }\nPoint { x: 0 y: 0 }\n5\nC { r: -7 i: 24 }\n9\nPair { first: 2 second: 1 }\n3\nPoint { x: 0.25 y: 0 }\nV4\n32\nV6\nV6\nV6\n6\n4\n6\n1\n4\nStep(Point { x: 3 y: 6 })\n3\n1\nSome(2)\n0\n1.5\nRect(3 -4)\n-12\n-4\n17\n97\ntrue\n[2 3 5 7 11 13 17 19]\n77\n[[1 2] [0 1]]\n96\n32\n";
    assert_eq!(math(&["run", example]), prints);
    // A source file of the project names the project too.
    let file = concat!(env!("CARGO_MANIFEST_DIR"), "/examples/features.math");
    assert_eq!(math(&["run", file]), prints);
    // The library of the example gives its header.
    let library = concat!(env!("CARGO_MANIFEST_DIR"), "/examples/geo");
    let header = math(&["header", library]);
    assert!(
        header.contains("\norigin -> Point = Point { x: 0 y: 0 }\n"),
        "{header}"
    );
}

#[test]
fn run_builds_the_program_and_starts_it() {
    let dir = tempdir().unwrap();
    let file = dir.path().join("main.math");
    write(&file, FORMULA).unwrap();
    let output = Command::new(env!("CARGO_BIN_EXE_math"))
        .arg("run")
        .arg(&file)
        .output()
        .unwrap();
    assert!(
        output.status.success(),
        "{}",
        String::from_utf8_lossy(&output.stderr)
    );
    assert_eq!(String::from_utf8(output.stdout).unwrap(), FORMULA_PRINTS);
    // The program is built in a temp folder, not next to the source.
    assert!(!dir.path().join("main").exists());
    // When the program has ended, 1 line of stderr says how long the
    // build took and how long the program ran.
    let told = String::from_utf8(output.stderr).unwrap();
    let times = told.strip_prefix("built in ").unwrap();
    let (built, ran) = times.split_once(", ran in ").unwrap();
    let is_time = |text: &str| {
        let (number, unit) = text.split_once(' ').unwrap();
        number.parse::<f64>().is_ok() && (unit == "ms" || unit == "s")
    };
    assert!(is_time(built), "{told}");
    assert!(is_time(ran.strip_suffix('\n').unwrap()), "{told}");
}

#[test]
fn run_of_a_source_with_a_mistake_starts_nothing() {
    let dir = tempdir().unwrap();
    let file = dir.path().join("main.math");
    write(&file, "f R {\n    a\n}\n").unwrap();
    let output = Command::new(env!("CARGO_BIN_EXE_math"))
        .arg("run")
        .arg(&file)
        .output()
        .unwrap();
    assert_eq!(output.status.code(), Some(1));
    assert!(output.stdout.is_empty());
    let told = String::from_utf8(output.stderr).unwrap();
    assert!(
        told.ends_with("main.math: no `main` function, a program starts in `main { }`\n"),
        "{told}"
    );
}

#[test]
fn a_formula_calls_another_function() {
    assert_eq!(run(FORMULA), FORMULA_PRINTS);
}

#[test]
fn functions_take_several_values() {
    let source = r"area(width: R, height: R) {
    width * height
}

double R = 2 * a

main {
    print(double(area(3, 4)))
    print(area(1.5, 2))
}
";
    assert_eq!(run(source), "24\n3\n");
}

#[test]
fn operators_follow_the_order_of_math() {
    let found = values(&[
        "1 + 2 * 3",
        "(1 + 2) * 3",
        "7 - 2 - 1",
        "8 / 4 / 2",
        "-2^2",
        "2^3^2",
        "2^-1",
        "2^10",
    ]);
    assert_eq!(found, ["7", "9", "4", "1", "-4", "512", "0.5", "1024"]);
}

#[test]
fn numbers_print_in_their_shortest_form() {
    let found = values(&[
        "100",
        "1500",
        "-0",
        "0 * -1",
        "1 / 3",
        "0.1 + 0.2",
        "1e20",
        "1.5e-7",
        "1 / 0",
        "-1 / 0",
        "0 / 0 - 0 / 0",
    ]);
    assert_eq!(
        found,
        [
            "100",
            "1500",
            "0",
            "0",
            "0.3333333333333333",
            "0.30000000000000004",
            "1e+20",
            "1.5e-07",
            "inf",
            "-inf",
            "nan",
        ]
    );
}

#[test]
fn an_unknown_function_is_refused() {
    let source = r"main {
    print(g(1))
}
";
    assert_eq!(error(source), "main.math:2:11: unknown function `g`");
}

#[test]
fn an_unknown_name_is_refused() {
    let source = r"f R {
    y
}
";
    assert_eq!(error(source), "main.math:2:5: unknown name `y`");
}

#[test]
fn a_wrong_number_of_arguments_is_refused() {
    let source = r"f R {
    a
}

main {
    print(f(1, 2))
}
";
    assert_eq!(
        error(source),
        "main.math:6:11: wrong number of arguments for `f`: 1 needed, 2 given"
    );
}

#[test]
fn a_call_without_a_value_is_not_a_number() {
    let source = r"main {
    print(1 + print(1))
}
";
    assert_eq!(
        error(source),
        "main.math:2:15: this call gives no value, but a number is needed here"
    );
}

#[test]
fn a_call_without_a_value_cannot_be_printed() {
    let source = r"main {
    print(print(1))
}
";
    assert_eq!(
        error(source),
        "main.math:2:11: this call gives no value, but a value is needed here"
    );
}

#[test]
fn a_function_with_a_written_result_needs_a_value() {
    let source = r"f -> R {
}
";
    assert_eq!(
        error(source),
        "main.math:2:1: `f` must give a `R`, but its body ends without a value"
    );
}

#[test]
fn a_broken_formula_is_refused() {
    let source = r"main {
    print(1 +)
}
";
    assert_eq!(
        error(source),
        "main.math:2:14: expected a number, a name or `(`, found `)`"
    );
}

#[test]
fn a_program_needs_a_main() {
    let source = r"f {
}
";
    assert_eq!(
        error(source),
        "main.math: no `main` function, a program starts in `main { }`"
    );
}

#[test]
fn main_gives_no_value() {
    assert_eq!(
        error("main {\n    1 + 2\n}\n"),
        "main.math:2:7: `main` gives no value, end this line with `;`"
    );
    assert_eq!(
        error("main R {\n}\n"),
        "main.math:1:1: `main` takes no parameters"
    );
    assert_eq!(
        error("main -> R {\n    1\n}\n"),
        "main.math:1:1: `main` gives no value, remove `-> R`"
    );
}

/// A text in quotes stands only as the value of `print`. Math has no text
/// values.
#[test]
fn print_writes_a_text() {
    let source = r#"main {
    print("Ip V4")
    print("say \"hi\"\tand \\ go\nnext")
    print("")
}
"#;
    assert_eq!(run(source), "Ip V4\nsay \"hi\"\tand \\ go\nnext\n\n");
    assert_eq!(
        error("main {\n    x = \"a\"\n}\n"),
        "main.math:2:9: a text stands only as the value of `print`, like `print(\"V4\")`"
    );
    assert_eq!(
        error("main {\n    print(\"abc\n}\n"),
        "main.math:2:11: this text has no `\"` at its end, a text ends on its line"
    );
    assert_eq!(
        error("main {\n    print(\"a\\q\")\n}\n"),
        "main.math:2:13: a text knows the escapes `\\\"`, `\\\\`, `\\n` and `\\t`"
    );
}

use std::{
    fs::write,
    process::{Command, Output},
};

use tempfile::{TempDir, tempdir};

fn build(source: &str) -> (TempDir, Output) {
    let dir = tempdir().unwrap();
    let file = dir.path().join("main.math");
    write(&file, source).unwrap();
    let output = Command::new(env!("CARGO_BIN_EXE_math"))
        .arg(&file)
        .output()
        .unwrap();
    (dir, output)
}

fn run(source: &str) -> String {
    let (dir, output) = build(source);
    assert!(
        output.status.success(),
        "{}",
        String::from_utf8_lossy(&output.stderr)
    );
    let program = Command::new(dir.path().join("main")).output().unwrap();
    assert!(program.status.success());
    String::from_utf8(program.stdout).unwrap()
}

fn values(exprs: &[&str]) -> Vec<String> {
    let prints: String = exprs
        .iter()
        .map(|expr| format!("    print({expr});\n"))
        .collect();
    run(&format!("fn main() {{\n{prints}}}\n"))
        .lines()
        .map(str::to_owned)
        .collect()
}

fn error(source: &str) -> String {
    let (dir, output) = build(source);
    assert!(!output.status.success());
    let text = String::from_utf8(output.stderr).unwrap();
    let folder = format!("{}/", dir.path().display());
    text.trim_end().strip_prefix(&folder).unwrap().to_owned()
}

#[test]
fn run_builds_the_program_and_starts_it() {
    let dir = tempdir().unwrap();
    let file = dir.path().join("main.math");
    write(&file, include_str!("../examples/formula.math")).unwrap();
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
    assert_eq!(String::from_utf8(output.stdout).unwrap(), "14\n");
    // The program is built in a temp folder, not next to the source.
    assert!(!dir.path().join("main").exists());
}

#[test]
fn run_of_a_source_with_a_mistake_starts_nothing() {
    let dir = tempdir().unwrap();
    let file = dir.path().join("main.math");
    write(&file, "fn f(x: Real) -> Real {\n    x\n}\n").unwrap();
    let output = Command::new(env!("CARGO_BIN_EXE_math"))
        .arg("run")
        .arg(&file)
        .output()
        .unwrap();
    assert_eq!(output.status.code(), Some(1));
    assert!(output.stdout.is_empty());
    let told = String::from_utf8(output.stderr).unwrap();
    assert!(
        told.ends_with("main.math: no `main` function, a program starts in `fn main()`\n"),
        "{told}"
    );
}

#[test]
fn a_formula_calls_another_function() {
    assert_eq!(run(include_str!("../examples/formula.math")), "14\n");
}

#[test]
fn functions_take_several_values() {
    assert_eq!(run(include_str!("../examples/area.math")), "24\n3\n");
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
    let source = r"fn main() {
    print(g(1));
}
";
    assert_eq!(error(source), "main.math:2:11: unknown function `g`");
}

#[test]
fn an_unknown_variable_is_refused() {
    let source = r"fn f(x: Real) -> Real {
    y
}
";
    assert_eq!(error(source), "main.math:2:5: unknown variable `y`");
}

#[test]
fn a_wrong_number_of_arguments_is_refused() {
    let source = r"fn f(x: Real) -> Real {
    x
}

fn main() {
    print(f(1, 2));
}
";
    assert_eq!(
        error(source),
        "main.math:6:11: wrong number of arguments for `f`: 1 needed, 2 given"
    );
}

#[test]
fn a_call_without_a_value_is_not_a_number() {
    let source = r"fn main() {
    print(print(1));
}
";
    assert_eq!(
        error(source),
        "main.math:2:11: this call gives no value, but a number is needed here"
    );
}

#[test]
fn a_function_with_a_result_needs_a_value() {
    let source = r"fn f() -> Real {
}
";
    assert_eq!(
        error(source),
        "main.math:2:1: `f` must give a `Real`, but its body ends without a value"
    );
}

#[test]
fn a_broken_formula_is_refused() {
    let source = r"fn main() {
    print(1 +);
}
";
    assert_eq!(
        error(source),
        "main.math:2:14: expected a number, a name or `(`, found `)`"
    );
}

#[test]
fn a_program_needs_a_main() {
    let source = r"fn f() {
}
";
    assert_eq!(
        error(source),
        "main.math: no `main` function, a program starts in `fn main()`"
    );
}

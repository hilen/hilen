//! The programs the compiler builds and the mistakes it refuses. Each test
//! goes through the `math` binary.

mod basics;
mod calls;
mod language;
mod library;
mod names;
mod structs;
mod templates;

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
        .map(|expr| format!("    print({expr})\n"))
        .collect();
    run(&format!("main {{\n{prints}}}\n"))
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

/// The structs most of the tests on structs work with.
const POINT: &str = "Point { x: R y: R }
Line { from: Point to: Point }
";

/// The error of a program that starts with `POINT`, which takes 2 lines.
fn point_error(rest: &str) -> String {
    error(&format!("{POINT}{rest}"))
}

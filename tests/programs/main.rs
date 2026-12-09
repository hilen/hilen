//! The programs the compiler builds and the mistakes it refuses. Each test
//! goes through the `math` binary.

mod basics;
mod calls;
mod enums;
mod files;
mod flow;
mod language;
mod library;
mod lists;
mod names;
mod projects;
mod structs;
mod templates;
mod texts;

use std::{
    fs::{create_dir_all, write},
    process::{Command, Output},
};

use tempfile::{TempDir, tempdir};

/// A folder with the files of a test, each by its path from the folder.
fn folder(files: &[(&str, &str)]) -> TempDir {
    let dir = tempdir().unwrap();
    for (path, text) in files {
        let path = dir.path().join(path);
        create_dir_all(path.parent().unwrap()).unwrap();
        write(path, text).unwrap();
    }
    dir
}

/// Runs `math` with some words in the folder of a test. What the compiler
/// keeps goes into that folder too, so a test leaves nothing behind.
fn math(dir: &TempDir, words: &[&str]) -> Output {
    Command::new(env!("CARGO_BIN_EXE_math"))
        .args(words)
        .current_dir(dir.path())
        .env("XDG_CACHE_HOME", dir.path().join(".cache"))
        .output()
        .unwrap()
}

/// What the program at `path` prints, a path from the folder of the test.
fn run_in(dir: &TempDir, path: &str) -> String {
    let output = math(dir, &["run", path]);
    assert!(
        output.status.success(),
        "{}",
        String::from_utf8_lossy(&output.stderr)
    );
    String::from_utf8(output.stdout).unwrap()
}

/// What `math` with these words tells when it fails.
fn error_in(dir: &TempDir, words: &[&str]) -> String {
    let output = math(dir, words);
    assert!(!output.status.success());
    String::from_utf8(output.stderr)
        .unwrap()
        .trim_end()
        .to_owned()
}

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
    let program = Command::new(dir.path().join("target").join("main"))
        .output()
        .unwrap();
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

//! The programs the compiler builds and the mistakes it refuses. Each test
//! goes through the `math` binary.

mod arrays;
mod basics;
mod c;
mod calls;
mod cli;
mod compare;
mod enums;
mod examples;
mod explicit;
mod exports;
mod files;
mod flow;
mod functions;
mod guard;
mod heaps;
mod json;
mod language;
mod leave;
mod library;
mod lists;
mod moves;
mod names;
mod numbers;
mod options;
mod parents;
mod prints;
mod projects;
mod reflection;
mod scripts;
mod statics;
mod structs;
mod system;
mod templates;
mod testing;
mod texts;
mod threads;
mod time;
mod type_names;
mod unwrap;
mod written;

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
        .current_dir(dir.path())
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

/// What a program prints, when it frees every list, text and function
/// value it made.
fn freed(source: &str) -> String {
    let (dir, output) = build(source);
    assert!(
        output.status.success(),
        "{}",
        String::from_utf8_lossy(&output.stderr)
    );
    let program = Command::new(dir.path().join("target").join("main"))
        .current_dir(dir.path())
        .env("MATH_LISTS", "1")
        .output()
        .unwrap();
    assert!(program.status.success());
    assert_eq!(
        String::from_utf8(program.stderr).unwrap(),
        "lists left: 0\n"
    );
    String::from_utf8(program.stdout).unwrap()
}

/// The structs most of the tests on structs work with.
const POINT: &str = "Point { x: R y: R }
Line { from: Point to: Point }
";

/// The error of a program that starts with `POINT`, which takes 2 lines.
fn point_error(rest: &str) -> String {
    error(&format!("{POINT}{rest}"))
}

/// What a program prints to stderr when it stops with a mistake while it
/// runs, after what it printed to stdout.
fn stops(source: &str) -> (String, String) {
    let (dir, output) = build(source);
    assert!(
        output.status.success(),
        "{}",
        String::from_utf8_lossy(&output.stderr)
    );
    let program = Command::new(dir.path().join("target").join("main"))
        .current_dir(dir.path())
        .output()
        .unwrap();
    assert_eq!(program.status.code(), Some(1));
    (
        String::from_utf8(program.stdout).unwrap(),
        String::from_utf8(program.stderr).unwrap(),
    )
}

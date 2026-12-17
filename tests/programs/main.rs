//! The programs the compiler builds and the mistakes it refuses. Each test
//! goes through the `hl` binary.

mod arrays;
mod basics;
mod build_modes;
mod c;
mod calls;
mod cli;
mod compare;
mod driver;
mod embed;
mod enums;
mod examples;
mod explicit;
mod exports;
mod files;
mod flow;
mod frontend;
mod functions;
mod guard;
mod heaps;
mod json;
mod language;
mod leave;
mod library;
mod lists;
#[cfg(target_os = "macos")]
mod macho;
mod moves;
mod names;
#[cfg(unix)]
mod network;
mod numbers;
mod options;
mod parents;
#[cfg(unix)]
mod parity;
mod prints;
mod projects;
mod reflection;
mod scripts;
#[cfg(unix)]
mod self_host;
mod sets;
mod slices;
mod standalone;
mod statics;
mod structs;
mod system;
mod templates;
mod testing;
mod texts;
mod threads;
mod time;
mod toml;
mod type_names;
mod unwrap;
mod waits;
mod written;

use std::{
    env::var_os,
    fs::{create_dir_all, write},
    path::PathBuf,
    process::{Command, Output},
};

use tempfile::{TempDir, tempdir};

fn reference_path() -> PathBuf {
    PathBuf::from(env!("CARGO_BIN_EXE_hl"))
}

fn compiler_path() -> PathBuf {
    let Some(path) = var_os("HILEN_TEST_COMPILER") else {
        return reference_path();
    };
    PathBuf::from(path)
        .canonicalize()
        .expect("invalid HILEN_TEST_COMPILER")
}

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

/// Runs `hl` with some words in the folder of a test. What the compiler
/// keeps goes into that folder too, so a test leaves nothing behind.
fn hilen(dir: &TempDir, words: &[&str]) -> Output {
    Command::new(compiler_path())
        .args(words)
        .current_dir(dir.path())
        .env("XDG_CACHE_HOME", dir.path().join(".cache"))
        .output()
        .unwrap()
}

/// What the program at `path` prints, a path from the folder of the test.
fn run_in(dir: &TempDir, path: &str) -> String {
    let output = hilen(dir, &["run", path]);
    assert!(
        output.status.success(),
        "{}",
        String::from_utf8_lossy(&output.stderr)
    );
    String::from_utf8(output.stdout).unwrap()
}

/// What `hilen` with these words tells when it fails.
fn error_in(dir: &TempDir, words: &[&str]) -> String {
    let output = hilen(dir, words);
    assert!(!output.status.success());
    String::from_utf8(output.stderr)
        .unwrap()
        .trim_end()
        .to_owned()
}

fn build(source: &str) -> (TempDir, Output) {
    let dir = tempdir().unwrap();
    let file = dir.path().join("main.hl");
    write(&file, source).unwrap();
    let output = Command::new(compiler_path())
        .arg(&file)
        .env("XDG_CACHE_HOME", dir.path().join(".cache"))
        .output()
        .unwrap();
    #[cfg(unix)]
    if let Some(peer) = var_os("HILEN_COMPARE_RUNTIME") {
        let path = PathBuf::from(peer).canonicalize().expect("invalid HILEN_COMPARE_RUNTIME");
        parity::compare_build(source, dir.path(), &output, &path);
    }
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
    freed_with_workers(source, None)
}

fn freed_with_workers<'a>(source: &str, workers: impl Into<Option<&'a str>>) -> String {
    let (dir, output) = build(source);
    assert!(
        output.status.success(),
        "{}",
        String::from_utf8_lossy(&output.stderr)
    );
    let mut command = Command::new(dir.path().join("target").join("main"));
    if let Some(count) = workers.into() {
        command.env("HILEN_WORKERS", count);
    }
    let program = command
        .current_dir(dir.path())
        .env("HILEN_LISTS", "1")
        .output()
        .unwrap();
    assert!(
        program.status.success(),
        "{}: {}",
        program.status,
        String::from_utf8_lossy(&program.stderr)
    );
    assert_eq!(
        String::from_utf8(program.stderr).unwrap(),
        "lists left: 0\n"
    );
    String::from_utf8(program.stdout).unwrap()
}

/// The structs most of the tests on structs work with.
const POINT: &str = "Point { x: F64 y: F64 }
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

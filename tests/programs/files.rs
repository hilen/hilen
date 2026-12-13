//! The file functions of the standard library. A program runs in the
//! folder of its test, and a relative path starts there.

use std::process::Command;

use super::{error, folder, math, run_in};

const FILES: &str = r#"main {
    print(folder_exists("data"))
    print(make_folder("data/inner"))
    print(folder_exists("data/inner"))
    print(write_file("data/notes.txt", "one\n"))
    print(append_file("data/notes.txt", "two\n"))
    print(file_exists("data/notes.txt"))
    print(file_exists("data"))
    print(read_file("data/notes.txt"))
    print(copy_file("data/notes.txt", "data/copy.txt"))
    print(rename("data/copy.txt", "data/moved.txt"))
    print(read_folder("data"))
    print(read_file("data/missing.txt"))
    print(remove_folder("data"))
    print(remove_file("data/notes.txt"))
    print(remove_file("data/moved.txt"))
    print(remove_folder("data/inner"))
    print(remove_folder("data"))
    print(folder_exists("data"))
    lines = read_file("lines.txt") {
        Ok(text) text.lines
        Err(why) [why]
    }
    print(lines)
}
"#;

const PRINTS: &str = r#"false
Ok
true
Ok
Ok
true
false
Ok("one\ntwo\n")
Ok
Ok
Ok(["inner" "moved.txt" "notes.txt"])
Err("cannot read data/missing.txt: no such file or directory")
Err("cannot remove data: directory not empty")
Ok
Ok
Ok
Ok
false
["a" "b"]
"#;

#[test]
fn a_program_makes_reads_and_removes_files() {
    let dir = folder(&[("main.math", FILES), ("lines.txt", "a\r\nb\n")]);
    assert_eq!(run_in(&dir, "main.math"), PRINTS);
    // The program removed all it made, and only the file of the test is
    // left beside it.
    assert!(!dir.path().join("data").exists());
    assert!(dir.path().join("lines.txt").is_file());
}

/// Every text and list the file functions give is freed.
#[test]
fn every_text_of_a_file_is_freed() {
    let dir = folder(&[("main.math", FILES), ("lines.txt", "a\r\nb\n")]);
    let output = math(&dir, &["main.math"]);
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
    assert_eq!(String::from_utf8(program.stdout).unwrap(), PRINTS);
    assert_eq!(
        String::from_utf8(program.stderr).unwrap(),
        "lists left: 0\n"
    );
}

#[test]
fn a_file_function_takes_texts_and_has_its_name() {
    assert_eq!(
        error("main {\n    print(read_file(1))\n}\n"),
        "main.math:2:21: a `Text` is needed here, but this is a `Z`"
    );
    assert_eq!(
        error("main {\n    print(rename(\"a\"))\n}\n"),
        "main.math:2:11: wrong number of arguments for `rename`: 2 needed, 1 given"
    );
    assert_eq!(
        error("read_file R = a\n\nmain {\n    print(1)\n}\n"),
        "main.math:1:1: `read_file` belongs to the standard library, a program cannot define it"
    );
}

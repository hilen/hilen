//! `hl compare`: the program as hilen writes its C next to variants of
//! its C files, each built in the same way and run.

use std::fs::{read_to_string, write};

use super::{error_in, folder, hilen};

const PROGRAM: &str = "main {\n    print(7)\n}\n";

/// The label and the output column of each row of the table.
fn rows(stdout: &[u8]) -> Vec<(String, String)> {
    String::from_utf8_lossy(stdout)
        .lines()
        .skip(1)
        .map(|line| {
            let mut cells = line.split_whitespace();
            let label = cells.next().unwrap_or_default().to_string();
            let output = cells.next().unwrap_or_default().to_string();
            (label, output)
        })
        .collect()
}

/// A variant that prints what the program prints is the same, one that
/// prints another number differs and fails the command. The disassembly
/// of 2 programs from the same C is the same text.
#[test]
fn each_variant_is_built_run_and_checked() {
    let dir = folder(&[("main.hl", PROGRAM)]);
    let alone = hilen(&dir, &["compare", "main.hl", "--runs", "1"]);
    assert!(
        alone.status.success(),
        "{}",
        String::from_utf8_lossy(&alone.stderr)
    );
    assert_eq!(
        rows(&alone.stdout),
        [("hilen".to_string(), "-".to_string())]
    );
    let c = read_to_string(dir.path().join("target/.c/main/main.c")).unwrap();
    assert!(c.contains("hilen_print_int64_line(7);"), "{c}");
    write(dir.path().join("main.copy.c"), &c).unwrap();
    write(dir.path().join("main.eight.c"), c.replace("(7);", "(8);")).unwrap();
    let copied = hilen(
        &dir,
        &[
            "compare",
            "main.hl",
            "main.copy.c",
            "--runs",
            "2",
            "--asm",
            "asm",
        ],
    );
    assert!(
        copied.status.success(),
        "{}",
        String::from_utf8_lossy(&copied.stderr)
    );
    assert_eq!(
        rows(&copied.stdout)[1],
        ("copy".to_string(), "same".to_string())
    );
    let original = read_to_string(dir.path().join("asm/hilen.s")).unwrap();
    let copy = read_to_string(dir.path().join("asm/copy.s")).unwrap();
    assert!(original.contains("main>:\n"), "{original}");
    assert_eq!(original, copy);
    let other = hilen(
        &dir,
        &[
            "compare",
            "main.hl",
            "main.copy.c",
            "main.eight.c",
            "--runs",
            "1",
        ],
    );
    assert!(!other.status.success());
    assert_eq!(
        rows(&other.stdout)[1..],
        [
            ("copy".to_string(), "same".to_string()),
            ("eight".to_string(), "differs".to_string())
        ]
    );
}

#[test]
fn a_variant_names_a_c_file_of_the_program() {
    let dir = folder(&[("main.hl", PROGRAM), ("other.fast.c", "int x;\n")]);
    let told = error_in(&dir, &["compare", "main.hl", "other.fast.c"]);
    assert!(
        told.contains("the program has no C file `other.c`, its C files are main.c"),
        "{told}"
    );
}

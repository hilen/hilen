//! Every variable of C gets its first value where it is declared, in the
//! standard library and in the C that math writes. No warning of `cc` asks
//! for that for every kind of variable, so this test does.

use std::{
    fs::{read_dir, read_to_string},
    path::{Path, PathBuf},
    process::Command,
};

/// The text with each comment, text in quotes and letter in quotes made
/// spaces, so a brace or a `;` inside them counts for nothing. The lines
/// stay where they are.
fn code_only(text: &str) -> String {
    let mut kept = String::with_capacity(text.len());
    let mut letters = text.chars().peekable();
    while let Some(letter) = letters.next() {
        match letter {
            '/' if letters.peek() == Some(&'*') => {
                kept.push(' ');
                let mut last = ' ';
                for inside in letters.by_ref() {
                    kept.push(if inside == '\n' { '\n' } else { ' ' });
                    if last == '*' && inside == '/' {
                        break;
                    }
                    last = inside;
                }
            }
            '/' if letters.peek() == Some(&'/') => {
                kept.push(' ');
                while letters.peek().is_some_and(|next| *next != '\n') {
                    letters.next();
                    kept.push(' ');
                }
            }
            '"' | '\'' => {
                kept.push(' ');
                while let Some(inside) = letters.next() {
                    kept.push(' ');
                    if inside == '\\' {
                        letters.next();
                        kept.push(' ');
                    } else if inside == letter {
                        break;
                    }
                }
            }
            _ => kept.push(letter),
        }
    }
    kept
}

/// The line declares a variable and gives it no value, like `char a[4];`
/// or `struct stat info;`.
fn declares_bare(line: &str) -> bool {
    let Some(body) = line.strip_suffix(';') else {
        return false;
    };
    if body.contains(['=', '{', '}']) {
        return false;
    }
    let mut body = body.to_string();
    if let Some(start) = body.find("alignas(")
        && let Some(end) = body[start..].find(')')
    {
        body.replace_range(start..=start + end, " ");
    }
    let body = body.split('[').next().unwrap_or_default();
    if body.contains(['(', ')']) {
        return false;
    }
    let words: Vec<&str> = body
        .split(|letter: char| letter.is_whitespace() || letter == '*')
        .filter(|word| !word.is_empty())
        .collect();
    words.len() >= 2
        && words.iter().all(|word| {
            word.chars()
                .all(|letter| letter.is_alphanumeric() || letter == '_')
        })
        && !["return", "goto", "case", "typedef", "extern", "else"].contains(&words[0])
}

/// The lines of a text of C that declare a variable with no first value,
/// each with its number from 1. The fields of a struct take none.
fn without_value(text: &str) -> Vec<(usize, String)> {
    let code = code_only(text);
    // For each `{` that is open: it holds fields or the values of a list,
    // not code.
    let mut fields: Vec<bool> = Vec::new();
    let mut found = Vec::new();
    for (at, line) in code.lines().enumerate() {
        let line = line.trim();
        if !fields.last().copied().unwrap_or(false) && declares_bare(line) {
            found.push((at + 1, line.to_string()));
        }
        for (place, letter) in line.char_indices() {
            match letter {
                '{' => fields.push(opens_fields(&line[..place])),
                '}' => {
                    fields.pop();
                }
                _ => {}
            }
        }
    }
    found
}

/// The `{` behind `before` opens fields or the values of a list, not code:
/// it stands behind `struct`, `union` or `enum`, with or without a name,
/// or behind `=`.
fn opens_fields(before: &str) -> bool {
    let before = before.trim_end();
    before.ends_with('=')
        || before
            .split_whitespace()
            .rev()
            .take(2)
            .any(|word| ["struct", "union", "enum"].contains(&word))
}

fn files_in(folder: &Path, endings: &[&str], found: &mut Vec<PathBuf>) {
    for entry in read_dir(folder).unwrap() {
        let path = entry.unwrap().path();
        if path.is_dir() {
            if path.file_name().is_some_and(|name| name != "target") {
                files_in(&path, endings, found);
            }
        } else if path
            .extension()
            .is_some_and(|ending| endings.iter().any(|wanted| ending == *wanted))
        {
            found.push(path);
        }
    }
}

#[test]
fn a_declaration_with_no_value_is_found() {
    let text = "typedef struct Pair {\n    int64_t a;\n} Pair;\n\nstatic char empty[1];\nextern int64_t count;\n\nvoid f(void) {\n    char message[96];\n    struct stat info;\n    size_t got = 0;\n    return got;\n    printf(\"{\");\n    Text *text;\n    for (int64_t at = 0; at < 2; at++) {\n        char buffer[8];\n    }\n}\n";
    let lines: Vec<usize> = without_value(text).into_iter().map(|(at, _)| at).collect();
    assert_eq!(lines, [5, 9, 10, 14, 16]);
}

/// Each variable of the C files and headers of the standard library has
/// its first value.
#[test]
fn the_standard_library_gives_each_variable_a_value() {
    let mut files = Vec::new();
    files_in(
        &Path::new(env!("CARGO_MANIFEST_DIR")).join("std"),
        &["c", "h"],
        &mut files,
    );
    files.sort();
    let mut bare = Vec::new();
    for file in &files {
        for (line, text) in without_value(&read_to_string(file).unwrap()) {
            bare.push(format!("{}:{line}: {text}", file.display()));
        }
    }
    assert!(bare.is_empty(), "{}", bare.join("\n"));
}

/// Each variable of the C that math writes has its first value.
#[test]
fn the_c_of_math_gives_each_variable_a_value() {
    let root = Path::new(env!("CARGO_MANIFEST_DIR"));
    let mut files = Vec::new();
    files_in(&root.join("tests").join("sources"), &["math"], &mut files);
    files_in(&root.join("examples"), &["math"], &mut files);
    files.retain(|file| {
        // A file of a library is no program.
        !file
            .parent()
            .is_some_and(|folder| folder.ends_with("examples/libraries/gm"))
    });
    files.sort();
    let kept = tempfile::tempdir().unwrap();
    let mut bare = Vec::new();
    for file in &files {
        let output = Command::new(env!("CARGO_BIN_EXE_math"))
            .args(["c", file.to_str().unwrap()])
            .current_dir(kept.path())
            .env("XDG_CACHE_HOME", kept.path())
            .output()
            .unwrap();
        assert!(
            output.status.success(),
            "{}: {}",
            file.display(),
            String::from_utf8_lossy(&output.stderr)
        );
        let c = String::from_utf8(output.stdout).unwrap();
        for (line, text) in without_value(&c) {
            bare.push(format!("{}, line {line} of the C: {text}", file.display()));
        }
    }
    assert!(files.len() >= 8, "{files:?}");
    assert!(bare.is_empty(), "{}", bare.join("\n"));
}

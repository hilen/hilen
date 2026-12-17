//! The C of the standard library and the C that hilen writes.

mod checks;
#[path = "../server/executable.rs"]
mod executable;
mod names;
mod values;

use std::{
    fs::read_dir,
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

/// The C files and headers of the standard library.
fn std_files() -> Vec<PathBuf> {
    let mut files = Vec::new();
    files_in(
        &Path::new(env!("CARGO_MANIFEST_DIR")).join("std"),
        &["c", "h"],
        &mut files,
    );
    files.sort();
    files
}

/// The C that hilen writes of each program in the folders of the repo
/// `folders`, with its Hilen file.
fn c_of_programs(folders: &[&str]) -> Vec<(PathBuf, String)> {
    let root = Path::new(env!("CARGO_MANIFEST_DIR"));
    let mut files = Vec::new();
    for folder in folders {
        files_in(&root.join(folder), &["hl"], &mut files);
    }
    files.retain(|file| {
        // A file of a library is no program.
        !file
            .parent()
            .is_some_and(|folder| folder.ends_with("examples/libraries/gm"))
    });
    files.sort();
    assert!(files.len() >= 8, "{files:?}");
    let kept = tempfile::tempdir().unwrap();
    let compiler = executable::compiler();
    let mut made = Vec::with_capacity(files.len());
    for file in files {
        let output = Command::new(&compiler)
            .args(["c", file.to_str().unwrap()])
            .current_dir(kept.path())
            .env("C_INCLUDE_PATH", root.join("libraries/tls/native"))
            .env("XDG_CACHE_HOME", kept.path())
            .output()
            .unwrap();
        assert!(
            output.status.success(),
            "{}: {}",
            file.display(),
            String::from_utf8_lossy(&output.stderr)
        );
        made.push((file, String::from_utf8(output.stdout).unwrap()));
    }
    made
}

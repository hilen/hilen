use std::{
    collections::BTreeSet,
    env::{current_exe, split_paths, var_os},
    fs::{copy, create_dir, read, read_dir},
    os::unix::fs::symlink,
    path::{Path, PathBuf},
    process::Command,
};

use tempfile::tempdir;

use super::{compiler_path, parity::compare, reference_path};

fn checked(command: &mut Command) {
    let output = command.output().unwrap();
    let out = String::from_utf8_lossy(&output.stdout);
    let errors = String::from_utf8_lossy(&output.stderr);
    assert!(output.status.success(), "{command:?}\n{out}\n{errors}");
    print!("{out}");
}

fn sources(root: &Path) {
    for name in ["standalone", "compiler", "std"] {
        let destination = root.join(name);
        create_dir(&destination).unwrap();
        for entry in read_dir(name).unwrap() {
            let path = entry.unwrap().path();
            let extension = path.extension().and_then(|ext| ext.to_str());
            if matches!(extension, Some("hl" | "toml" | "c" | "h")) {
                copy(&path, destination.join(path.file_name().unwrap())).unwrap();
            }
        }
    }
}

fn generated(root: &Path) -> BTreeSet<PathBuf> {
    let mut files = BTreeSet::new();
    let mut pending = vec![root.to_owned()];
    while let Some(dir) = pending.pop() {
        for entry in read_dir(dir).unwrap() {
            let path = entry.unwrap().path();
            if path.is_dir() {
                pending.push(path);
            } else if path.extension().is_some_and(|ext| ext == "c" || ext == "h") {
                files.insert(path.strip_prefix(root).unwrap().to_owned());
            }
        }
    }
    files
}

#[test]
#[ignore = "builds three generations of the compiler"]
fn self_compilation() {
    let temp = tempdir().unwrap();
    let root = temp.path();
    sources(root);
    let tools = root.join("tools");
    create_dir(&tools).unwrap();
    for tool in ["cc", "as", "ld", "cat"] {
        let path = split_paths(&var_os("PATH").unwrap())
            .map(|dir| dir.join(tool))
            .find(|path| path.is_file())
            .unwrap_or_else(|| panic!("missing {tool}"));
        symlink(path.canonicalize().unwrap(), tools.join(tool)).unwrap();
    }

    let isolated = |program: &Path, cache: &str| {
        let mut command = Command::new(program);
        command
            .current_dir(root)
            .env_clear()
            .env("HOME", root)
            .env("PATH", &tools)
            .env("XDG_CACHE_HOME", root.join(cache));
        command
    };
    let a = root.join("a");
    if var_os("HILEN_TEST_COMPILER").is_some() {
        copy(compiler_path(), &a).unwrap();
    } else {
        checked(
            Command::new(compiler_path())
                .current_dir(root)
                .env("XDG_CACHE_HOME", root.join("cache-a"))
                .arg("standalone"),
        );
        copy(root.join("standalone/target/standalone"), &a).unwrap();
    }
    let b = root.join("b");
    let c = root.join("c");
    checked(isolated(&a, "cache-b").arg("standalone").arg(&b));
    checked(isolated(&b.join("program"), "cache-c").arg("standalone").arg(&c));
    let files = generated(&b);
    assert!(files.contains(Path::new("program.c")));
    assert!(files.contains(Path::new("program.h")));
    assert_eq!(files, generated(&c));
    for path in &files {
        let first = read(b.join(path)).unwrap();
        let second = read(c.join(path)).unwrap();
        assert!(first == second, "different output in {}", path.display());
    }
    println!("{} identical files", files.len());
    compare(&reference_path(), &c.join("program"));
    checked(
        isolated(&current_exe().unwrap(), "cache-tests")
            .env("HILEN_TEST_COMPILER", c.join("program"))
            .args(["standalone::", "driver::", "--include-ignored"]),
    );
}

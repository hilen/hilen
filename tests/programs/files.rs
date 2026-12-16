//! The file functions of the standard library. A program runs in the
//! folder of its test, and a relative path starts there.

use std::process::Command;

use super::{error, folder, hilen, run_in};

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
    let dir = folder(&[("main.hl", FILES), ("lines.txt", "a\r\nb\n")]);
    assert_eq!(run_in(&dir, "main.hl"), PRINTS);
    // The program removed all it made, and only the file of the test is
    // left beside it.
    assert!(!dir.path().join("data").exists());
    assert!(dir.path().join("lines.txt").is_file());
}

/// Every text and list the file functions give is freed.
#[test]
fn every_text_of_a_file_is_freed() {
    let dir = folder(&[("main.hl", FILES), ("lines.txt", "a\r\nb\n")]);
    let output = hilen(&dir, &["main.hl"]);
    assert!(
        output.status.success(),
        "{}",
        String::from_utf8_lossy(&output.stderr)
    );
    let program = Command::new(dir.path().join("target").join("main"))
        .current_dir(dir.path())
        .env("HILEN_LISTS", "1")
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
        "main.hl:2:21: a `Text` is needed here, but this is an `I64`"
    );
    assert_eq!(
        error("main {\n    print(rename(\"a\"))\n}\n"),
        "main.hl:2:11: wrong number of arguments for `rename`: 2 needed, 1 given"
    );
    assert_eq!(
        error("read_file F64 = a\n\nmain {\n    print(1)\n}\n"),
        "main.hl:1:1: `read_file` belongs to the standard library, a program cannot define it"
    );
}

#[test]
fn script_paths_metadata_and_links() {
    let source = r#"main {
    print(join_path("a", "b"))
    print(join_path("a/", "b"))
    print(join_path("a", "/b"))
    print(file_name("one/two/"))
    print(parent_folder("/one//two/"))
    print(parent_folder("two"))
    print(parent_folder("/"))
    print(extension("a.b/file.tar.gz"))
    print(extension(".hidden").is_empty)
    print(home()? == "/tmp/hilen home")
    print(platform())
    print(hostname()?.is_empty)
    start = current_folder()?
    make_folder("sub")?
    make_symlink("sub", "link")?
    print(is_symlink("link"))
    print(read_symlink("link")?)
    print(resolve_path("link")? == join_path(start, "sub"))
    remove_file("link")?
    change_folder("sub")?
    write_file("hello", "abc")?
    info = file_info("hello")?
    print(info.size)
    print(info.is_file)
    print(info.modified.stamp > 0)
    print(file_info(".")?.is_folder)
    make_symlink("missing", "broken")?
    print(is_symlink("broken"))
    print(file_exists("broken"))
    remove_file("broken")?
    change_folder(start)?
    print(file_exists("sub/hello"))
}
"#;
    let dir = folder(&[("main.hl", source)]);
    let out = hilen(&dir, &["main.hl"]);
    assert!(
        out.status.success(),
        "{}",
        String::from_utf8_lossy(&out.stderr)
    );
    let out = Command::new(dir.path().join("target/main"))
        .current_dir(dir.path())
        .env("HOME", "/tmp/hilen home")
        .env("HILEN_LISTS", "1")
        .output()
        .unwrap();
    assert!(out.status.success(), "{out:?}");
    assert_eq!(String::from_utf8_lossy(&out.stderr), "lists left: 0\n");
    let platform = if cfg!(target_os = "macos") {
        "macos"
    } else {
        "linux"
    };
    assert_eq!(
        String::from_utf8_lossy(&out.stdout),
        format!(
            "a/b\na/b\n/b\ntwo\n/one\n.\n/\ngz\ntrue\ntrue\n{platform}\nfalse\ntrue\nsub\ntrue\n3\ntrue\ntrue\ntrue\ntrue\nfalse\ntrue\n"
        )
    );
}

#[test]
fn script_path_errors_leave_the_folder_unchanged() {
    let source = r#"main {
    start = current_folder()?
    print(change_folder("absent"))
    print(file_info("absent"))
    print(read_symlink("."))
    print(resolve_path("." + letter(0)))
    print(make_symlink("absent", "." + letter(0)))
    print(current_folder()? == start)
}
"#;
    let output = super::freed(source);
    let lines: Vec<_> = output.lines().collect();
    assert_eq!(lines.len(), 6, "{output}");
    assert!(
        lines[..5].iter().all(|line| line.starts_with("Err(")),
        "{output}"
    );
    assert_eq!(lines[5], "true");
}

#[test]
fn binary_files_and_text_preserve_bytes() {
    let source = r#"check_bytes -> Result {
    path = "bytes.bin"
    write_bytes(path, [])?
    empty = read_bytes(path)?
    print(empty.count)
    bytes: [U8] = []
    for i = 0..256 {
        bytes.append(U8(i))
    }
    write_bytes(path, bytes)?
    append_bytes(path, [0 255])?
    read = read_bytes(path)?
    print(read.count)
    for i = 0..256 {
        if read[i] != U8(i) {
            return Err("wrong byte")
        }
    }
    print(read[256])
    print(read[257])
    read[0] = 9
    write_bytes(path, [read[0]])?
    short = read_bytes(path)?
    print(short)
    text = "aė水🍐"
    copy = Text.from_bytes(text.bytes)?
    print(copy == text)
    zero = Text.from_bytes([0 65])?
    print(zero.bytes)
    print(Text.from_bytes([192 128]))
    print(Text.from_bytes([237 160 128]))
    print(Text.from_bytes([244 144 128 128]))
    print(Text.from_bytes([226 130]))
    Ok
}

main {
    print(check_bytes())
    print(read_bytes("missing.bin"))
}
"#;
    let dir = folder(&[("main.hl", source)]);
    let errors = "Err(\"invalid UTF-8\")\n".repeat(4);
    assert_eq!(
        run_in(&dir, "main.hl"),
        format!(
            "0\n258\n0\n255\n[9]\ntrue\n[0 65]\n{errors}Ok\nErr(\"cannot read missing.bin: no such file or directory\")\n"
        )
    );
}

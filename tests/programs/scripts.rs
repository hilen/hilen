use std::fs::{read_dir, write};

use super::{error_in, folder, hilen};

#[cfg(unix)]
#[test]
fn executable_script_runs_from_the_callers_folder() {
    use super::compiler_path;
    use std::{
        env::{join_paths, split_paths, var_os},
        fs::{Permissions, create_dir, set_permissions},
        iter::once,
        os::unix::fs::{PermissionsExt, symlink},
        process::Command,
    };

    let dir = folder(&[
        ("marker", ""),
        ("tools/hilen.toml", "[package]\nname = \"tools\"\n"),
        ("tools/shared.hl", "show { print(args) }\n"),
        (
            "tools/bin/my tool.sh",
            "#!/usr/bin/env hl\nmain {\n    show()\n    print(file_exists(\"marker\"))\n    exit(7)\n}\n",
        ),
    ]);
    let script = dir.path().join("tools/bin/my tool.sh");
    set_permissions(&script, Permissions::from_mode(0o755)).unwrap();
    let link = dir.path().join("short");
    symlink(script, &link).unwrap();
    let bin = dir.path().join("bin");
    create_dir(&bin).unwrap();
    symlink(compiler_path(), bin.join("hl")).unwrap();
    let path = var_os("PATH").unwrap();
    let out = Command::new(link)
        .env(
            "PATH",
            join_paths(once(bin).chain(split_paths(&path))).unwrap(),
        )
        .env("XDG_CACHE_HOME", dir.path().join(".cache"))
        .current_dir(dir.path())
        .args(["two words", "--release", "--"])
        .output()
        .unwrap();
    assert_eq!(out.status.code(), Some(7), "{out:?}");
    assert_eq!(out.stdout, b"[\"two words\" \"--release\" \"--\"]\ntrue\n");
    assert!(out.stderr.is_empty(), "{out:?}");
}

#[test]
fn standalone_script_reuses_its_program_until_the_source_changes() {
    let dir = folder(&[("hello", "#!/usr/bin/env hl\nmain { print(1) }\n")]);
    let run = || {
        let out = hilen(&dir, &["hello"]);
        assert!(out.status.success() && out.stderr.is_empty(), "{out:?}");
        out.stdout
    };
    assert_eq!(run(), b"1\n");
    let cache = dir.path().join(".cache/hilen/scripts");
    let program = read_dir(cache)
        .unwrap()
        .next()
        .unwrap()
        .unwrap()
        .path()
        .join("target/script");
    let modified = program.metadata().unwrap().modified().unwrap();
    assert_eq!(run(), b"1\n");
    assert_eq!(program.metadata().unwrap().modified().unwrap(), modified);
    write(
        dir.path().join("hello"),
        "#!/usr/bin/env hl\nmain { print(2) }\n",
    )
    .unwrap();
    assert_eq!(run(), b"2\n");
    assert!(!dir.path().join("target").exists());
}

#[test]
fn scripts_share_a_manifest_and_rebuild_when_a_library_changes() {
    let dir = folder(&[
        ("hilen.toml", "invalid outer manifest"),
        ("words/hilen.toml", "[package]\nname = \"words\"\n"),
        ("words/shout.hl", "shout { print(1) }\n"),
        ("words/export.hl", "shout\n"),
        (
            "app/hilen.toml",
            "[package]\nname = \"tools\"\n[dependencies]\nwords = { path = \"../words\" }\n",
        ),
        ("app/shared.hl", "show { words.shout() }\n"),
        ("app/one.hl", "#!/usr/bin/env hl\nmain { show() }\n"),
        ("app/two.hl", "#!/usr/bin/env hl\nmain { print(2) }\n"),
        ("app/broken.hl", "#!/usr/bin/env hl\ninvalid\n"),
        ("app/bin/empty", "#!/usr/bin/env hl\n"),
    ]);
    let run = |name| {
        let out = hilen(&dir, &[name]);
        assert!(out.status.success() && out.stderr.is_empty(), "{out:?}");
        out.stdout
    };
    assert_eq!(run("app/one.hl"), b"1\n");
    assert_eq!(run("app/two.hl"), b"2\n");
    write(dir.path().join("words/shout.hl"), "shout { print(3) }\n").unwrap();
    assert_eq!(run("app/one.hl"), b"3\n");
    assert!(error_in(&dir, &["app/bin/empty"]).contains("main"));
    assert!(!dir.path().join("app/target").exists());
    assert!(!dir.path().join("words/target").exists());

    let built = hilen(&dir, &["words"]);
    assert!(built.status.success(), "{built:?}");
    write(
        dir.path().join("app/hilen.toml"),
        r#"[package]
name = "tools"
[dependencies]
words = { lib = "../words/words.hllib" }
"#,
    )
    .unwrap();
    write(dir.path().join("words/shout.hl"), "invalid").unwrap();
    assert_eq!(run("app/one.hl"), b"3\n");
}

#[test]
fn nested_script_views_show_the_requested_file() {
    let dir = folder(&[
        ("hilen.toml", "[package]\nname = \"tools\"\n"),
        ("shared.hl", "show { print(1) }\n"),
        ("bin/tool", "#!/usr/bin/env hl\nmain { print(789) }\n"),
    ]);
    for view in ["explicit", "c"] {
        let out = hilen(&dir, &[view, "bin/tool"]);
        assert!(out.status.success(), "{out:?}");
        assert!(
            String::from_utf8_lossy(&out.stdout).contains("789"),
            "{out:?}"
        );
    }
}

#[test]
fn main_returns_a_byte_as_the_process_status() {
    for (body, status) in [
        ("main { run(\"sh\", [\"-c\" \"exit 23\"])? }", 23),
        ("main -> U8 { 255 }", 255),
        ("main { U8(42); }", 0),
    ] {
        let dir = folder(&[("command", &format!("#!/usr/bin/env hl\n\n{body}\n"))]);
        let out = hilen(&dir, &["command"]);
        assert_eq!(out.status.code(), Some(status), "{out:?}");
        assert!(out.stdout.is_empty() && out.stderr.is_empty(), "{out:?}");
    }
}

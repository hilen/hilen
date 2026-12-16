use std::fs::{read_dir, write};

use super::{error_in, folder, math};

#[cfg(unix)]
#[test]
fn executable_script_runs_from_the_callers_folder() {
    use std::{
        env::{join_paths, split_paths, var_os},
        fs::{Permissions, set_permissions},
        iter::once,
        os::unix::fs::{PermissionsExt, symlink},
        path::Path,
        process::Command,
    };

    let dir = folder(&[
        ("marker", ""),
        ("tools/math.toml", "[package]\nname = \"tools\"\n"),
        ("tools/shared.math", "show { print(args) }\n"),
        (
            "tools/bin/my tool.sh",
            "#!/usr/bin/env math\nmain {\n    show()\n    print(file_exists(\"marker\"))\n    exit(7)\n}\n",
        ),
    ]);
    let script = dir.path().join("tools/bin/my tool.sh");
    set_permissions(&script, Permissions::from_mode(0o755)).unwrap();
    let link = dir.path().join("short");
    symlink(script, &link).unwrap();
    let bin = Path::new(env!("CARGO_BIN_EXE_math")).parent().unwrap();
    let path = var_os("PATH").unwrap();
    let out = Command::new(link)
        .env(
            "PATH",
            join_paths(once(bin.to_path_buf()).chain(split_paths(&path))).unwrap(),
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
    let dir = folder(&[("hello", "#!/usr/bin/env math\nmain { print(1) }\n")]);
    let run = || {
        let out = math(&dir, &["hello"]);
        assert!(out.status.success() && out.stderr.is_empty(), "{out:?}");
        out.stdout
    };
    assert_eq!(run(), b"1\n");
    let cache = dir.path().join(".cache/math/scripts");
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
        "#!/usr/bin/env math\nmain { print(2) }\n",
    )
    .unwrap();
    assert_eq!(run(), b"2\n");
    assert!(!dir.path().join("target").exists());
}

#[test]
fn scripts_share_a_manifest_and_rebuild_when_a_library_changes() {
    let dir = folder(&[
        ("math.toml", "invalid outer manifest"),
        ("words/math.toml", "[package]\nname = \"words\"\n"),
        ("words/shout.math", "shout { print(1) }\n"),
        ("words/export.math", "shout\n"),
        (
            "app/math.toml",
            "[package]\nname = \"tools\"\n[dependencies]\nwords = { path = \"../words\" }\n",
        ),
        ("app/shared.math", "show { words.shout() }\n"),
        ("app/one.math", "#!/usr/bin/env math\nmain { show() }\n"),
        ("app/two.math", "#!/usr/bin/env math\nmain { print(2) }\n"),
        ("app/broken.math", "#!/usr/bin/env math\ninvalid\n"),
        ("app/bin/empty", "#!/usr/bin/env math\n"),
    ]);
    let run = |name| {
        let out = math(&dir, &[name]);
        assert!(out.status.success() && out.stderr.is_empty(), "{out:?}");
        out.stdout
    };
    assert_eq!(run("app/one.math"), b"1\n");
    assert_eq!(run("app/two.math"), b"2\n");
    write(dir.path().join("words/shout.math"), "shout { print(3) }\n").unwrap();
    assert_eq!(run("app/one.math"), b"3\n");
    assert!(error_in(&dir, &["app/bin/empty"]).contains("main"));
    assert!(!dir.path().join("app/target").exists());
    assert!(!dir.path().join("words/target").exists());

    let built = math(&dir, &["words"]);
    assert!(built.status.success(), "{built:?}");
    write(
        dir.path().join("app/math.toml"),
        r#"[package]
name = "tools"
[dependencies]
words = { lib = "../words/words.mathlib" }
"#,
    )
    .unwrap();
    write(dir.path().join("words/shout.math"), "invalid").unwrap();
    assert_eq!(run("app/one.math"), b"3\n");
}

#[test]
fn nested_script_views_show_the_requested_file() {
    let dir = folder(&[
        ("math.toml", "[package]\nname = \"tools\"\n"),
        ("shared.math", "show { print(1) }\n"),
        ("bin/tool", "#!/usr/bin/env math\nmain { print(789) }\n"),
    ]);
    for view in ["explicit", "c"] {
        let out = math(&dir, &[view, "bin/tool"]);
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
        let dir = folder(&[("command", &format!("#!/usr/bin/env math\n\n{body}\n"))]);
        let out = math(&dir, &["command"]);
        assert_eq!(out.status.code(), Some(status), "{out:?}");
        assert!(out.stdout.is_empty() && out.stderr.is_empty(), "{out:?}");
    }
}

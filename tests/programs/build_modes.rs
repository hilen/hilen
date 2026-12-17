use std::{
    fs::{read, read_link, remove_file, write},
    process::Command,
};

use super::{error_in, folder, hilen, run_in};

#[test]
fn profile_selection_and_overrides_rebuild_the_program() {
    let dir = folder(&[
        (
            "app/hilen.toml",
            r#"[package]
name = "app"
[profile.debug]
opt-level = 1
flags = ["-DTEST=1"]
[profile.release]
opt-level = "s"
debug = false
lto = false
"#,
        ),
        ("app/main.hl", "main { print(42) }\n"),
    ]);
    let build = |words: &[&str]| {
        let output = hilen(&dir, words);
        assert!(output.status.success(), "{output:?}");
        String::from_utf8(output.stderr).unwrap()
    };
    assert!(build(&["run", "app"]).starts_with("built in "));
    assert!(build(&["run", "-O1", "app"]).starts_with("no change"));
    assert!(build(&["run", "--release", "app"]).starts_with("built in "));
    assert!(build(&["run", "--release", "-Os", "app"]).starts_with("no change"));
    assert!(build(&["run", "--release", "-g0", "app"]).starts_with("no change"));
    assert!(build(&["run", "--release", "-g", "app"]).starts_with("built in "));
}

#[test]
fn manifest_rejects_an_invalid_optimization_level() {
    let dir = folder(&[
        (
            "app/hilen.toml",
            "[package]\nname = 'app'\n[profile.debug]\nopt-level = 7\n",
        ),
        ("app/main.hl", "main {}\n"),
    ]);
    let message = error_in(&dir, &["run", "app"]);
    assert!(message.contains("opt-level"), "{message}");
}

#[test]
#[ignore = "set HILEN_TEST_COMPILER to the standalone compiler"]
fn the_cache_tracks_exports_dependencies_manifests_and_embedded_files() {
    let dir = folder(&[
        (
            "app/hilen.toml",
            "[package]\nname = 'app'\n[dependencies]\ngeo = { path = '../geo' }\n",
        ),
        (
            "app/main.hl",
            "WORD = embed_text(\"word\")\nUNUSED = embed_text(\"other\")\nmain { print(WORD)\n print(geo.answer()) }\n",
        ),
        ("app/word", "first"),
        ("app/other", "unused"),
        ("geo/hilen.toml", "[package]\nname = 'geo'\n"),
        ("geo/export.hl", "answer\n"),
        ("geo/lib.hl", "answer = 12\n"),
    ]);
    let link = || read_link(dir.path().join("app/target/app")).unwrap();
    assert_eq!(run_in(&dir, "app"), "first\n12\n");
    let first = link();
    assert_eq!(run_in(&dir, "app"), "first\n12\n");
    assert_eq!(first, link());
    remove_file(dir.path().join("app/target").join(&first)).unwrap();
    assert_eq!(run_in(&dir, "app"), "first\n12\n");
    let restored = link();
    assert_ne!(first, restored);
    write(dir.path().join("app/other"), "changed").unwrap();
    assert_eq!(run_in(&dir, "app"), "first\n12\n");
    assert_ne!(restored, link());
    write(dir.path().join("app/word"), "second").unwrap();
    assert_eq!(run_in(&dir, "app"), "second\n12\n");
    assert_ne!(first, link());
    write(dir.path().join("geo/lib.hl"), "answer = 13\n").unwrap();
    assert_eq!(run_in(&dir, "app"), "second\n13\n");
    let changed = link();
    write(dir.path().join("geo/export.hl"), "// public\nanswer\n").unwrap();
    assert_eq!(run_in(&dir, "app"), "second\n13\n");
    assert_ne!(changed, link());
    let exported = link();
    write(dir.path().join("geo/hilen.toml"), "[package]\nname = 'geo'\n# test\n").unwrap();
    assert_eq!(run_in(&dir, "app"), "second\n13\n");
    assert_ne!(exported, link());
}

#[test]
fn named_start_and_program_arguments() {
    let dir = folder(&[(
        "main.hl",
        "main { print(1) }\nanswer = 42\nshow { print(args[0]) }\n",
    )]);
    let named = hilen(&dir, &["run", "main.hl", "answer"]);
    assert!(named.status.success(), "{named:?}");
    assert_eq!(named.stdout, b"42\n");
    let passed = hilen(&dir, &["run", "main.hl", "show", "--", "two words"]);
    assert!(passed.status.success(), "{passed:?}");
    assert_eq!(passed.stdout, b"two words\n");
}

#[test]
fn selective_exports_keep_private_methods_inside_the_library() {
    let dir = folder(&[
        ("geo/hilen.toml", "[package]\nname = 'geo'\n"),
        ("geo/export.hl", "Point { double }\nanswer\n"),
        (
            "geo/lib.hl",
            r"// A position
Point { x: I64 }

Point {
    double -> I64 = x + x
    triple -> I64 = x + x + x
}

answer = 42
private_value = 10
",
        ),
        (
            "app/hilen.toml",
            "[package]\nname = 'app'\n[dependencies]\ngeo = { path = '../geo' }\n",
        ),
        ("app/main.hl", "main { p = geo.Point { x: 3 }\n print(p.double) }"),
    ]);
    let exported = hilen(&dir, &["export", "geo"]);
    assert!(exported.status.success(), "{exported:?}");
    let text = String::from_utf8(exported.stdout).unwrap();
    assert_eq!(
        text,
        "// A position\nPoint { x: I64 }\n\nPoint {\n    double -> I64 = x + x\n}\n\nanswer -> I64 = 42\n"
    );
    assert_eq!(run_in(&dir, "app"), "6\n");
    write(
        dir.path().join("app/main.hl"),
        "main { p = geo.Point { x: 3 }\n print(p.triple) }",
    )
    .unwrap();
    let message = error_in(&dir, &["run", "app"]);
    assert!(message.contains("triple"), "{message}");
}

#[test]
fn nested_libraries_only_expose_direct_imports() {
    let dir = folder(&[
        ("base/hilen.toml", "[package]\nname = 'base'\n"),
        ("base/export.hl", "base_value\n"),
        ("base/lib.hl", "base_value -> I64 = 20\n"),
        (
            "geo/hilen.toml",
            "[package]\nname = 'geo'\n[dependencies]\nbase = { path = '../base' }\n",
        ),
        ("geo/lib.hl", "answer -> I64 = base.base_value() + 2\n"),
        ("geo/export.hl", "answer\n"),
        (
            "app/hilen.toml",
            "[package]\nname = 'app'\n[dependencies]\ngeo = { path = '../geo' }\n",
        ),
        ("app/main.hl", "main { print(geo.answer()) }\n"),
    ]);
    assert_eq!(run_in(&dir, "app"), "22\n");
    write(dir.path().join("base/lib.hl"), "base_value -> I64 = 30\n").unwrap();
    assert_eq!(run_in(&dir, "app"), "32\n");
    write(dir.path().join("app/main.hl"), "main { print(base_value()) }\n").unwrap();
    let message = error_in(&dir, &["run", "app"]);
    assert!(message.contains("base_value"), "{message}");
    write(
        dir.path().join("base/hilen.toml"),
        "[package]\nname = 'base'\n[dependencies]\ngeo = { path = '../geo' }\n",
    )
    .unwrap();
    let cycle = error_in(&dir, &["run", "app"]);
    assert!(cycle.contains("cycle") || cycle.contains("itself"), "{cycle}");
}

#[test]
#[ignore = "set HILEN_TEST_COMPILER to the standalone compiler"]
fn two_prebuilt_libraries_keep_their_own_symbols_and_layouts() {
    let dir = folder(&[
        ("a/hilen.toml", "[package]\nname = 'a'\n"),
        ("a/export.hl", "Point\nanswer\n"),
        (
            "a/library.hl",
            "Point { x: I64 y: I64 }\nhelper I64 = a + 1\nanswer(p: Point) -> I64 = helper(p.x) + p.y\n",
        ),
        ("b/hilen.toml", "[package]\nname = 'b'\n"),
        ("b/export.hl", "Point\nanswer\n"),
        (
            "b/library.hl",
            "Point { name: Text }\nhelper Text = a + \"!\"\nanswer(p: Point) -> Text = helper(p.name)\n",
        ),
        (
            "app/hilen.toml",
            "[package]\nname = 'app'\n[dependencies]\na = { lib = '../a/a.hllib' }\nb = { lib = '../b/b.hllib' }\n",
        ),
        (
            "app/main.hl",
            r#"Other { n: I64 }
main {
    print(a.answer(a.Point { x: 10 y: 30 }))
    print(b.answer(b.Point { name: "test" }))
}
"#,
        ),
    ]);
    for package in ["a", "b"] {
        let output = hilen(&dir, &[package]);
        assert!(output.status.success(), "{output:?}");
        for file in ["hilen.toml", "export.hl", "library.hl"] {
            remove_file(dir.path().join(package).join(file)).unwrap();
        }
    }
    assert_eq!(run_in(&dir, "app"), "41\ntest!\n");
    let archive = dir.path().join("b/b.hllib");
    let mut broken = read(&archive).unwrap();
    *broken.last_mut().unwrap() ^= 1;
    write(archive, broken).unwrap();
    assert!(error_in(&dir, &["run", "app"]).contains("checksum mismatch"));
}

#[test]
#[ignore = "set HILEN_TEST_COMPILER to the standalone compiler"]
fn direct_launch_uses_the_most_recent_build_and_preserves_unmanaged_files() {
    let dir = folder(&[("main.hl", "main {}\n"), ("target/main", "unmanaged")]);
    let target = dir.path().join("target/main");
    assert!(error_in(&dir, &["main.hl"]).contains("refusing to replace"));
    assert_eq!(read(&target).unwrap(), b"unmanaged");
    remove_file(&target).unwrap();
    for value in [1, 23, 456, 1, 456] {
        write(
            dir.path().join("main.hl"),
            format!("main {{ print({value}) }}\n"),
        )
        .unwrap();
        let built = hilen(&dir, &["main.hl"]);
        assert!(built.status.success(), "{built:?}");
        let output = Command::new(&target).output().unwrap();
        assert!(output.status.success(), "{output:?}");
        assert_eq!(output.stdout, format!("{value}\n").as_bytes());
    }
}

#[test]
fn binary_imports_require_matching_siblings() {
    let manifest = "[package]\nname = 'app'\n[dependencies]\ngeo = { lib = '../geo/geo.hllib' }\n";
    let dir = folder(&[
        ("base/hilen.toml", "[package]\nname = 'base'\n"),
        ("base/export.hl", "value\n"),
        ("base/lib.hl", "value -> I64 = 20\n"),
        ("geo/hilen.toml", "[package]\nname = 'geo'\n[dependencies]\nbase = { path = '../base' }\n"),
        ("geo/export.hl", "answer\n"),
        ("geo/lib.hl", "answer -> I64 = base.value() + 2\n"),
        ("app/hilen.toml", manifest),
        ("app/main.hl", "main { print(geo.answer()) }\n"),
    ]);
    let build = hilen(&dir, &["geo"]);
    assert!(build.status.success(), "{build:?}");
    remove_file(dir.path().join("geo/lib.hl")).unwrap();
    let missing = error_in(&dir, &["run", "app"]);
    assert!(missing.contains("uses the library `base`"), "{missing}");
    let path = dir.path().join("app/hilen.toml");
    write(&path, format!("{manifest}base = {{ path = '../base' }}\n")).unwrap();
    assert_eq!(run_in(&dir, "app"), "22\n");
    let source = dir.path().join("base/lib.hl");
    let build = hilen(&dir, &["base"]);
    assert!(build.status.success(), "{build:?}");
    write(&path, format!("{manifest}base = {{ lib = '../base/base.hllib' }}\n")).unwrap();
    remove_file(&source).unwrap();
    assert_eq!(run_in(&dir, "app"), "22\n");
    write(&source, "value -> I64 = 40\n").unwrap();
    let build = hilen(&dir, &["base"]);
    assert!(build.status.success(), "{build:?}");
    let changed = error_in(&dir, &["run", "app"]);
    assert!(changed.contains("built with another `base`"), "{changed}");
}

#[test]
#[ignore = "set HILEN_TEST_COMPILER to the standalone compiler"]
fn simultaneous_builds_publish_one_executable() {
    use std::thread::scope;

    let dir = folder(&[("main.hl", "main { print(42) }\n")]);
    scope(|scope| {
        let jobs: Vec<_> = (0..4).map(|_| scope.spawn(|| hilen(&dir, &["run", "main.hl"]))).collect();
        for job in jobs {
            let output = job.join().unwrap();
            assert!(output.status.success(), "{output:?}");
            assert_eq!(output.stdout, b"42\n");
        }
    });
    let output = Command::new(dir.path().join("target/main")).output().unwrap();
    assert_eq!(output.stdout, b"42\n");
}

#[cfg(unix)]
#[test]
#[ignore = "set HILEN_TEST_COMPILER to the standalone compiler"]
fn cache_tracks_headers_and_compiler_selection() {
    use std::{env::var, fs::{Permissions, set_permissions}, os::unix::fs::PermissionsExt};

    let dir = folder(&[
        ("main.hl", "import C <sample.h> {\n    sample -> I32\n}\nmain { print(sample) }\n"),
        ("sample.h", "#include \"value.h\"\nstatic inline int sample(void) { return VALUE; }\n"),
        ("value.h", "#define VALUE 11\n"),
        ("bin/cc", "#!/bin/sh\nexec /usr/bin/cc -DOTHER=1 \"$@\"\n"),
    ]);
    let root = dir.path();
    let cc = root.join("bin/cc");
    set_permissions(cc, Permissions::from_mode(0o755)).unwrap();
    let run = |path: &str, value: &[u8], reused: bool| {
        let output = Command::new(super::compiler_path())
            .args(["run", "main.hl"])
            .current_dir(root)
            .env("XDG_CACHE_HOME", root.join(".cache"))
            .env("CPATH", root)
            .env("PATH", path)
            .output()
            .unwrap();
        assert!(output.status.success(), "{output:?}");
        assert_eq!(output.stdout, value);
        assert_eq!(output.stderr.starts_with(b"no change"), reused, "{output:?}");
    };
    let path = var("PATH").unwrap();
    run(&path, b"11\n", false);
    run(&path, b"11\n", true);
    write(root.join("value.h"), "#define VALUE 22\n").unwrap();
    run(&path, b"22\n", false);
    let wrapped = format!("{}:{path}", root.join("bin").display());
    run(&wrapped, b"22\n", false);
    run(&wrapped, b"22\n", true);
}

#[test]
fn binary_library_keeps_external_link_requirements() {
    let dir = folder(&[
        ("db/hilen.toml", "[package]\nname = 'db'\n"),
        ("db/export.hl", "recent\n"),
        ("db/lib.hl", "import C \"sqlite3\" <sqlite3.h> {\n    sqlite3_libversion_number -> I32\n}\nrecent -> Bool = sqlite3_libversion_number > 3000000\n"),
        ("app/hilen.toml", "[package]\nname = 'app'\n[dependencies]\ndb = { lib = '../db/db.hllib' }\n"),
        ("app/main.hl", "main { print(db.recent()) }\n"),
    ]);
    let build = hilen(&dir, &["db"]);
    assert!(build.status.success(), "{build:?}");
    remove_file(dir.path().join("db/lib.hl")).unwrap();
    assert_eq!(run_in(&dir, "app"), "true\n");
}

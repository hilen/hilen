use std::{env::var_os, fs::read_to_string};

use tempfile::TempDir;

use super::{error_in, folder, run_in};

fn driver_error(dir: &TempDir, words: &[&str]) -> String {
    assert!(var_os("HILEN_TEST_COMPILER").is_some());
    error_in(dir, words)
}

#[cfg(unix)]
#[test]
#[ignore = "set HILEN_TEST_COMPILER to the standalone compiler"]
fn the_runtime_travels_with_the_compiler() {
    use std::{
        env::split_paths,
        fs::{copy, create_dir, read_dir},
        os::unix::fs::symlink,
        process::Command,
    };

    use super::compiler_path;

    assert!(var_os("HILEN_TEST_COMPILER").is_some());
    let source = r#"main {
    make_folder("data")?
    path = join_path("data", "sample.txt")
    write_file(path, "hello\n")?
    items = read_folder("data")?
    print(items[0])
    contents = read_file(path)?
    print(contents == "hello\n")
    print(run_with("cat", ["sample.txt"], "data", [:])?)
    print(env("HILEN_SAMPLE")?)
    print(args.count)
    remove_file(path)?
    remove_folder("data")?
}
"#;
    let dir = folder(&[("main.hl", source)]);
    let compiler = dir.path().join("standalone");
    copy(compiler_path(), &compiler).unwrap();
    let tools = dir.path().join("tools");
    create_dir(&tools).unwrap();
    for tool in ["cc", "as", "ld", "cat"] {
        let path = split_paths(&var_os("PATH").unwrap())
            .map(|folder| folder.join(tool))
            .find(|path| path.is_file())
            .unwrap_or_else(|| panic!("missing {tool}"));
        symlink(path, tools.join(tool)).unwrap();
    }
    let cache = dir.path().join("cache");
    let output = Command::new(compiler)
        .args(["run", "main.hl"])
        .current_dir(dir.path())
        .env("XDG_CACHE_HOME", &cache)
        .env("PATH", tools)
        .env("HILEN_SAMPLE", "example")
        .output()
        .unwrap();
    assert!(output.status.success(), "{output:?}");
    assert_eq!(output.stdout, b"sample.txt\ntrue\nhello\n0\nexample\n0\n");
    assert!(!dir.path().join("data").exists());
    let generated = dir.path().join("target/.c/main");
    let builds: Vec<_> = read_dir(&generated)
        .unwrap()
        .map(Result::unwrap)
        .filter(|entry| entry.file_type().unwrap().is_dir())
        .collect();
    assert_eq!(builds.len(), 1);
    let headers = generated.join("std");
    assert!(headers.is_symlink());
    assert_eq!(headers.canonicalize().unwrap(), builds[0].path().join("std").canonicalize().unwrap());
    assert!(headers.join("std.h").is_file());
}

#[test]
#[ignore = "set HILEN_TEST_COMPILER to the standalone compiler"]
fn reader_helpers_load_without_the_decoders() {
    assert!(var_os("HILEN_TEST_COMPILER").is_some());
    let dir = folder(&[(
        "main.hl",
        "main { print(toml_bare('-'))\n print(json_blank(' '))\n print(json_plain('\"')) }\n",
    )]);
    assert_eq!(run_in(&dir, "main.hl"), "true\ntrue\nfalse\n");
}

#[test]
#[ignore = "set HILEN_TEST_COMPILER to the standalone compiler"]
fn private_library_functions_stay_private() {
    for call in ["geo.hidden(1)", "hidden(1)"] {
        let dir = folder(&[
            ("geo/hilen.toml", "[package]\nname = \"geo\"\n"),
            ("geo/export.hl", "visible\n"),
            (
                "geo/calc.hl",
                "hidden(x: I64) -> I64 = x + 1\nvisible(x: I64) -> I64 = hidden(x)\n",
            ),
            (
                "app/hilen.toml",
                "[package]\nname = \"app\"\n[dependencies]\ngeo = { path = \"../geo\" }\n",
            ),
            ("app/main.hl", &format!("main {{ print({call}) }}\n")),
        ]);
        let message = driver_error(&dir, &["run", "app/main.hl"]);
        assert!(message.starts_with("app/main.hl:1:"), "{message}");
        let expected = if call.starts_with("geo.") {
            "the library `geo` has no function `hidden`"
        } else {
            "unknown function `hidden`"
        };
        assert!(message.ends_with(expected), "{message}");
    }
}

#[test]
#[ignore = "set HILEN_TEST_COMPILER to the standalone compiler"]
fn a_project_folder_needs_a_manifest() {
    let dir = folder(&[("app/main.hl", "main {}\n")]);
    assert_eq!(
        driver_error(&dir, &["run", "app"]),
        "app: missing hilen.toml"
    );
}

#[test]
#[ignore = "set HILEN_TEST_COMPILER to the standalone compiler"]
fn malformed_manifests_point_to_the_field() {
    let dependencies = "[package]\nname = 'app'\n[dependencies]\n";
    for (source, problem) in [
        (
            " typo = true\n[package]\nname = 'app'".to_owned(),
            "1:2: unsupported project key typo",
        ),
        (
            "[package]\nname = 'app'\n  \"odd\\\"key\" = true".to_owned(),
            "3:3: unknown package key odd\"key",
        ),
        (
            format!("{dependencies}geo = {{ extra = true, path = '../geo' }}"),
            "4:9: unknown dependency key extra",
        ),
        (
            format!("{dependencies}geo = {{ path = false }}"),
            "4:16: expected text for path",
        ),
        (
            format!("{dependencies}geo = {{ path = '' }}"),
            "4:16: empty path for geo",
        ),
    ] {
        let dir = folder(&[("app/hilen.toml", &source), ("app/main.hl", "main {}\n")]);
        assert_eq!(
            driver_error(&dir, &["run", "app"]),
            format!("app/hilen.toml:{problem}")
        );
    }
}

#[test]
#[ignore = "set HILEN_TEST_COMPILER to the standalone compiler"]
fn existing_output_is_preserved() {
    let dir = folder(&[("main.hl", "main {}\n"), ("out/program.h", "keep")]);
    assert_eq!(
        driver_error(&dir, &["main.hl", "out"]),
        "out: output folder must be empty"
    );
    let out = dir.path().join("out");
    assert_eq!(read_to_string(out.join("program.h")).unwrap(), "keep");
    assert!(!out.join("program.c").exists());
    assert!(!out.join("program").exists());
}

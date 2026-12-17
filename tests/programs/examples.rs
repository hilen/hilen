use std::{
    env::consts::OS,
    fs::{File, copy, read_dir, write},
    path::Path,
    process::Command,
    time::UNIX_EPOCH,
};

use tempfile::tempdir;

use super::compiler_path;

fn run_words<'a>(path: &str, file: &'a str) -> Vec<&'a str> {
    let mut words = vec!["run", file];
    match path {
        "system/cli.hl" => words.extend(["--", "demo", "-r", "src"]),
        "system/subcommands.hl" => words.extend(["--", "flash", "disk2"]),
        _ => {}
    }
    words
}

const EXAMPLES: &[(&str, &str)] = &[
    ("basics/closures.hl", "11\n20\n"),
    (
        "basics/conditions/early_return.hl",
        "Ok(13)\nErr(\"Age cannot be negative\")\n",
    ),
    ("basics/conditions/guard.hl", "0\n"),
    ("basics/conditions/if.hl", "Pass\n"),
    ("basics/conditions/logic.hl", "true\n"),
    ("basics/constants.hl", "120\n"),
    ("basics/containers/array.hl", "7\nfalse\n[1 2 3 4 5 6 7]\n"),
    (
        "basics/containers/dictionary.hl",
        "10\n3\n[\"Anna\": 12 \"Sam\": 9 \"Peter\": 8]\n",
    ),
    (
        "basics/containers/iteration.hl",
        "pear\nplum\npear 2\nplum 3\n",
    ),
    (
        "basics/containers/operations.hl",
        "[9 1 16 4]\n[3 4]\n10\n[1 2 3 4]\n",
    ),
    ("basics/enums/option.hl", "Some(0.5)\nNone\n0.2\n"),
    (
        "basics/enums/result.hl",
        "Ok(0.5)\nErr(\"Division by zero\")\n0.2\n",
    ),
    ("basics/enums/simple.hl", "Winter\nWinter\n"),
    ("basics/enums/valued.hl", "Helloo\n"),
    ("basics/function_types.hl", "16\n"),
    ("basics/functions.hl", "No params\n8\nHellooy\n"),
    ("basics/hello.hl", "hello world\n"),
    (
        "basics/inheritance.hl",
        "Animal { name: \"A\" legs: 7 }\nRex walks on 4 legs\nMax the Beagle barks\nMax chases the ball\n",
    ),
    (
        "basics/json.hl",
        "{\"x\":1,\"y\":-2}\nPoint { x: 1 y: -2 }\n{\n  \"x\": 1,\n  \"y\": -2\n}\n",
    ),
    ("basics/loops.hl", "1\n2\n3\n4\n5\n4\n3\n2\n1\n1\n2\n4\n5\n"),
    ("basics/methods.hl", "Point: 1 - 2\n2.23606797749979\n"),
    ("basics/numbers/complex.hl", "5\nC { r: 3 i: -4 }\n"),
    ("basics/numbers/conversions.hl", "2\n2.5\n2\n"),
    ("basics/numbers/random.hl", "true\n"),
    ("basics/ranges.hl", "1\n2\n1\n2\n3\n"),
    ("basics/recursion.hl", "120\n"),
    ("basics/structs/operators.hl", "Point { x: 2 y: 4 }\n"),
    ("basics/structs/reflection.hl", "name Text\nage I64\n"),
    ("basics/structs/static.hl", "Point { x: 0 y: 0 }\n"),
    ("basics/templates/enum.hl", "Full(7)\nFull(\"pear\")\n"),
    ("basics/templates/functions.hl", "10\n10.8\n4\n"),
    ("basics/templates/struct.hl", "20\n55\nHello templates\n"),
    (
        "basics/text/concat.hl",
        "Message: Hello world! alalal is 19 characters length\n",
    ),
    ("basics/text/methods.hl", "Hello\nHello\nHellokokoko\n"),
    (
        "basics/text/multiline.hl",
        "{\n    \"name\": \"Rex\",\n    \"age\": 3\n}\n",
    ),
    ("basics/variables.hl", "Peter is 10 years old\n"),
    ("libraries/main.hl", "hello from gm\n"),
    (
        "memory/clone_drop.hl",
        "clone hello\nhello\ndrop hello\ndrop hello\n",
    ),
    ("memory/heap_weak.hl", "2\n"),
    ("memory/move_borrow.hl", "[1 2]\n[1 2]\n"),
    ("network/async_tcp.hl", "pong\n"),
    ("network/tcp.hl", "received hello\n"),
    ("projects/import_c.hl", "5\n"),
    ("projects/multiple_files/main.hl", "12\n"),
    ("projects/testing.hl", "9\n"),
    ("system/arguments.hl", "[]\n"),
    ("system/environment.hl", "Hello, Sam\n"),
    ("system/files.hl", "true\nhello\n"),
    ("system/input.hl", "Hello, Guest\n"),
    ("system/sqlite.hl", "[[Some(\"PEAR\")]]\n"),
    (
        "system/time.hl",
        "1970-01-01 00:00:00\n1970-01-01 01:00:00\n",
    ),
    (
        "threads/async.hl",
        "before await\ngreet started\nHello, Sam\n",
    ),
    ("threads/atomic.hl", "2000000\ntrue\n"),
    ("threads/channel.hl", "Hello from main\nclosed\n"),
    ("threads/detach.hl", "Hello after start returned\n"),
    ("threads/join.hl", "333833500\n"),
    ("threads/mutex.hl", "done\nHello!!\n"),
    ("threads/spawn.hl", "25\n"),
    ("threads/thread.hl", "49\ntrue\n"),
];

/// The programs under `folder`, as paths from `root` on. A folder with a
/// project file and no `main.hl` holds a library, which is no program.
fn programs(root: &Path, folder: &Path, found: &mut Vec<String>) {
    let project = folder.join("hilen.toml").is_file();
    for entry in read_dir(folder).unwrap() {
        let path = entry.unwrap().path();
        if path.is_dir() {
            programs(root, &path, found);
        } else if path.extension().is_some_and(|ending| ending == "hl")
            && (!project || path.ends_with("main.hl"))
        {
            let from_root = path.strip_prefix(root).unwrap();
            // network::https_example runs the server with a certificate and a client.
            if from_root == Path::new("network/https/main.hl") {
                continue;
            }
            found.push(from_root.to_string_lossy().into_owned());
        }
    }
}

/// Every example runs and prints what it shows.
#[test]
fn every_example_runs() {
    let root = Path::new(env!("CARGO_MANIFEST_DIR")).join("examples");
    // What the compiler keeps goes into a folder of the test, and so do
    // the files an example makes.
    let kept = tempdir().unwrap();
    write(kept.path().join("notes.txt"), "hello").unwrap();
    let hilen = |words: &[&str]| {
        let output = Command::new(compiler_path())
            .args(words)
            .current_dir(kept.path())
            .env("XDG_CACHE_HOME", kept.path())
            .env("HILEN_NAME", "Sam")
            .env("HOME", kept.path().canonicalize().unwrap())
            .output()
            .unwrap();
        assert!(
            output.status.success(),
            "{}",
            String::from_utf8_lossy(&output.stderr)
        );
        String::from_utf8(output.stdout).unwrap()
    };
    let folder = kept.path().canonicalize().unwrap();
    let folder = folder.display();
    let host = Command::new("uname").arg("-n").output().unwrap();
    assert!(host.status.success());
    let host = String::from_utf8(host.stdout).unwrap();
    let system = if cfg!(target_os = "macos") {
        "macos"
    } else {
        OS
    };
    let scripts = [
        (
            "system/cli.hl",
            "Args { repo: \"demo\" recursive: true depth: 10 paths: [\"src\"] }\n".to_string(),
        ),
        ("system/host.hl", format!("{system}\n{host}{folder}\n")),
        (
            "system/paths.hl",
            format!("notes.txt\n{folder}\ntxt\n{folder}\n1970-01-01 00:00:00\nfalse\n"),
        ),
        (
            "system/process.hl",
            format!("Hello from Hilen\n0\n{folder}\n0\n"),
        ),
        ("system/subcommands.hl", "Flash disk2\n".to_string()),
    ];
    let mut found = Vec::new();
    programs(&root, &root, &mut found);
    found.sort();
    let mut listed: Vec<&str> = EXAMPLES.iter().map(|(path, _)| *path).collect();
    listed.extend(scripts.iter().map(|(path, _)| *path));
    listed.sort_unstable();
    assert_eq!(found, listed);
    for &(path, prints) in EXAMPLES {
        let file = root.join(path);
        assert_eq!(hilen(&["run", file.to_str().unwrap()]), prints, "{path}");
    }
    for (path, expected) in scripts {
        let file = root.join(path);
        File::open(kept.path())
            .unwrap()
            .set_modified(UNIX_EPOCH)
            .unwrap();
        assert_eq!(
            hilen(&run_words(path, file.to_str().unwrap())),
            expected,
            "{path}"
        );
    }
    // The library of the example gives its export.
    let library = root.join("libraries").join("gm");
    let export = hilen(&["export", library.to_str().unwrap()]);
    assert!(
        export.contains("hello -> Text = \"hello from gm\"\n"),
        "{export}"
    );
}

#[test]
fn every_example_runs_the_same_in_explicit_code() {
    let root = Path::new(env!("CARGO_MANIFEST_DIR")).join("examples");
    let kept = tempdir().unwrap();
    let hilen = |words: &[&str]| {
        Command::new(compiler_path())
            .args(words)
            .current_dir(kept.path())
            .env("XDG_CACHE_HOME", kept.path())
            .output()
            .unwrap()
    };
    let mut found = Vec::new();
    programs(&root, &root, &mut found);
    found.sort();
    let mut wrong = Vec::new();
    for path in found.iter().filter(|path| !path.starts_with("libraries")) {
        let file = root.join(path);
        let file = file.to_str().unwrap();
        let implicit = hilen(&run_words(path, file));
        assert!(implicit.status.success(), "{path}: {implicit:?}");
        let written = hilen(&["explicit", file]);
        if !written.status.success() {
            wrong.push(format!(
                "{path}: {}",
                String::from_utf8_lossy(&written.stderr)
            ));
            continue;
        }
        let text = String::from_utf8(written.stdout).unwrap();
        let project = tempdir().unwrap();
        let folder = Path::new(file).parent().unwrap();
        let manifest = folder.join("hilen.toml");
        if manifest.is_file() {
            copy(manifest, project.path().join("hilen.toml")).unwrap();
            for entry in read_dir(folder).unwrap() {
                let source = entry.unwrap().path();
                if source.extension().is_some_and(|ext| ext == "hl") && source != Path::new(file) {
                    let other = hilen(&["explicit", source.to_str().unwrap()]);
                    assert!(
                        other.status.success(),
                        "{}",
                        String::from_utf8_lossy(&other.stderr)
                    );
                    write(
                        project.path().join(source.file_name().unwrap()),
                        other.stdout,
                    )
                    .unwrap();
                }
            }
        }
        let main = project.path().join(Path::new(file).file_name().unwrap());
        write(&main, &text).unwrap();
        let explicit = hilen(&run_words(path, main.to_str().unwrap()));
        if explicit.stdout != implicit.stdout || !explicit.status.success() {
            wrong.push(format!(
                "{path}:\n{}\n{text}",
                String::from_utf8_lossy(&explicit.stderr)
            ));
        }
    }
    assert!(
        wrong.is_empty(),
        "{} of {}:\n{}",
        wrong.len(),
        found.len(),
        wrong.join("\n")
    );
}

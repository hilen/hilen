use std::{
    env::consts::OS,
    fs::{File, copy, read_dir, write},
    path::Path,
    process::Command,
    time::UNIX_EPOCH,
};

use tempfile::tempdir;

fn run_words<'a>(path: &str, file: &'a str) -> Vec<&'a str> {
    let mut words = vec!["run", file];
    match path {
        "system/cli.math" => words.extend(["--", "demo", "-r", "src"]),
        "system/subcommands.math" => words.extend(["--", "flash", "disk2"]),
        _ => {}
    }
    words
}

const EXAMPLES: &[(&str, &str)] = &[
    ("basics/closures.math", "11\n20\n"),
    (
        "basics/conditions/early_return.math",
        "Ok(13)\nErr(\"Age cannot be negative\")\n",
    ),
    ("basics/conditions/guard.math", "0\n"),
    ("basics/conditions/if.math", "Pass\n"),
    ("basics/conditions/logic.math", "true\n"),
    ("basics/constants.math", "120\n"),
    (
        "basics/containers/array.math",
        "7\nfalse\n[1 2 3 4 5 6 7]\n",
    ),
    (
        "basics/containers/dictionary.math",
        "10\n3\n[\"Anna\": 12 \"Sam\": 9 \"Peter\": 8]\n",
    ),
    (
        "basics/containers/iteration.math",
        "pear\nplum\npear 2\nplum 3\n",
    ),
    (
        "basics/containers/operations.math",
        "[9 1 16 4]\n[3 4]\n10\n[1 2 3 4]\n",
    ),
    ("basics/enums/option.math", "Some(0.5)\nNone\n0.2\n"),
    (
        "basics/enums/result.math",
        "Ok(0.5)\nErr(\"Division by zero\")\n0.2\n",
    ),
    ("basics/enums/simple.math", "Winter\nWinter\n"),
    ("basics/enums/valued.math", "Helloo\n"),
    ("basics/function_types.math", "16\n"),
    ("basics/functions.math", "No params\n8\nHellooy\n"),
    ("basics/hello.math", "hello world\n"),
    (
        "basics/inheritance.math",
        "Animal { name: \"A\" legs: 7 }\nRex walks on 4 legs\nMax the Beagle barks\nMax chases the ball\n",
    ),
    (
        "basics/json.math",
        "{\"x\":1,\"y\":-2}\nPoint { x: 1 y: -2 }\n{\n  \"x\": 1,\n  \"y\": -2\n}\n",
    ),
    (
        "basics/loops.math",
        "1\n2\n3\n4\n5\n4\n3\n2\n1\n1\n2\n4\n5\n",
    ),
    ("basics/methods.math", "Point: 1 - 2\n2.23606797749979\n"),
    ("basics/numbers/complex.math", "5\nC { r: 3 i: -4 }\n"),
    ("basics/numbers/conversions.math", "2\n2.5\n2\n"),
    ("basics/numbers/random.math", "true\n"),
    ("basics/ranges.math", "1\n2\n1\n2\n3\n"),
    ("basics/recursion.math", "120\n"),
    ("basics/structs/operators.math", "Point { x: 2 y: 4 }\n"),
    ("basics/structs/reflection.math", "name Text\nage Z\n"),
    ("basics/structs/static.math", "Point { x: 0 y: 0 }\n"),
    ("basics/templates/enum.math", "Full(7)\nFull(\"pear\")\n"),
    ("basics/templates/functions.math", "10\n10.8\n4\n"),
    ("basics/templates/struct.math", "20\n55\nHello templates\n"),
    (
        "basics/text/concat.math",
        "Message: Hello world! alalal is 19 characters length\n",
    ),
    ("basics/text/methods.math", "Hello\nHello\nHellokokoko\n"),
    (
        "basics/text/multiline.math",
        "{\n    \"name\": \"Rex\",\n    \"age\": 3\n}\n",
    ),
    ("basics/variables.math", "Peter is 10 years old\n"),
    ("libraries/main.math", "hello from gm\n"),
    (
        "memory/clone_drop.math",
        "clone hello\nhello\ndrop hello\ndrop hello\n",
    ),
    ("memory/heap_weak.math", "2\n"),
    ("memory/move_borrow.math", "[1 2]\n[1 2]\n"),
    ("projects/import_c.math", "5\n"),
    ("projects/multiple_files/main.math", "12\n"),
    ("projects/testing.math", "9\n"),
    ("system/arguments.math", "[]\n"),
    ("system/environment.math", "Hello, Sam\n"),
    ("system/files.math", "true\nhello\n"),
    ("system/input.math", "Hello, Guest\n"),
    ("system/sqlite.math", "[[Some(\"PEAR\")]]\n"),
    (
        "system/time.math",
        "1970-01-01 00:00:00\n1970-01-01 01:00:00\n",
    ),
    ("threads/atomic.math", "2000000\ntrue\n"),
    ("threads/channel.math", "Hello from main\nclosed\n"),
    ("threads/mutex.math", "done\nHello!!\n"),
    ("threads/thread.math", "49\ntrue\n"),
];

/// The programs under `folder`, as paths from `root` on. A folder with a
/// project file and no `main.math` holds a library, which is no program.
fn programs(root: &Path, folder: &Path, found: &mut Vec<String>) {
    let project = folder.join("math.toml").is_file();
    for entry in read_dir(folder).unwrap() {
        let path = entry.unwrap().path();
        if path.is_dir() {
            programs(root, &path, found);
        } else if path.extension().is_some_and(|ending| ending == "math")
            && (!project || path.ends_with("main.math"))
        {
            let from_root = path.strip_prefix(root).unwrap();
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
    let math = |words: &[&str]| {
        let output = Command::new(env!("CARGO_BIN_EXE_math"))
            .args(words)
            .current_dir(kept.path())
            .env("XDG_CACHE_HOME", kept.path())
            .env("MATH_NAME", "Sam")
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
            "system/cli.math",
            "Args { repo: \"demo\" recursive: true depth: 10 paths: [\"src\"] }\n".to_string(),
        ),
        ("system/host.math", format!("{system}\n{host}{folder}\n")),
        (
            "system/paths.math",
            format!("notes.txt\n{folder}\ntxt\n{folder}\n1970-01-01 00:00:00\nfalse\n"),
        ),
        (
            "system/process.math",
            format!("Hello from Math\n0\n{folder}\n0\n"),
        ),
        ("system/subcommands.math", "Flash disk2\n".to_string()),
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
        assert_eq!(math(&["run", file.to_str().unwrap()]), prints, "{path}");
    }
    for (path, expected) in scripts {
        let file = root.join(path);
        File::open(kept.path())
            .unwrap()
            .set_modified(UNIX_EPOCH)
            .unwrap();
        assert_eq!(
            math(&run_words(path, file.to_str().unwrap())),
            expected,
            "{path}"
        );
    }
    // The library of the example gives its export.
    let library = root.join("libraries").join("gm");
    let export = math(&["export", library.to_str().unwrap()]);
    assert!(
        export.contains("hello -> Text = \"hello from gm\"\n"),
        "{export}"
    );
}

#[test]
fn every_example_runs_the_same_in_explicit_code() {
    let root = Path::new(env!("CARGO_MANIFEST_DIR")).join("examples");
    let kept = tempdir().unwrap();
    let math = |words: &[&str]| {
        Command::new(env!("CARGO_BIN_EXE_math"))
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
        let implicit = math(&run_words(path, file));
        assert!(implicit.status.success(), "{path}: {implicit:?}");
        let written = math(&["explicit", file]);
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
        let manifest = folder.join("math.toml");
        if manifest.is_file() {
            copy(manifest, project.path().join("math.toml")).unwrap();
            for entry in read_dir(folder).unwrap() {
                let source = entry.unwrap().path();
                if source.extension().is_some_and(|ext| ext == "math") && source != Path::new(file)
                {
                    let other = math(&["explicit", source.to_str().unwrap()]);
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
        let explicit = math(&run_words(path, main.to_str().unwrap()));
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

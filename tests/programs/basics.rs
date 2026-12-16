use std::{
    fs::{read_dir, write},
    path::Path,
    process::Command,
};

use tempfile::tempdir;

use super::{error, folder, run, run_in, values};

/// A formula, and a number with more digits than a real holds.
const FORMULA: &str = r"f R = a^2 + 3*a

main {
    print(f(4) / 2)
    print(5344535435783465346875643584368954369853469854365983476534987564398756)
}
";

/// What `FORMULA` prints.
const FORMULA_PRINTS: &str = "14\n5.344535435783466e+69\n";

/// What each example prints, by its path in the folder `examples`. A person
/// writes the examples. `libraries` is a project that uses the library `gm`.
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
pub(super) fn programs(root: &Path, folder: &Path, found: &mut Vec<String>) {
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
            .output()
            .unwrap();
        assert!(
            output.status.success(),
            "{}",
            String::from_utf8_lossy(&output.stderr)
        );
        String::from_utf8(output.stdout).unwrap()
    };
    // A new example needs what it prints in the list.
    let mut found = Vec::new();
    programs(&root, &root, &mut found);
    found.sort();
    let listed: Vec<&str> = EXAMPLES.iter().map(|(path, _)| *path).collect();
    assert_eq!(found, listed);
    for &(path, prints) in EXAMPLES {
        let file = root.join(path);
        assert_eq!(math(&["run", file.to_str().unwrap()]), prints, "{path}");
    }
    // The library of the example gives its export.
    let library = root.join("libraries").join("gm");
    let export = math(&["export", library.to_str().unwrap()]);
    assert!(
        export.contains("hello -> Text = \"hello from gm\"\n"),
        "{export}"
    );
}

/// A program in `target` has the name of its file, and the kept machine
/// code of its functions is in a folder there. A file named like that
/// folder builds and runs, also a second time, from the kept code.
#[test]
fn a_file_named_functions_runs() {
    let dir = folder(&[("functions.math", "main {\n    print(1)\n}\n")]);
    assert_eq!(run_in(&dir, "functions.math"), "1\n");
    assert_eq!(run_in(&dir, "functions.math"), "1\n");
}

#[test]
fn run_builds_the_program_and_starts_it() {
    let dir = tempdir().unwrap();
    let file = dir.path().join("main.math");
    write(&file, FORMULA).unwrap();
    let output = Command::new(env!("CARGO_BIN_EXE_math"))
        .arg("run")
        .arg(&file)
        .output()
        .unwrap();
    assert!(
        output.status.success(),
        "{}",
        String::from_utf8_lossy(&output.stderr)
    );
    assert_eq!(String::from_utf8(output.stdout).unwrap(), FORMULA_PRINTS);
    // The program is built in a temp folder, not next to the source.
    assert!(!dir.path().join("main").exists());
    // When the program has ended, 1 line of stderr says how long the
    // build took and how long the program ran.
    let told = String::from_utf8(output.stderr).unwrap();
    let times = told.strip_prefix("built in ").unwrap();
    let (built, ran) = times.split_once(", ran in ").unwrap();
    let is_time = |text: &str| {
        let (number, unit) = text.split_once(' ').unwrap();
        number.parse::<f64>().is_ok() && (unit == "ms" || unit == "s")
    };
    assert!(is_time(built), "{told}");
    assert!(is_time(ran.strip_suffix('\n').unwrap()), "{told}");
}

#[test]
fn run_of_a_source_with_a_mistake_starts_nothing() {
    let dir = tempdir().unwrap();
    let file = dir.path().join("main.math");
    write(&file, "f R {\n    a\n}\n").unwrap();
    let output = Command::new(env!("CARGO_BIN_EXE_math"))
        .arg("run")
        .arg(&file)
        .output()
        .unwrap();
    assert_eq!(output.status.code(), Some(1));
    assert!(output.stdout.is_empty());
    let told = String::from_utf8(output.stderr).unwrap();
    assert!(
        told.ends_with("main.math: no `main` function, a program starts in `main { }`\n"),
        "{told}"
    );
}

#[test]
fn a_formula_calls_another_function() {
    assert_eq!(run(FORMULA), FORMULA_PRINTS);
}

#[test]
fn functions_take_several_values() {
    let source = r"area(width: R, height: R) {
    width * height
}

double R = 2 * a

main {
    print(double(area(3, 4)))
    print(area(1.5, 2))
}
";
    assert_eq!(run(source), "24\n3\n");
}

#[test]
fn operators_follow_the_order_of_math() {
    let found = values(&[
        "1 + 2 * 3",
        "(1 + 2) * 3",
        "7 - 2 - 1",
        "8 / 4 / 2",
        "-2^2",
        "2^3^2",
        "2.0^-1",
        "2^10",
    ]);
    assert_eq!(found, ["7", "9", "4", "1", "-4", "512", "0.5", "1024"]);
}

#[test]
fn numbers_print_in_their_shortest_form() {
    let found = values(&[
        "100",
        "1500",
        "-0.0",
        "0.0 * -1",
        "1.0 / 3",
        "0.1 + 0.2",
        "1e20",
        "1.5e-7",
        "1.0 / 0",
        "-1.0 / 0",
        "0.0 / 0 - 0.0 / 0",
    ]);
    assert_eq!(
        found,
        [
            "100",
            "1500",
            "0",
            "0",
            "0.3333333333333333",
            "0.30000000000000004",
            "1e+20",
            "1.5e-07",
            "inf",
            "-inf",
            "nan",
        ]
    );
}

#[test]
fn an_unknown_function_is_refused() {
    let source = r"main {
    print(g(1))
}
";
    assert_eq!(error(source), "main.math:2:11: unknown function `g`");
}

#[test]
fn an_unknown_name_is_refused() {
    let source = r"f R {
    y
}
";
    assert_eq!(error(source), "main.math:2:5: unknown name `y`");
}

#[test]
fn a_wrong_number_of_arguments_is_refused() {
    let source = r"f R {
    a
}

main {
    print(f(1, 2))
}
";
    assert_eq!(
        error(source),
        "main.math:6:11: wrong number of arguments for `f`: 1 needed, 2 given"
    );
}

#[test]
fn a_call_without_a_value_is_not_a_number() {
    let source = r"main {
    print(1 + print(1))
}
";
    assert_eq!(
        error(source),
        "main.math:2:15: this call gives no value, but a number is needed here"
    );
}

#[test]
fn a_call_without_a_value_cannot_be_printed() {
    let source = r"main {
    print(print(1))
}
";
    assert_eq!(
        error(source),
        "main.math:2:11: this call gives no value, but a value is needed here"
    );
}

#[test]
fn a_function_with_a_written_result_needs_a_value() {
    let source = r"f -> R {
}
";
    assert_eq!(
        error(source),
        "main.math:2:1: `f` must give a `R`, but its body ends without a value"
    );
}

#[test]
fn a_broken_formula_is_refused() {
    let source = r"main {
    print(1 +)
}
";
    assert_eq!(
        error(source),
        "main.math:2:14: expected a number, a name or `(`, found `)`"
    );
}

#[test]
fn a_program_needs_a_main() {
    let source = r"f {
}
";
    assert_eq!(
        error(source),
        "main.math: no `main` function, a program starts in `main { }`"
    );
}

#[test]
fn main_gives_no_value() {
    assert_eq!(
        error("main {\n    1 + 2\n}\n"),
        "main.math:2:7: `main` gives no value, end this line with `;`"
    );
    assert_eq!(
        error("main R {\n}\n"),
        "main.math:1:1: `main` takes no parameters"
    );
    assert_eq!(
        error("main -> R {\n    1\n}\n"),
        "main.math:1:1: `main` gives no value, remove `-> R`"
    );
}

/// A text in quotes stands only as the value of `print`. Math has no text
/// values.
#[test]
fn print_writes_a_text() {
    let source = r#"main {
    print("Ip V4")
    print("say \"hi\"\tand \\ go\nnext")
    print("")
}
"#;
    assert_eq!(run(source), "Ip V4\nsay \"hi\"\tand \\ go\nnext\n\n");
    assert_eq!(
        error("main {\n    print(\"abc\n}\n"),
        "main.math:2:11: this text has no `\"` at its end, a text ends on its line"
    );
    assert_eq!(
        error("main {\n    print(\"a\\q\")\n}\n"),
        "main.math:2:13: a text knows the escapes `\\\"`, `\\\\`, `\\{`, `\\n` and `\\t`"
    );
}

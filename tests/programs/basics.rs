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

/// What each example prints, by its path in the folder `examples`. Each
/// file is a program that shows 1 feature, and `libraries` is a project
/// that uses the library `geo`.
const EXAMPLES: [(&str, &str); 78] = [
    (
        "basics/constants.math",
        "3.141592653589793\n6.283185307179586\n0.25\n",
    ),
    (
        "basics/explicit.math",
        "5\nPoint { x: 4 y: 4 }\nV6\n21\nSome(2)\n",
    ),
    ("basics/function_values.math", "2.5\n12\n5\n13\nR -> R\n"),
    ("basics/functions.math", "8\n12\n120\n42\n1\n84\n"),
    (
        "basics/moves.math",
        "labas!\nlabas\n[\"jonas\" \"ona\"]\n[\"jonas\"]\nPoint { x: 1 y: 2 }\n1\njonas\n",
    ),
    (
        "basics/numbers.math",
        "7\n9\n3\n1024\n-2\n1000\n0.30000000000000004\n4\n2\n0\n",
    ),
    (
        "basics/parameters.math",
        "Point { x: 2 y: 2 }\nPoint { x: 1 y: 2 }\n[1 2 0]\n[1 2]\n",
    ),
    ("basics/variables.math", "11\n21\n"),
    (
        "c/import.math",
        "5\n65\n1.4142135\nNone\na copy\nOk(\"written by C\")\n",
    ),
    (
        "collections/array_methods.math",
        "[1 1 3 4 5]\n[5 1 4 1 3]\nSome(3)\nSome(5)\ntrue\nSome(1)\n[1 4 1]\n[9 1 16 1 25]\n[3 4 5]\n[5 4 3 1 1]\nSome(4)\ntrue\nfalse\n14\nSome(5)\n[9 1 4 1]\na-b-c\n",
    ),
    (
        "collections/arrays.math",
        "[2 3 5 7]\n2\n4\n[2 3 5 7 11 13]\n2\n41\n[[1 2] [0 1]]\ntrue\n",
    ),
    (
        "collections/dictionaries.math",
        "41\n3\ntrue\nfalse\n2\n[1: 11 3: 30]\n",
    ),
    ("collections/explicit_lists.math", "[2 3 5 7]\ntrue\n3\n0\n"),
    ("collections/keys.math", "3\ntrue\n"),
    (
        "collections/options.math",
        "Some(2)\nNone\n0\n1.5\nSome(5)\n",
    ),
    ("collections/room.math", "[10 20 30 40]\n[20 30 40]\n"),
    (
        "collections/some.math",
        "Some(5)\nSome(4)\nNone\n2\nNote { text: Some(\"hi\") }\nNote { text: None }\n",
    ),
    ("enums/enums.math", "V4\nV6\nStep(1 2)\nTurn(90)\nStop\n"),
    ("enums/explicit_match.math", "12\n7\n"),
    ("enums/match.math", "12\n2\n4\n1\n2\n"),
    (
        "flow/bools.math",
        "true\nfalse\nfalse\ntrue\ntrue\nfalse\ntrue\n",
    ),
    ("flow/guard.math", "8\n0\n4.5\njonas\nona\n"),
    ("flow/if.math", "-1\n0\n1\n40\n"),
    ("flow/loops.math", "17\n97\n"),
    (
        "flow/return.math",
        "Some(8)\nNone\n-1\n0\n1\nnobody is here\nlabas Vilnius\n",
    ),
    (
        "heap/heaps.math",
        "Heap<Point> { x: 3 y: 4 }\n5\n4\nHeap<Point> { x: 4 y: 0 }\n",
    ),
    (
        "heap/weak.math",
        "root/docs/notes\nWeak<Node>\ndocs\nNone\n",
    ),
    (
        "json/pretty.math",
        "{\n  \"from\": {\n    \"x\": 1,\n    \"y\": 2\n  },\n  \"to\": {\n    \"x\": 3,\n    \"y\": 4\n  }\n}\n",
    ),
    (
        "json/read.math",
        "Point { x: 1 y: 2 nick: None }\n[Point { x: 3 y: 4 nick: Some(\"far\") }]\nErr(\"y at 1:15: expected a number, found \\\"t\\\"\")\n",
    ),
    (
        "json/write.math",
        "{\"name\":\"web \\\"one\\\"\",\"ip\":\"V4\",\"ports\":[80,443],\"owner\":{\"firstName\":\"Ona\",\"age\":30}}\n[1.5,2]\n{\"a\":true}\n",
    ),
    (
        "libraries/main.math",
        "Point { x: 1 y: 2 }\n2.23606797749979\nPoint { x: 0 y: 0 }\nPoint { x: 1 y: 2 }\nRect(3 -4)\n-12\n-4\n",
    ),
    (
        "numbers/bits.math",
        "5\ntrue\nfalse\n1\n250\n1024\n-64\n255\ntrue\n",
    ),
    (
        "numbers/changes.math",
        "200000\n25\n2\n-2\n255\n0.33333334\n2.3333333333333335\n",
    ),
    (
        "numbers/division.math",
        "3\n1\n-3\n-1\n3.5\n1.5\n3.5\ntrue\nfalse\n",
    ),
    (
        "numbers/functions.math",
        "3\n2.5\n3\n2.5\n3\n3\n-2\n0\n1\n0\n1\n0\n1\n0\n3\n3\ntrue\ntrue\n",
    ),
    (
        "numbers/whole.math",
        "42\n255\n-128\n18446744073709551615\n340282366920938463463374607431768211455\n113427455640312821154458202477256070485\n43\n4611686018427387904\n",
    ),
    ("numbers/written.math", "3\n3.5\n0.5\n10\n6\n[1 2.5]\n"),
    (
        "reflection/builder.math",
        "None\nSome(Point { x: 3 y: 4 nick: None })\n",
    ),
    (
        "reflection/enums.math",
        "Step 1 2\nStop\n[\"Step\" \"Turn\" \"Stop\"]\nSome(Turn(90))\n",
    ),
    (
        "reflection/fields.math",
        "x = 1, y = 2, name = corner\n[\"x\" \"y\" \"name\"]\n2\n1\n",
    ),
    ("reflection/functions.math", "x = 1\ny = 2\n"),
    (
        "reflection/methods.math",
        "length takes 0\nscale takes 1\nPoint { x: 6 y: 8 }\n",
    ),
    (
        "reflection/types.math",
        "a Bool\na number of 8 bits\nan array of Z\nan optional Text\nthe struct Point\nR\nfalse\n",
    ),
    (
        "sqlite/database.math",
        "3\n[[Some(\"apple\") Some(\"3\")] [Some(\"pear\") Some(\"5\")] [Some(\"plum\") None]]\nErr(\"no such column: nope\")\nErr(\"the SQL has more `?` than the 1 values\")\nErr(\"NOT NULL constraint failed: fruit.name, in `insert into fruit (count) values ('7')`\")\n",
    ),
    ("system/args.math", "no arguments\n"),
    ("system/env.math", "None\nnot set\ntrue\n"),
    ("system/eprint.math", "this goes to stdout\n"),
    ("system/exit.math", "42\ndone\n"),
    ("system/input.math", "no input\n0 more lines\n"),
    ("testing/tests.math", "5\n"),
    (
        "text/braces.math",
        "Vilnius has 7 letters\n[1 2] and Point { x: 1 y: 2 } and true\na { is a brace\n7\n",
    ),
    ("text/bytes.math", "2\n3\n97\nė\né😀\n"),
    ("text/exclamation.math", "4\n5\nlabas\n7\n"),
    (
        "text/files.math",
        "made files_example\n[\"one\" \"two\"]\nOk([\"kept.txt\" \"notes.txt\"])\ntrue\nErr(\"cannot read files_example/missing.txt: no such file or directory\")\nOk\nfalse\n",
    ),
    ("text/letters.math", "key\n97\n10\n"),
    (
        "text/question.math",
        "Ok(2)\nErr(\"-8 is below 0\")\nSome(\"labas!\")\nNone\n[\"one\"]\n",
    ),
    (
        "text/raw.math",
        "C:\\Users\\ona\n{\n  \"name\": \"Ona\",\n  \"tags\": [\"a\", \"b\"]\n}\n",
    ),
    (
        "text/results.math",
        "Ok(4)\nErr(\"-2 is below 0\")\n4\nsaved\ndisk full\nNote { text: \"a\" saved: Ok }\n",
    ),
    (
        "text/texts.math",
        "labas Vilnius!\ntrue\ntrue\n7\n2\n[\"a b\" \"c\"]\n[\"3.5\" \"2\" \"x\"]\n5.5\n[\"one two\" \"three\"]\n[\"the\" \"cat\" \"sat\"]\ntrue\ntrue\n2\n",
    ),
    ("time/clock.math", "true\ntrue\ntrue\ntrue\n"),
    (
        "time/dates.math",
        "1969-07-20 20:17:40\n7\n21\n3600\n16\nin Vilnius it was 1969-07-20 23:17:40\n1969-07-20 20:17:40\n2\n29\n2026-12-24 18:00:00\n21600\n",
    ),
    (
        "types/block_drops.math",
        "open inner\nclose inner\nafter the block\nopen round 1\nclose round 1\nopen round 2\nclose round 2\nclose notes 7\nnotes 7\n",
    ),
    (
        "types/comparisons.math",
        "false\ntrue\ntrue\nfalse\n150\ntrue\ntrue\n",
    ),
    (
        "types/complex.math",
        "C { r: 3 i: 4 }\n5\nC { r: -7 i: 24 }\nC { r: -1 i: 0 }\nC { r: 3 i: -4 }\n",
    ),
    (
        "types/drop.math",
        "open notes.txt\nclone of ticket 7\n7\nclose notes.txt\n",
    ),
    ("types/indexing.math", "2.5\n[0 0 0 2.5]\n"),
    (
        "types/inheritance.math",
        r#"Rex walks on 4 legs
Max the lab barks
Dog { name: "Max" legs: 4 breed: "lab" }
big Bo walks on 4 legs
big Bo the pug barks
Puppy { name: "big Bo" legs: 4 breed: "pug" age: 2 }
"#,
    ),
    (
        "types/line_drops.math",
        "close kept\nend of open\nno name\nclose no name\nclose not used\nheld in option\nclose in option\nend of main\nclose in folder\n",
    ),
    ("types/methods.math", "5\n5\nPoint { x: 0 y: 0 }\n"),
    (
        "types/operators.math",
        "Point { x: 2 y: 4 }\nPoint { x: -1 y: -2 }\nPoint { x: 1 y: 2 }\nPoint { x: 11 y: 12 }\n",
    ),
    (
        "types/statics.math",
        "Point { x: 0 y: 0 }\nPoint { x: 3 y: 4 }\n",
    ),
    (
        "types/structs.math",
        "Point { x: 3 y: 4 }\n3\nPoint { x: 3 y: 0 }\n1\nLine { from: Point { x: 3 y: 0 } to: Point { x: 1 y: 1 } }\n",
    ),
    (
        "types/template_methods.math",
        "Some(1)\nSome(\"2\")\nSome(3)\nNone\n",
    ),
    ("types/template_numbers.math", "4\n4.5\n"),
    (
        "types/template_results.math",
        "Some(Point { x: 0 y: 0 })\n0\nSome(\"\")\n",
    ),
    (
        "types/templates.math",
        "9\n2.25\nPair { first: 2 second: 1 }\n3\nPair { first: true second: false }\n",
    ),
    ("types/text.math", "(1, 2)\np is (1, 2)\n[(1, 2) (3, 4)]\n"),
    (
        "types/type_names.math",
        r#"[Both { first: 1 second: "a" } Both { first: 2 second: "b" }]
Some(2)
2
Some("x")
Table { keys: ["x" "y"] values: [true false] }
Table { keys: ["x"] values: [1] }
["1" "2"]
["<1>" "<2>"]
[10 20]
Z and Text
Some("")
the number 4
the text b
"#,
    ),
];

/// The programs under `folder`, as paths from `root` on. A folder with a
/// project file and no `main.math` holds a library, which is no program.
pub(super) fn programs(root: &Path, folder: &Path, found: &mut Vec<String>) {
    let library = folder.join("math.toml").is_file() && !folder.join("main.math").is_file();
    for entry in read_dir(folder).unwrap() {
        let path = entry.unwrap().path();
        if path.is_dir() {
            programs(root, &path, found);
        } else if !library && path.extension().is_some_and(|ending| ending == "math") {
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
    let math = |words: &[&str]| {
        let output = Command::new(env!("CARGO_BIN_EXE_math"))
            .args(words)
            .current_dir(kept.path())
            .env("XDG_CACHE_HOME", kept.path())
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
    for (path, prints) in EXAMPLES {
        let file = root.join(path);
        assert_eq!(math(&["run", file.to_str().unwrap()]), prints, "{path}");
    }
    // The library of the example gives its header.
    let library = root.join("libraries").join("geo");
    let header = math(&["header", library.to_str().unwrap()]);
    assert!(
        header.contains("\norigin -> Point = Point { x: 0 y: 0 }\n"),
        "{header}"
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

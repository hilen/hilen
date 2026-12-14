//! The functions of the system, `env`, `read_line` and `read_input`, and
//! `eprint`.

use std::{
    fs::read_to_string,
    io::Write,
    process::{Command, Stdio},
};

use super::{build, error, folder, math};

/// What a program prints to stdout and to stderr, with `input` on stdin
/// and the environment variables `vars` set.
fn ran_with(source: &str, input: &str, vars: &[(&str, &str)]) -> (String, String) {
    let (dir, output) = build(source);
    assert!(
        output.status.success(),
        "{}",
        String::from_utf8_lossy(&output.stderr)
    );
    let mut program = Command::new(dir.path().join("target").join("main"))
        .envs(vars.iter().copied())
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .spawn()
        .unwrap();
    // The pipe closes when its end is dropped, so the program sees the end
    // of the input.
    program
        .stdin
        .take()
        .unwrap()
        .write_all(input.as_bytes())
        .unwrap();
    let output = program.wait_with_output().unwrap();
    assert!(output.status.success());
    (
        String::from_utf8(output.stdout).unwrap(),
        String::from_utf8(output.stderr).unwrap(),
    )
}

#[test]
fn env_gives_a_variable_or_none() {
    let source = r#"main {
    print(env("MATH_TEST_NAME"))
    print(env("MATH_NO_SUCH_NAME"))
    print(env("MATH_TEST_NAME").value_or("").count)
}
"#;
    let (out, _) = ran_with(source, "", &[("MATH_TEST_NAME", "hello")]);
    assert_eq!(out, "Some(\"hello\")\nNone\n5\n");
}

#[test]
fn read_line_gives_each_line_without_its_end() {
    let source = "main {\n    print(read_line)\n    print(read_line)\n    print(read_line)\n    print(read_line)\n    print(read_line)\n}\n";
    let (out, _) = ran_with(source, "one\r\ntwo\n\nlast", &[]);
    assert_eq!(
        out,
        "Some(\"one\")\nSome(\"two\")\nSome(\"\")\nSome(\"last\")\nNone\n"
    );
}

#[test]
fn read_input_gives_what_is_left_of_stdin() {
    let source = "main {
    first = read_line
    rest = read_input
    print(first)
    print(rest)
    print(read_input.is_empty)
    print(read_line)
}
";
    let (out, _) = ran_with(source, "one\ntwo\nthree\n", &[]);
    assert_eq!(out, "Some(\"one\")\ntwo\nthree\n\ntrue\nNone\n");
}

/// A struct that prints while `eprint` writes it prints to stdout, the
/// same as inside `print`.
#[test]
fn eprint_writes_to_stderr() {
    let source = r#"Note {
    n: R
}

Note {
    text {
        print("made")
        "note {n}"
    }
}

main {
    print("out")
    eprint("err")
    eprint(Note { n: 1 })
    eprint(2.5)
    eprint([1 2])
    print([3 4])
}
"#;
    let (out, err) = ran_with(source, "", &[]);
    assert_eq!(out, "out\nmade\n[3 4]\n");
    assert_eq!(err, "err\nnote 1\n2.5\n[1 2]\n");
}

#[test]
fn the_functions_of_the_system_are_called_like_the_others() {
    assert_eq!(
        error("main {\n    print(read_line(1))\n}\n"),
        "main.math:2:11: wrong number of arguments for `read_line`: 0 needed, 1 given"
    );
    assert_eq!(
        error("main {\n    print(env)\n}\n"),
        "main.math:2:11: wrong number of arguments for `env`: 1 needed, 0 given"
    );
    assert_eq!(
        error("main {\n    eprint(1, 2)\n}\n"),
        "main.math:2:5: wrong number of arguments for `eprint`: 1 needed, 2 given"
    );
    for name in ["env", "read_line", "read_input"] {
        assert_eq!(
            error(&format!("{name} Text = a\n\nmain {{\n}}\n")),
            format!(
                "main.math:1:1: `{name}` belongs to the standard library, a program cannot define it"
            )
        );
    }
    for name in ["eprint", "expect"] {
        assert_eq!(
            error(&format!("{name} Text = a\n\nmain {{\n}}\n")),
            format!("main.math:1:1: `{name}` is built in and cannot be defined")
        );
    }
}

#[test]
fn args_gives_what_math_run_passes_behind_the_dashes() {
    let dir = folder(&[(
        "greet.math",
        "main {\n    print(args)\n}\n\nhello {\n    print(args.count)\n}\n",
    )]);
    let out = |words: &[&str]| String::from_utf8(math(&dir, words).stdout).unwrap();
    assert_eq!(out(&["run", "greet.math"]), "[]\n");
    assert_eq!(
        out(&["run", "greet.math", "--", "London", "two words"]),
        "[\"London\" \"two words\"]\n"
    );
    assert_eq!(out(&["run", "greet.math", "hello", "--", "a", "b"]), "2\n");
    // A word behind the function with no `--` in front is no argument.
    let wrong = math(&dir, &["run", "greet.math", "hello", "a"]);
    assert_eq!(wrong.status.code(), Some(2));
}

/// Only a program that calls `args` hands the arguments of the `main` of C
/// to the standard library.
#[test]
fn only_a_program_that_calls_args_keeps_them() {
    let c = |source: &str| {
        let (dir, output) = build(source);
        assert!(
            output.status.success(),
            "{}",
            String::from_utf8_lossy(&output.stderr)
        );
        read_to_string(dir.path().join("target/.c/main/main.c")).unwrap()
    };
    let plain = c("main {\n    print(1)\n}\n");
    assert!(plain.contains("\nint main() {\n"), "{plain}");
    assert!(!plain.contains("math_keep_args"), "{plain}");
    let asks = c("main {\n    print(args)\n}\n");
    assert!(
        asks.contains("\nint main(int argc, char **argv) {\n    math_keep_args(argc, argv, 0);\n"),
        "{asks}"
    );
}

/// The file with `main` keeps the arguments also when only another file
/// of the project or a library calls `args`.
#[test]
fn args_reaches_a_call_in_another_file_or_a_library() {
    let shout = "shout {\n    print(args.count)\n}\n";
    let dir = folder(&[
        ("words/math.toml", "[package]\nname = \"words\"\n"),
        ("words/shout.math", shout),
        ("words/export.math", "shout\n"),
        (
            "app/math.toml",
            "[package]\nname = \"app\"\n\n[dependencies]\nwords = { path = \"../words\" }\n",
        ),
        ("app/main.math", "main {\n    words.shout()\n}\n"),
        ("two/math.toml", "[package]\nname = \"two\"\n"),
        ("two/main.math", "main {\n    shout()\n}\n"),
        ("two/shout.math", shout),
    ]);
    for project in ["app", "two"] {
        let output = math(&dir, &["run", project, "--", "a", "b"]);
        assert!(
            output.status.success(),
            "{}",
            String::from_utf8_lossy(&output.stderr)
        );
        assert_eq!(
            String::from_utf8(output.stdout).unwrap(),
            "2\n",
            "{project}"
        );
    }
}

#[test]
fn exit_ends_the_program_with_its_code() {
    let dir = folder(&[(
        "main.math",
        "main {\n    print(\"before\")\n    exit(3)\n    print(\"after\")\n}\n",
    )]);
    let output = math(&dir, &["run", "main.math"]);
    assert_eq!(output.status.code(), Some(3));
    assert_eq!(String::from_utf8(output.stdout).unwrap(), "before\n");
}

/// A block that ends with `exit` gives no value, like one that ends with
/// `return`, so it fits next to a block of any type.
#[test]
fn a_block_that_exits_gives_no_value() {
    let source = r#"age Text -> Z = a.number {
    Some(n) Z(n)
    None {
        eprint("{a} is no number")
        exit(2)
    }
}

main {
    print(age("42"))
    print(if age("7") > 5 { 1 } else { exit(4) })
    print(age("x"))
}
"#;
    let dir = folder(&[("main.math", source)]);
    let output = math(&dir, &["run", "main.math"]);
    assert_eq!(output.status.code(), Some(2));
    assert_eq!(String::from_utf8(output.stdout).unwrap(), "42\n1\n");
    let told = String::from_utf8(output.stderr).unwrap();
    assert_eq!(told.lines().next(), Some("x is no number"));
}

#[test]
fn an_exit_code_fits_in_8_bits() {
    assert_eq!(
        error("main {\n    exit(300)\n}\n"),
        "main.math:2:10: `300` does not fit a `U8`, which holds 0 to 255"
    );
}

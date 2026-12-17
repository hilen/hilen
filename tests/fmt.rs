//! `hl fmt` reads a program on stdin and prints it formatted.

use std::{
    env::var_os,
    fs::read_to_string,
    io::Write,
    process::{Command, Output, Stdio},
};

fn fmt(source: &str) -> Output {
    let compiler = var_os("HILEN_TEST_COMPILER").unwrap_or_else(|| env!("CARGO_BIN_EXE_hl").into());
    let mut child = Command::new(compiler)
        .arg("fmt")
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .spawn()
        .unwrap();
    let mut pipe = child.stdin.take().unwrap();
    pipe.write_all(source.as_bytes()).unwrap();
    // The program reads to the end of its input.
    drop(pipe);
    child.wait_with_output().unwrap()
}

#[test]
fn fmt_prints_the_formatted_program() {
    let output = fmt("f F64=a^2+3*a\n\n\nmain{\nprint(f(4)/2)   // 14\n}\n");
    assert!(
        output.status.success(),
        "{}",
        String::from_utf8_lossy(&output.stderr)
    );
    assert_eq!(
        String::from_utf8(output.stdout).unwrap(),
        "f F64 = a^2 + 3 * a\n\nmain {\n    print(f(4) / 2)   // 14\n}\n"
    );
    assert!(output.stderr.is_empty());
}

/// Explicit code keeps its words and its heads, like `fn[step](a: F64)`.
#[test]
fn fmt_keeps_explicit_code_as_it_is() {
    let path = concat!(env!("CARGO_MANIFEST_DIR"), "/tests/sources/explicit.hl");
    let source = read_to_string(path).unwrap();
    let output = fmt(&source);
    assert!(
        output.status.success(),
        "{}",
        String::from_utf8_lossy(&output.stderr)
    );
    assert_eq!(String::from_utf8(output.stdout).unwrap(), source);
}

/// The place has the name `<stdin>`, by which an editor tells code that
/// does not parse yet from a formatter that failed.
#[test]
fn fmt_of_a_text_that_does_not_parse_prints_only_the_mistake() {
    let output = fmt("main {\n    print(1 +)\n}\n");
    assert_eq!(output.status.code(), Some(1));
    assert!(output.stdout.is_empty());
    assert_eq!(
        String::from_utf8(output.stderr).unwrap(),
        "<stdin>:2:14: expected a number, a name or `(`, found `)`\n"
    );
}

#[test]
fn fmt_lays_out_a_test_like_a_function() {
    let output = fmt("test adds{\nexpect(1+1==2)\n}\n");
    assert!(
        output.status.success(),
        "{}",
        String::from_utf8_lossy(&output.stderr)
    );
    assert_eq!(
        String::from_utf8(output.stdout).unwrap(),
        "test adds {\n    expect(1 + 1 == 2)\n}\n"
    );
}

#[test]
fn fmt_keeps_a_type_written_in_a_call_at_its_name() {
    let source = "main {\n    p: Point? = zero<Point>()\n    print(zero<[F64]>( ))\n    print(reader.next<Point>( ))\n    print(1<2)\n}\n";
    let output = fmt(source);
    assert!(
        output.status.success(),
        "{}",
        String::from_utf8_lossy(&output.stderr)
    );
    assert_eq!(
        String::from_utf8(output.stdout).unwrap(),
        "main {\n    p: Point? = zero<Point>()\n    print(zero<[F64]>())\n    print(reader.next<Point>())\n    print(1 < 2)\n}\n"
    );
}

#[test]
fn fmt_moves_the_lines_of_a_raw_text_with_its_code() {
    let source =
        "main {\nif true {\ntext = `{\n  \"x\": 1,\n\n  \"y\": 2\n}`\nprint(`a\n  b`.size)\n}\n}\n";
    let output = fmt(source);
    assert!(
        output.status.success(),
        "{}",
        String::from_utf8_lossy(&output.stderr)
    );
    assert_eq!(
        String::from_utf8(output.stdout).unwrap(),
        "main {\n    if true {\n        text = `{\n          \"x\": 1,\n\n          \"y\": 2\n        }`\n        print(`a\n        b`.size)\n    }\n}\n"
    );
}

#[test]
fn nested_raw_text_keeps_spaces_on_a_blank_line() {
    let source = r#"main {
text = #`print(`one`)
  
{two}
`#
}
"#;
    let expected = r#"main {
    text = #`print(`one`)
      
    {two}
    `#
}
"#;
    let output = fmt(source);
    assert!(output.status.success());
    assert_eq!(String::from_utf8(output.stdout).unwrap(), expected);
}

/// The `< >` of declared type names and of the types of a call stand
/// right at the names, with a space behind each `,`.
#[test]
fn fmt_lays_out_type_names() {
    let output = fmt(
        "Table < Key , Value > {\nkeys: [Key]\nvalues: [Value]\n}\n\nzip<A,B>(xs: [A], ys: [B]) -> [Table<A,B>] {\nxs.count\n}\n\nmain{\nprint(zip<I64,_>([1],[2]))\n}\n",
    );
    assert!(
        output.status.success(),
        "{}",
        String::from_utf8_lossy(&output.stderr)
    );
    assert_eq!(
        String::from_utf8(output.stdout).unwrap(),
        "Table<Key, Value> {\n    keys: [Key]\n    values: [Value]\n}\n\nzip<A, B>(xs: [A], ys: [B]) -> [Table<A, B>] {\n    xs.count\n}\n\nmain {\n    print(zip<I64, _>([1], [2]))\n}\n"
    );
}

/// A match written like Rust gets a space around its `=>` and inside the
/// `{ }` of an arm, and its enums stand right at their cases.
#[test]
fn fmt_lays_out_a_match_written_like_rust() {
    let output = fmt(
        "main {\nx: I64? = 1\nmatch   x{\nOption<I64>.Some(n)=>{print(n)}\nOption<I64>.None=>{}\n}\n}\n",
    );
    assert!(
        output.status.success(),
        "{}",
        String::from_utf8_lossy(&output.stderr)
    );
    assert_eq!(
        String::from_utf8(output.stdout).unwrap(),
        "main {\n    x: I64? = 1\n    match x {\n        Option<I64>.Some(n) => { print(n) }\n        Option<I64>.None => {}\n    }\n}\n"
    );
}

/// The pairs of `Dictionary.new(..)` get a space behind their `:` and
/// their `,`, and the types of `Array<T>` stand right at its name.
#[test]
fn fmt_lays_out_the_long_names_of_lists() {
    let output = fmt(
        "main {\nxs: Array < F64 > = Array.new(1,2)\nds: Dictionary<Text,F64> = Dictionary.new(\"a\":1,\"b\" :2)\n}\n",
    );
    assert!(
        output.status.success(),
        "{}",
        String::from_utf8_lossy(&output.stderr)
    );
    assert_eq!(
        String::from_utf8(output.stdout).unwrap(),
        "main {\n    xs: Array<F64> = Array.new(1, 2)\n    ds: Dictionary<Text, F64> = Dictionary.new(\"a\": 1, \"b\": 2)\n}\n"
    );
}

#[test]
fn script_header_stays_on_the_first_line() {
    let output = fmt("#!/usr/bin/env hl\nmain{\nprint(1)\n}\n");
    assert!(output.status.success(), "{output:?}");
    assert_eq!(
        output.stdout,
        b"#!/usr/bin/env hl\n\nmain {\n    print(1)\n}\n"
    );
}

#[test]
fn fmt_separates_functions_and_keeps_their_comments() {
    let input = "#!/usr/bin/env hl\n// Compute twice.\ndouble F64=2*a\n// First line\n// Second line\nmain{} test adds{}\n";
    let expected = "#!/usr/bin/env hl\n\n// Compute twice.\ndouble F64 = 2 * a\n\n// First line\n// Second line\nmain {}\n\ntest adds {}\n";
    for source in [input, expected] {
        let output = fmt(source);
        assert!(output.status.success(), "{output:?}");
        assert_eq!(output.stdout, expected.as_bytes());
    }
}

#[test]
fn fmt_separates_methods_and_static_functions() {
    let output = fmt("Point {\nx=1\nstatic y=2\nfn z() -> I64 { 3 }\n}\nfn main() -> Void {}\n");
    assert!(output.status.success(), "{output:?}");
    assert_eq!(
        output.stdout,
        b"Point {\n    x = 1\n\n    static y = 2\n\n    fn z() -> I64 { 3 }\n}\n\nfn main() -> Void {}\n"
    );
}

//! `math fmt` reads a program on stdin and prints it formatted.

use std::{
    fs::read_to_string,
    io::Write,
    process::{Command, Output, Stdio},
};

fn fmt(source: &str) -> Output {
    let mut child = Command::new(env!("CARGO_BIN_EXE_math"))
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
    let output = fmt("f R=a^2+3*a\n\n\nmain{\nprint(f(4)/2)   // 14\n}\n");
    assert!(
        output.status.success(),
        "{}",
        String::from_utf8_lossy(&output.stderr)
    );
    assert_eq!(
        String::from_utf8(output.stdout).unwrap(),
        "f R = a^2 + 3 * a\n\nmain {\n    print(f(4) / 2)   // 14\n}\n"
    );
    assert!(output.stderr.is_empty());
}

/// Explicit code keeps its words and its heads, like `fn[step](a: R)`.
#[test]
fn fmt_keeps_explicit_code_as_it_is() {
    let path = concat!(env!("CARGO_MANIFEST_DIR"), "/examples/basics/explicit.math");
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
    let source = "main {\n    p: Point? = zero<Point>()\n    print(zero<[R]>( ))\n    print(reader.next<Point>( ))\n    print(1<2)\n}\n";
    let output = fmt(source);
    assert!(
        output.status.success(),
        "{}",
        String::from_utf8_lossy(&output.stderr)
    );
    assert_eq!(
        String::from_utf8(output.stdout).unwrap(),
        "main {\n    p: Point? = zero<Point>()\n    print(zero<[R]>())\n    print(reader.next<Point>())\n    print(1 < 2)\n}\n"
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

/// The `< >` of declared type names and of the types of a call stand
/// right at the names, with a space behind each `,`.
#[test]
fn fmt_lays_out_type_names() {
    let output = fmt(
        "Table < Key , Value > {\nkeys: [Key]\nvalues: [Value]\n}\n\nzip<A,B>(xs: [A], ys: [B]) -> [Table<A,B>] {\nxs.count\n}\n\nmain{\nprint(zip<Z,_>([1],[2]))\n}\n",
    );
    assert!(
        output.status.success(),
        "{}",
        String::from_utf8_lossy(&output.stderr)
    );
    assert_eq!(
        String::from_utf8(output.stdout).unwrap(),
        "Table<Key, Value> {\n    keys: [Key]\n    values: [Value]\n}\n\nzip<A, B>(xs: [A], ys: [B]) -> [Table<A, B>] {\n    xs.count\n}\n\nmain {\n    print(zip<Z, _>([1], [2]))\n}\n"
    );
}

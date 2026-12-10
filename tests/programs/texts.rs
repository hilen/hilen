//! Texts: a text as a value, a text with values in braces, the built in
//! methods of a text, a text as the key of a dictionary, and `Result`.

use std::process::Command;

use super::{build, error, run, values};

#[test]
fn a_text_is_a_value_that_prints_and_joins() {
    let source = r#"main {
    name = "Vilnius"
    print(name)
    print([name "a b"])
    print(name.count)
    print("ėė".count)
    greeting = "labas " + name
    greeting += "!"
    print(greeting)
    print(name == "Vilnius")
    print(name != "Kaunas")
    print("a" == "a" == "a")
    total = 42
    print("total {total} of {[1 2]} is {total > 40} in {name}")
    print("a \{ brace and \"quotes\"")
    print(["a\{b" "q\"t" "tab\tend"])
    empty = ""
    print(empty.is_empty)
    print(name.is_empty)
}
"#;
    assert_eq!(
        run(source),
        r#"Vilnius
["Vilnius" "a b"]
7
2
labas Vilnius!
true
true
true
total 42 of [1 2] is true in Vilnius
a { brace and "quotes"
["a\{b" "q\"t" "tab\tend"]
true
false
"#
    );
}

#[test]
fn a_text_has_methods_that_take_it_apart() {
    let source = r#"main {
    text = "one two\nthree  four\nfive\n"
    print(text.lines)
    print(text.words)
    print("a,b,,c".split(","))
    print("ab".split(""))
    print("  padded \t".trim)
    print("hello".contains("ell"))
    print("hello".starts_with("he"))
    print("hello".ends_with("lo"))
    print("hello".ends_with("he"))
    print("3.5".number)
    print("-2e3".number)
    print("abc".number)
    print("".number)
    print(" 1".number)
    print("1.".number)
    print("inf".number)
    total = 0
    for word in "1 2 3.5".words {
        total += word.number.value_or(0)
    }
    print(total)
}
"#;
    assert_eq!(
        run(source),
        r#"["one two" "three  four" "five"]
["one" "two" "three" "four" "five"]
["a" "b" "" "c"]
["a" "b"]
padded
true
true
true
false
Some(3.5)
Some(-2000)
None
None
None
None
Some(inf)
6.5
"#
    );
}

#[test]
fn a_text_is_a_key_by_its_letters() {
    let source = r#"Pair {
    name: Text
    size: R
}

Key {
    Named(Text)
    Number(R)
}

main {
    counts: [Text: R] = [:]
    for word in "the cat and the hat and the end".words {
        counts[word] = counts.get(word).value_or(0) + 1
    }
    print(counts["the"])
    print(counts["and"])
    print(counts.count)
    print(counts.contains("cat"))
    print(counts.contains("dog"))
    key = "c" + "at"
    print(counts[key])
    counts.remove("cat")
    print(counts.contains("cat"))
    print(counts.count)
    sizes: [Pair: R] = [:]
    p = Pair { name: "a" size: 1 }
    sizes[p] = 10
    q = Pair { name: "" + "a" size: 1 }
    print(sizes[q])
    keyed: [Key: R] = [Named("x"): 1 Number(2): 2]
    print(keyed[Named("x")])
    print(keyed[Number(2)])
    print(keyed.contains(Named("y")))
    print(counts.keys.count)
}
"#;
    assert_eq!(
        run(source),
        "3\n2\n5\ntrue\nfalse\n1\nfalse\n4\n10\n1\n2\nfalse\n4\n"
    );
}

/// Every text a program makes is freed: with the variable `MATH_LISTS`
/// set, the program tells how many lists and texts are left at its end.
#[test]
fn every_text_is_freed() {
    let source = r#"Pair {
    name: Text
    size: R
}

Key {
    Named(Text)
    Number(R)
}

label R -> Text = "n{a}"

main {
    words = "a b a c".words
    counts: [Text: R] = [:]
    for word in words {
        counts[word] = counts.get(word).value_or(0) + 1
    }
    copy = counts
    copy["z"] = 1
    copy.remove("a")
    print(counts.count + copy.count)
    joined = ""
    for i = 1..3 {
        joined += label(i)
    }
    print(joined)
    print("x" + "y" == "z" == "z")
    print(label(1) == label(1))
    texts = [label(1) label(2)]
    more = texts + texts
    more[0] = "changed"
    print(more)
    print(texts)
    print("{texts} {more.count} {counts}".count > 0)
    keyed: [Key: R] = [Named(label(5)): 1]
    keyed[Named("n5")] = 2
    print(keyed)
    p = Pair { name: label(3) size: 1 }
    pairs: [Pair: Text] = [:]
    pairs[p] = "three"
    print(pairs)
    print("4".number)
    print("a,b".split(",").count + " x ".trim.count)
    for key in counts.keys {
        print(key.count)
    }
}
"#;
    let (dir, output) = build(source);
    assert!(
        output.status.success(),
        "{}",
        String::from_utf8_lossy(&output.stderr)
    );
    let program = Command::new(dir.path().join("target").join("main"))
        .env("MATH_LISTS", "1")
        .output()
        .unwrap();
    assert!(program.status.success());
    assert_eq!(
        String::from_utf8(program.stdout).unwrap(),
        r#"6
n1n2n3
false
true
["changed" "n2" "n1" "n2"]
["n1" "n2"]
true
[Named("n5"): 2]
[Pair { name: "n3" size: 1 }: "three"]
Some(4)
3
1
1
1
"#
    );
    assert_eq!(
        String::from_utf8(program.stderr).unwrap(),
        "lists left: 0\n"
    );
}

#[test]
fn a_text_refuses_what_it_does_not_have() {
    assert_eq!(
        error("main {\n    x = \"a\".size\n}\n"),
        "main.math:2:13: a `Text` has no method `size`"
    );
    assert_eq!(
        error("main {\n    x = \"a\".split\n}\n"),
        "main.math:2:13: `split` takes a value, so it is called with `()`"
    );
    assert_eq!(
        error("main {\n    x = \"a\".trim()\n}\n"),
        "main.math:2:13: `trim` takes no value, so it is called with no `()`"
    );
    assert_eq!(
        error("main {\n    x = \"a\" + 1\n}\n"),
        "main.math:2:13: `+` is not defined for a `Text` and a `Z`"
    );
    assert_eq!(
        error("main {\n    print(\"a\" == 1)\n}\n"),
        "main.math:2:18: a `Text` is needed here, but this is a `Z`"
    );
    assert_eq!(
        error("main {\n    print(\"a\" < 1)\n}\n"),
        "main.math:2:17: a `Text` is needed here, but this is a `Z`"
    );
    assert_eq!(
        error("main {\n    print(1 < \"a\")\n}\n"),
        "main.math:2:15: a number is needed here, but this is a `Text`"
    );
    assert_eq!(
        error("main {\n    print(\"a\" < true)\n}\n"),
        "main.math:2:17: a `Text` is needed here, but this is a `Bool`"
    );
    assert_eq!(
        error("Text {\n    size: R\n}\n"),
        "main.math:1:1: `Text` is built in and cannot be defined"
    );
    assert_eq!(
        error("Text {\n    size = 1\n}\n"),
        "main.math:1:1: `Text` is built in and gets no methods"
    );
}

#[test]
fn a_value_in_braces_needs_a_value_and_its_line() {
    assert_eq!(
        error("main {\n    print(\"a {} b\")\n}\n"),
        "main.math:2:15: a `{ }` in a text holds a value, write `\\{` for a `{` as a letter"
    );
    assert_eq!(
        error("main {\n    print(\"a {1\n    + 2}\")\n}\n"),
        "main.math:2:11: this text has no `\"` at its end, a text ends on its line"
    );
    assert_eq!(
        error("main {\n    print(\"a \\q\")\n}\n"),
        "main.math:2:14: a text knows the escapes `\\\"`, `\\\\`, `\\{`, `\\n` and `\\t`"
    );
    // A value in braces can hold braces of its own, and texts.
    let source = r#"Point {
    x: R
    y: R
}

main {
    print("at {Point { x: 1 y: 2 }} and {"in" + "ner"}")
}
"#;
    assert_eq!(run(source), "at Point { x: 1 y: 2 } and inner\n");
}

#[test]
fn a_result_tells_how_a_call_ended() {
    let source = r#"Note {
    text: Text
    saved: Result
}

check Result -> Text = a {
    Ok "saved"
    Err(why) why
}

first Result<T> -> Bool = a {
    Ok(_) true
    Err(_) false
}

main {
    done: Result = Ok
    print(done)
    print(check(done))
    failed: Result = Err("disk full")
    print(failed)
    print(check(failed))
    note = Note { text: "a" saved: Ok }
    print(note)
    got: Result<R> = Ok(2)
    print(got)
    print(first(got))
}
"#;
    assert_eq!(
        run(source),
        "Ok\nsaved\nErr(\"disk full\")\ndisk full\nNote { text: \"a\" saved: Ok }\nOk(2)\ntrue\n"
    );
    let source = r#"first Result<T> -> Bool = a {
    Ok(_) true
    Err(_) false
}

main {
    failed: Result = Err("disk full")
    print(first(failed))
}
"#;
    assert_eq!(
        error(source),
        "main.math:8:17: a `Result<T>` is needed here, but this is a `Result`"
    );
}

/// A sign like `<` puts 2 texts in the order of their bytes, the order
/// `sorted` has for them.
#[test]
fn texts_have_an_order() {
    assert_eq!(
        values(&[
            r#""apple" < "pear""#,
            r#""pear" < "apple""#,
            r#""app" < "apple""#,
            r#""b" >= "b""#,
            r#""b" > "a" > """#,
            r#""a" <= "b" < "c""#,
            r#"min("pear", "apple")"#,
            r#"max("pear", "apple")"#,
            r#"["b" "a" "c"].sorted_by(a > b)"#,
        ]),
        [
            "true",
            "false",
            "true",
            "true",
            "true",
            "true",
            "apple",
            "pear",
            r#"["c" "b" "a"]"#
        ]
    );
}

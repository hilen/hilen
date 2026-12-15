//! Texts: a text as a value, a text with values in braces, the built in
//! methods of a text, a text as the key of a dictionary, and `Result`.

use std::{fs::read_to_string, process::Command};

use super::{build, error, freed, run, stops, values};

#[test]
fn a_text_is_a_value_that_prints_and_joins() {
    let source = r#"main {
    name = "London"
    print(name)
    print([name "a b"])
    print(name.count)
    print("éé".count)
    greeting = "hello " + name
    greeting += "!"
    print(greeting)
    print(name == "London")
    print(name != "Paris")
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
        r#"London
["London" "a b"]
6
2
hello London!
true
true
true
total 42 of [1 2] is true in London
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
fn a_text_gives_its_bytes_by_their_places() {
    let source = r#"main {
    text = "aé\{"
    print(text.size)
    print(text.count)
    print(text.byte(0))
    print(text.byte(3) == 123)
    print(text.part(1, 2))
    print(text.part(2, 1).is_empty)
    at: U8 = 3
    print(text.part(at, at))
    print(letter(233) + letter(65) + letter(128512))
    print(letter(0).size)
    print(text.part(0, 0) == "a" and "é" != text.part(1, 2))
}
"#;
    assert_eq!(
        freed(source),
        "4\n3\n97\ntrue\né\ntrue\n{\néA😀\n1\nfalse\n"
    );
}

#[test]
fn a_letter_in_single_quotes_is_its_byte() {
    let source = r#"main {
    text = "\{\"a\\b'"
    print(text.byte(0) == '{')
    print(text.byte(1) == '"' and text.byte(1) == '\"')
    print(text.byte(3) == '\\')
    print(text.byte(5) == '\'')
    print('a')
    print('\n' + '\t')
    print(text.byte(2) - 'a' + 'A')
}
"#;
    assert_eq!(run(source), "true\ntrue\ntrue\ntrue\n97\n19\n65\n");
}

#[test]
fn a_letter_in_single_quotes_has_1_byte() {
    assert_eq!(
        error("main {\n    print('é')\n}\n"),
        "main.math:2:11: a letter in `'` is 1 byte, but `é` has 2 bytes"
    );
    assert_eq!(
        error("main {\n    print('ab')\n}\n"),
        "main.math:2:11: a `'` holds 1 letter and ends with `'` on its line"
    );
    assert_eq!(
        error("main {\n    print('')\n}\n"),
        "main.math:2:11: a `'` holds 1 letter and ends with `'` on its line"
    );
    assert_eq!(
        error("main {\n    print('\\r')\n}\n"),
        "main.math:2:12: a letter in `'` knows the escapes `\\'`, `\\\"`, `\\\\`, `\\{`, `\\n` and `\\t`"
    );
}

#[test]
fn a_text_grows_by_plus_equals_and_a_clone_stays() {
    let source = r#"Log {
    lines: Text
}

Log {
    add Text {
        lines += a + "\n"
    }
}

main {
    out = ""
    for index = 1..1000 {
        out += "ab"
    }
    print(out.size)
    kept = out.clone()
    out += "!"
    print(kept.size)
    print(out.size)
    twice = "xy"
    twice += twice
    twice += twice
    print(twice)
    words = ["a" "b"]
    words[1] += "c"
    print(words)
    log = Log { lines: "" }
    log.add("one")
    log.add("two")
    print(log.lines)
}
"#;
    assert_eq!(
        freed(source),
        "2000\n2000\n2001\nxyxyxyxy\n[\"a\" \"bc\"]\none\ntwo\n\n"
    );
}

#[test]
fn a_raw_text_in_backticks_holds_every_letter_as_typed() {
    let source = "main {
    print(`{\"x\": \\n {y}}`)
    text = `{
      \"x\": 1,

      \"y\": [1, 2]
    }`
    print(text)
    print(`a
    b`.size + 1)
    print(`` == \"\")
}
";
    assert_eq!(
        freed(source),
        "{\"x\": \\n {y}}\n{\n  \"x\": 1,\n\n  \"y\": [1, 2]\n}\n4\ntrue\n"
    );
}

#[test]
fn a_raw_text_needs_its_end_and_the_indent_of_its_last_line() {
    assert_eq!(
        error("main {\n    text = `a\n  b\n    c`\n}\n"),
        "main.math:3:1: this line of a raw text has less in front of it than the line of its closing backtick"
    );
    assert_eq!(
        error("main {\n    print(`a)\n}\n"),
        "main.math:2:11: this raw text has no backtick at its end"
    );
}

#[test]
fn a_place_out_of_a_text_stops_the_program() {
    let told = |line: &str| stops(&format!("main {{\n    print({line})\n}}\n")).1;
    assert_eq!(
        told("\"ab\".byte(2)"),
        "error: the byte 2 is out of range of a text of 2 bytes\n"
    );
    assert_eq!(
        told("\"ab\".part(1, 2)"),
        "error: the part 1 to 2 is out of range of a text of 2 bytes\n"
    );
    assert_eq!(
        told("\"aé\".part(0, 1)"),
        "error: the part 0 to 1 of a text cuts a letter\n"
    );
    assert_eq!(
        told("letter(55296)"),
        "error: 55296 is the number of no letter\n"
    );
}

#[test]
fn a_place_in_a_text_is_a_whole_number() {
    assert_eq!(
        error("main {\n    print(\"ab\".byte(\"a\"))\n}\n"),
        "main.math:2:21: a `Z` is needed here, but this is a `Text`"
    );
    assert_eq!(
        error("main {\n    print(\"ab\".byte)\n}\n"),
        "main.math:2:16: `byte` takes a value, so it is called with `()`"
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
        counts[word.clone()] = counts.get(word).value_or(0) + 1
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
        counts[word.clone()] = counts.get(word).value_or(0) + 1
    }
    copy = counts.clone()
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
        error("main {\n    x = \"a\".length\n}\n"),
        "main.math:2:13: a `Text` has no method `length`"
    );
    assert_eq!(
        error("main {\n    x = \"a\".split\n}\n"),
        "main.math:2:13: `split` takes a value, so it is called with `()`"
    );
    assert_eq!(
        error("main {\n    x = \"a\".trim(1)\n}\n"),
        "main.math:2:13: `trim` takes no value"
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

/// An operator like `<` puts 2 texts in the order of their bytes, the order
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

/// A text a function only reads comes as a `TextView`, and a text in
/// quotes goes to it with no block of its own. A text the function changes
/// or keeps stays a `Text`.
#[test]
fn a_text_a_function_only_reads_comes_as_a_view() {
    let source = r#"first(word: Text) -> Text = word.part(0, 0)

shout(word: Text) {
    word += "!"
    print(word)
}

keep(word: Text) -> [Text] = [word]

main {
    print(first("hey"))
    shout("hi")
    print(keep("x"))
}
"#;
    assert_eq!(freed(source), "h\nhi!\n[\"x\"]\n");
    let (dir, output) = build(source);
    assert!(output.status.success());
    let c = read_to_string(dir.path().join("target/.c/main/main.c")).unwrap();
    for line in [
        "static Text first(TextView word)",
        "first((TextView){\"hey\", 3})",
        "static void shout(Text word)",
        "static Array keep(Text word)",
    ] {
        assert!(c.contains(line), "{line} is not in:\n{c}");
    }
}

/// A text in quotes is a `Text` with capacity 0 that points at bytes the
/// program keeps, so it needs no block and no drop, also in a field, in a
/// list and where `+=` grows it.
#[test]
fn a_text_in_quotes_needs_no_block() {
    let source = r#"Person {
    name: Text
}

main {
    word = "world"
    word += "!"
    ann = Person { name: "Ann" }
    names = ["Ann" "John"]
    names.append("Bob")
    print(word)
    print(ann.name)
    print(names)
}
"#;
    assert_eq!(freed(source), "world!\nAnn\n[\"Ann\" \"John\" \"Bob\"]\n");
    let (dir, output) = build(source);
    assert!(output.status.success());
    let c = read_to_string(dir.path().join("target/.c/main/main.c")).unwrap();
    assert!(!c.contains("Text_new("), "{c}");
    for line in [
        "word = (Text){{\"world\", 5}, 0};",
        "(Person){ .name = (Text){{\"Ann\", 3}, 0} }",
        "((Text *)list.data)[1] = (Text){{\"John\", 4}, 0};",
    ] {
        assert!(c.contains(line), "{line} is not in:\n{c}");
    }
}

/// The first value of a local is its declaration: the local holds
/// nothing before it, so no drop stands in front. A later value drops the
/// old one, and a text a loop gives each round is freed each round. The
/// last drop of the function has no zero behind it, nothing would read it.
#[test]
fn the_first_value_of_a_text_drops_nothing() {
    let source = r#"main {
    text = "Hello"
    message = text + " world!"
    print(message)
    message = message + "!"
    print(message)
    for word in ["a" "b"] {
        joined = word + text
        print(joined)
    }
}
"#;
    assert_eq!(
        freed(source),
        "Hello world!\nHello world!!\naHello\nbHello\n"
    );
    let (dir, output) = build(source);
    assert!(output.status.success());
    let c = read_to_string(dir.path().join("target/.c/main/main.c")).unwrap();
    let first = "Text message = math_op_Text_add_Text(text, (TextView){\" world!\", 7});";
    assert!(c.contains(first), "{first} is not in:\n{c}");
    assert_eq!(c.matches("Text_drop(message);").count(), 2, "{c}");
    assert!(!c.contains("message = (Text){};"), "{c}");
}

/// A local set once from a text in quotes and never changed is a
/// `TextView` with no block and no drop, and each use reads it. A local
/// that changes or moves stays a `Text`.
#[test]
fn a_local_that_keeps_its_text_in_quotes_is_a_view() {
    let source = r#"shout(word: Text) {
    print(word + "!")
}

keep(word: Text) -> [Text] = [word]

main {
    name = "Ann"
    print(name)
    shout(name)
    print(name == "Ann")
    print("{name} and {name.count}")
    for word in ["x" "y"] {
        print(word + name)
    }
    grown = "a"
    grown += "b"
    print(grown)
    kept = "k"
    print(keep(kept))
}
"#;
    assert_eq!(
        freed(source),
        "Ann\nAnn!\ntrue\nAnn and 3\nxAnn\nyAnn\nab\n[\"k\"]\n"
    );
    let (dir, output) = build(source);
    assert!(output.status.success());
    let c = read_to_string(dir.path().join("target/.c/main/main.c")).unwrap();
    for line in [
        "TextView name = {\"Ann\", 3};",
        "shout(name);",
        "Text grown = (Text){{\"a\", 1}, 0};",
        "Text kept = (Text){{\"k\", 1}, 0};",
    ] {
        assert!(c.contains(line), "{line} is not in:\n{c}");
    }
    assert!(!c.contains("Text_drop(name)"), "{c}");
}

/// A text constant is 1 C constant that each use names. `+` of texts in
/// quotes and text constants is joined while compiling, also into a
/// constant, and a local set from such a join keeps it as a view. A local
/// is never joined.
#[test]
fn a_text_constant_is_a_c_constant_and_known_texts_join() {
    let source = r#"GREETING = "hello"
FULL = GREETING + " world"

Person {
    name: Text
}

main {
    print(GREETING)
    p = Person { name: GREETING }
    print(p.name)
    print(FULL)
    print(GREETING + "!")
    both = "a" + "b"
    print(both)
    word = "Ann"
    print(word + "!")
}
"#;
    assert_eq!(
        freed(source),
        "hello\nhello\nhello world\nhello!\nab\nAnn!\n"
    );
    let (dir, output) = build(source);
    assert!(output.status.success());
    let c = read_to_string(dir.path().join("target/.c/main/main.c")).unwrap();
    for line in [
        "static const TextView GREETING = {\"hello\", 5};",
        "static const TextView FULL = {\"hello world\", 11};",
        "math_printf(\"%t\\n\", GREETING);",
        "(Person){ .name = (Text){GREETING, 0} }",
        "math_printf(\"%t\\n\", (TextView){\"hello!\", 6});",
        "TextView both = {\"ab\", 2};",
        "math_op_Text_add_Text(word, (TextView){\"!\", 1})",
    ] {
        assert!(c.contains(line), "{line} is not in:\n{c}");
    }
}

/// `part`, `trim`, `split`, `lines` and `words` of a text that stays give
/// a view into it where the code only reads the result while the text
/// lives unchanged. A result that is kept, or that `+=` adds to its own
/// text, is a copy.
#[test]
fn a_part_that_is_only_read_is_a_view() {
    let source = r#"shout(word: Text) {
    print(word + "!")
}

main {
    line = "  a b"
    line += "  "
    print(line.trim())
    shout(line.part(2, 2))
    print(line.trim() == "a b")
    print("[{line.trim()}]")
    print(line.trim().part(0, 0))
    print(line.split(" ").count)
    for word in line.words {
        print(word)
    }
    for text in "x\ny".lines {
        print(text)
    }
    kept = line.trim()
    print(kept)
    other = line.clone()
    other += other.trim()
    print(other)
}
"#;
    assert_eq!(
        freed(source),
        "a b\na!\ntrue\n[a b]\na\n6\na\nb\nx\ny\na b\n  a b  a b\n"
    );
    let (dir, output) = build(source);
    assert!(output.status.success());
    let c = read_to_string(dir.path().join("target/.c/main/main.c")).unwrap();
    for line in [
        "TextView part = Text_trim_view(line.view);",
        "math_printf(\"%t\\n\", part);",
        "Text_part_view(line.view, 2, 2)",
        "Text_split_views(line.view, (TextView){\" \", 1})",
        "Text_words_views(line.view)",
        "Text_lines_views((TextView){\"x\\ny\", 3})",
        "Text kept = math_fn_Text_trim(line.view);",
        "Text_add_assign(&other, given",
    ] {
        assert!(c.contains(line), "{line} is not in:\n{c}");
    }
}

/// A view promises no 0 byte behind its bytes, so a path that is a part
/// of a text reaches C as a copy with one.
#[test]
fn a_part_of_a_text_is_a_whole_path() {
    let source = r#"main {
    path = "data.txt!"
    print(write_file(path.part(0, 7), "hi"))
    print(file_exists("data.txt"))
    print(file_exists("data.txt!"))
    print(read_file(path.part(0, 7)))
    print("12x".part(0, 1).number)
}
"#;
    assert_eq!(freed(source), "Ok\ntrue\nfalse\nOk(\"hi\")\nSome(12)\n");
}

//! `print` of a text with values in braces writes it with 1 call of
//! `math_printf`, whose format has a code for the C type of each value.

use std::{fs::read_to_string, process::Command};

use super::{build, freed};

#[test]
fn a_print_with_values_in_braces_is_1_call() {
    let source = r#"Point {
    x: Z
    y: Z
}

main {
    name = "Peter"
    a = 5
    b = 5 + a
    print("{name} is {b} years old")
    small: I8 = -3
    big: U32 = 4000000000
    wide: I128 = -7
    huge: U128 = 7
    half: F32 = 0.5
    real = 2.25
    yes = true
    print("{small} {big} {wide} {huge} {half} {real} {yes} 100%")
    words = ["a" "b"]
    p = Point { x: 1 y: 2 }
    print("{words} {p} {name}")
    line = "{name}: {b}"
    print(line)
    print("{2 + 3} {a * 0} {5} {-5}")
}
"#;
    let (dir, output) = build(source);
    assert!(output.status.success());
    let c = read_to_string(dir.path().join("target/.c/main/main.c")).unwrap();
    assert_eq!(
        freed(source),
        "Peter is 10 years old\n-3 4000000000 -7 7 0.5 2.25 true 100%\n[\"a\" \"b\"] Point { x: 1 y: 2 } Peter\nPeter: 10\n5 0 5 -5\n",
        "{c}"
    );
    for line in [
        "math_printf(\"%t is %d years old\\n\", name, b);",
        "math_printf(\"%d %u %D %U %F %f %b 100%%\\n\", (int64_t)small, (uint64_t)big, wide, huge, half, real, yes);",
        "math_printf(\"Point { x: %d y: %d }\", p.x, p.y);",
        "math_format(\"%t: %d\", name, b)",
        "math_printf(\"%d %d %d %d\\n\", int64_add(2, 3), int64_mul(a, 0), (int64_t)5, (int64_t)(-5));",
    ] {
        assert!(c.contains(line), "{line} is not in:\n{c}");
    }
    assert!(!c.contains("math_print_begin"), "{c}");
    assert!(c.contains("Array_write(words, &table_Text_list);"), "{c}");
    assert!(c.contains("    .write = math_write_text_at,\n"), "{c}");
    // A struct that 1 `math_printf` writes has no helper of its own.
    assert!(!c.contains("write_Point"), "{c}");
}

/// A list and a dictionary are written by `Array_write` and
/// `Dictionary_write` of the standard library, which call the function
/// their table names for each element. Only a struct, an enum, a heap and
/// a `Weak` have a writer of their own, which takes the address of the
/// value, so a value that is no place goes into a local first.
#[test]
fn a_list_is_written_by_the_standard_library_through_its_table() {
    let source = r#"Point {
    x: Z
    y: Z
}

Shape {
    Dot(Point)
    Pair(Point Point)
}

Tagged {
    name: Text
    tags: [Text]
}

make Z -> Point = Point { x: a y: a }

shape_of Z -> Shape = Shape.Pair(make(a) make(a + 1))

main {
    small: [I8] = [-1 2]
    print(small)
    bytes: [U8] = [200 7]
    print(bytes)
    mid: [I16] = [-300]
    print(mid)
    wide: [U32] = [4000000000]
    print(wide)
    big: [I128] = [-7]
    print(big)
    huge: [U128] = [7]
    print(huge)
    halves: [F32] = [0.5]
    print(halves)
    print([2.25 -1.5])
    print([true false])
    print(["a" "b"])
    print([[1] [2 3]])
    print([make(1) make(2)])
    print([Shape.Dot(make(1)) shape_of(2)])
    print(["k": Tagged { name: "n" tags: ["t"] }])
    empty: [Text: Z] = [:]
    print(empty)
    print(shape_of(5))
    h = Heap.new(make(6))
    w: Weak<Point> = h
    print([w])
    print([Heap.new(make(7))])
    print("{[1 2]} and {[make(8)]}")
}
"#;
    assert_eq!(
        freed(source),
        "[-1 2]\n[200 7]\n[-300]\n[4000000000]\n[-7]\n[7]\n[0.5]\n[2.25 -1.5]\n[true false]\n[\"a\" \"b\"]\n[[1] [2 3]]\n[Point { x: 1 y: 1 } Point { x: 2 y: 2 }]\n[Dot(Point { x: 1 y: 1 }) Pair(Point { x: 2 y: 2 } Point { x: 3 y: 3 })]\n[\"k\": Tagged { name: \"n\" tags: [\"t\"] }]\n[:]\nPair(Point { x: 5 y: 5 } Point { x: 6 y: 6 })\n[Weak<Point>]\n[Heap<Point> { x: 7 y: 7 }]\n[1 2] and [Point { x: 8 y: 8 }]\n"
    );
    let (dir, output) = build(source);
    assert!(output.status.success());
    let c = read_to_string(dir.path().join("target/.c/main/main.c")).unwrap();
    for line in [
        "    .write = math_write_int8_at,\n",
        "    .write = math_write_uint8_at,\n",
        "    .write = math_write_int16_at,\n",
        "    .write = math_write_uint32_at,\n",
        "    .write = math_write_int128_at,\n",
        "    .write = math_write_uint128_at,\n",
        "    .write = math_write_float_at,\n",
        "    .write = math_write_double_at,\n",
        "    .write = math_write_bool_at,\n",
        "    .write = Array_write_at,\n    .inner = &table_Z_list,\n",
        "    .write = write_Tagged,\n",
        "    .key_write = math_write_text_at,\n",
        "Dictionary_write(",
    ] {
        assert!(c.contains(line), "{line} is not in:\n{c}");
    }
    // The writer of a `Point` is 1 line, so it stands where a point is
    // written, and only the table calls it.
    let point = c.split_once("} Point;").unwrap().1;
    let before_shape = point.split_once("typedef enum Shape_Case").unwrap().0;
    assert!(
        before_shape.contains("static void write_Point(void *ptr, const math_type *) {"),
        "{c}"
    );
    assert!(!c.contains("write_Point(&"), "{c}");
    let writers: Vec<&str> = c
        .lines()
        .filter(|line| {
            line.starts_with("static void write_")
                && !line.starts_with("static void write_fields_")
                && line.ends_with(" {")
        })
        .collect();
    assert!(!writers.is_empty(), "{c}");
    for writer in writers {
        assert!(
            writer.ends_with("(void *ptr, const math_type *) {"),
            "{writer} takes no address:\n{c}"
        );
    }
}

#[test]
fn eprint_with_values_in_braces_writes_to_stderr() {
    let source = r#"main {
    name = "Peter"
    print("{name} to stdout")
    eprint("{name} to stderr")
}
"#;
    let (dir, output) = build(source);
    assert!(output.status.success());
    let program = Command::new(dir.path().join("target/main"))
        .output()
        .unwrap();
    assert_eq!(
        String::from_utf8(program.stdout).unwrap(),
        "Peter to stdout\n"
    );
    assert_eq!(
        String::from_utf8(program.stderr).unwrap(),
        "Peter to stderr\n"
    );
}

/// The text `print` writes for a real: a whole number below `limit` as
/// its digits, else the shortest digits that read back as the same real,
/// with a `.` when the power of 10 is from -5 to below `most` and with
/// `e` past that. `shortest` is that form as `{:e}` writes it.
fn written(value: f64, shortest: &str, limit: f64, most: i32) -> String {
    if value.abs() < limit && value == value.trunc() {
        return format!("{}", value as i64);
    }
    let (sign, shortest) = match shortest.strip_prefix('-') {
        Some(rest) => ("-", rest),
        None => ("", shortest),
    };
    let (digits, power) = shortest.split_once('e').unwrap();
    let digits = digits.replace('.', "");
    let point: i32 = power.parse().unwrap();
    let count = i32::try_from(digits.len()).unwrap();
    if (-5..most).contains(&point) {
        if point < 0 {
            let zeros = "0".repeat(usize::try_from(-point - 1).unwrap());
            return format!("{sign}0.{zeros}{digits}");
        }
        let whole = usize::try_from(point + 1).unwrap();
        if count > point + 1 {
            return format!("{sign}{}.{}", &digits[..whole], &digits[whole..]);
        }
        return format!("{sign}{digits:0<whole$}");
    }
    let rest = if digits.len() > 1 {
        format!(".{}", &digits[1..])
    } else {
        String::new()
    };
    let way = if point < 0 { '-' } else { '+' };
    format!("{sign}{}{rest}e{way}{:02}", &digits[..1], point.abs())
}

/// The significant digits of a written real, with no sign, point, power
/// or zeros at the ends.
fn digits_of(text: &str) -> String {
    let number = text.split('e').next().unwrap_or(text);
    let digits: String = number.chars().filter(char::is_ascii_digit).collect();
    digits.trim_matches('0').to_string()
}

/// `got` and `wanted` are the 2 shortest forms of `value` that are equally
/// near it, and `got` is the one that ends in an even digit, as the
/// standard library of C rounds. Rust takes the other one.
fn even_tie(value: f64, single: bool, got: &str, wanted: &str) -> bool {
    let reads_back = if single {
        got.parse::<f32>()
            .is_ok_and(|read| f64::from(read) == value)
    } else {
        got.parse::<f64>().is_ok_and(|read| read == value)
    };
    let (got, wanted) = (digits_of(got), digits_of(wanted));
    let exact = digits_of(&format!("{value:.1100e}"));
    let halfway = exact.len() == got.len() + 1 && exact.ends_with('5');
    let even = got
        .bytes()
        .last()
        .is_some_and(|last| (last - b'0').is_multiple_of(2));
    reads_back && halfway && even && got.len() == wanted.len()
}

/// The next number of a fixed sequence, so the test checks the same reals
/// on each run.
fn next(state: &mut u64) -> u64 {
    *state = state.wrapping_add(0x9e37_79b9_7f4a_7c15);
    let mut mixed = *state;
    mixed = (mixed ^ (mixed >> 30)).wrapping_mul(0xbf58_476d_1ce4_e5b9);
    mixed = (mixed ^ (mixed >> 27)).wrapping_mul(0x94d0_49bb_1331_11eb);
    mixed ^ (mixed >> 31)
}

/// Each real is written in the shortest form that reads back as the same
/// real, the form Rust writes too. Every power of 2 is in, where the step
/// to the real below is half the step to the one above.
#[test]
fn a_real_is_written_in_its_shortest_form() {
    let mut reals: Vec<f64> = (-1074..=1023).map(|power| 2_f64.powi(power)).collect();
    let mut singles: Vec<f32> = (-149..=127).map(|power| 2_f32.powi(power)).collect();
    let mut state = 7;
    while reals.len() < 5000 {
        let real = f64::from_bits(next(&mut state));
        if real.is_finite() && real != 0.0 {
            reals.push(real);
        }
    }
    while singles.len() < 1500 {
        let single = f32::from_bits(u32::try_from(next(&mut state) >> 32).unwrap());
        if single.is_finite() && single != 0.0 {
            singles.push(single);
        }
    }
    let mut source = String::from("main {\n");
    let mut wanted = Vec::new();
    for real in &reals {
        let shortest = format!("{real:e}");
        let read: f64 = shortest.parse().unwrap();
        source.push_str(&format!("    print({shortest})\n"));
        wanted.push((read, false, written(read, &format!("{read:e}"), 1e17, 17)));
    }
    for (at, single) in singles.iter().enumerate() {
        let shortest = format!("{single:e}");
        let read = shortest.parse::<f64>().unwrap() as f32;
        source.push_str(&format!("    s{at}: F32 = {shortest}\n    print(s{at})\n"));
        let text = written(f64::from(read), &format!("{read:e}"), 1e9, 9);
        wanted.push((f64::from(read), true, text));
    }
    source.push_str("}\n");
    let got = super::run(&source);
    assert_eq!(got.lines().count(), wanted.len());
    let mut ties = 0;
    for (line, (got, (value, single, wanted))) in got.lines().zip(&wanted).enumerate() {
        if got != wanted {
            assert!(
                even_tie(*value, *single, got, wanted),
                "line {line}: {got} in place of {wanted}"
            );
            ties += 1;
        }
    }
    assert!(ties < 10, "{ties} ties");
}

#[test]
fn options_and_results_share_the_standard_writers() {
    let source = r#"main {
    number: R? = 2.5
    word: Text? = "pear"
    missing: Text? = None
    values: [Z]? = [1 2]
    answer: Result<Z> = Ok(7)
    failed: Result<Z> = Err("bad")
    done: Result = Ok
    print(number)
    print(word)
    print(missing)
    print(values)
    print(answer)
    print(failed)
    print(done)
}
"#;
    assert_eq!(
        freed(source),
        "Some(2.5)\nSome(\"pear\")\nNone\nSome([1 2])\nOk(7)\nErr(\"bad\")\nOk\n"
    );
    let (dir, output) = build(source);
    assert!(output.status.success());
    let c = read_to_string(dir.path().join("target/.c/main/main.c")).unwrap();
    assert_eq!(c.matches("Option_write((Option){").count(), 4, "{c}");
    assert!(c.contains("Option_write((Option){number.tag"), "{c}");
    assert!(c.contains("? OPTION_SOME : OPTION_NONE"), "{c}");
    assert!(c.contains("RESULT_OK") && c.contains("RESULT_ERR"), "{c}");
    assert_eq!(c.matches("Result_write(").count(), 3, "{c}");
    assert!(
        !c.contains("write_Option_") && !c.contains("write_Result_"),
        "{c}"
    );
}

#[test]
fn options_and_results_print_inside_lists_and_text() {
    let source = r#"main {
    words: [Text?] = [Some("pear") None]
    numbers: [Z?] = [Some(1) None]
    answers: [Result<Z>] = [Ok(2) Err("bad")]
    nested: Result<Text?> = Ok(Some("hi"))
    print(words)
    print(numbers)
    print(answers)
    print("answer = {nested}")
}
"#;
    assert_eq!(
        freed(source),
        "[Some(\"pear\") None]\n[Some(1) None]\n[Ok(2) Err(\"bad\")]\nanswer = Ok(Some(\"hi\"))\n"
    );
}

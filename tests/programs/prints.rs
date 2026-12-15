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
        "math_printf(\"Point { x: %d y: %d }\", value.x, value.y);",
        "math_format(\"%t: %d\", name, b)",
        "math_printf(\"%d %d %d %d\\n\", int64_add(2, 3), int64_mul(a, 0), (int64_t)5, (int64_t)(-5));",
    ] {
        assert!(c.contains(line), "{line} is not in:\n{c}");
    }
    assert!(!c.contains("math_print_begin"), "{c}");
    let list = &c[c
        .find("static void write_Text_list(Array value) {\n")
        .unwrap()..];
    assert!(
        list.starts_with("static void write_Text_list(Array value) {\n    math_print_hold();"),
        "{c}"
    );
    let point = &c[c.find("static void write_Point(Point value) {\n").unwrap()..];
    assert!(
        point.starts_with("static void write_Point(Point value) {\n    math_printf("),
        "{c}"
    );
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

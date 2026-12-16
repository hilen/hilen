//! The ways out of a function before its end: `return`, and a `?` behind
//! a value, which passes an `Err` or a `None` up to the caller.

use std::{fs::read_to_string, process::Command};

use super::{build, error, run, stops};

#[test]
fn a_return_leaves_its_function_at_once() {
    let source = "first_big(xs: [I64], limit: I64) -> I64? {
    for x in xs {
        if x > limit {
            return Some(x)
        }
    }
    None
}

sign I64 {
    if a < 0 {
        return -1
    }
    if a == 0 {
        return 0
    }
    1
}

kind I64 = if a > 100 {
    return \"big\"
} else {
    \"small\"
}

greet Text {
    if a.is_empty {
        print(\"nobody\")
        return
    }
    print(a)
}

only_returns I64 {
    return a * 2
}

main {
    print(first_big([3 8 15], 5))
    print(first_big([3 8 15], 20))
    print(sign(-7))
    print(sign(0))
    print(sign(7))
    print(kind(500))
    print(kind(5))
    greet(\"\")
    greet(\"London\")
    print(only_returns(21))
    i = 0
    while true {
        i++
        if i > 3 {
            return
        }
        print(i)
    }
    print(\"never\")
}
";
    assert_eq!(
        run(source),
        "Some(8)\nNone\n-1\n0\n1\nbig\nsmall\nnobody\nLondon\n42\n1\n2\n3\n"
    );
}

#[test]
fn a_wrong_return_is_refused() {
    assert_eq!(
        error("f I64 -> I64 {\n    return\n}\n\nmain {\n}\n"),
        "main.hl:2:5: `f` must give an `I64`, so this `return` needs a value"
    );
    assert_eq!(
        error("f I64 -> I64 {\n    return true\n}\n\nmain {\n}\n"),
        "main.hl:2:12: an `I64` is needed here, but this is a `Bool`"
    );
    assert_eq!(
        error(
            "f I64 {\n    if a > 0 {\n        return 1\n    }\n    return true\n}\n\nmain {\n}\n"
        ),
        "main.hl:5:5: this `return` gives a `Bool`, but the one before it gives an `I64`"
    );
    assert_eq!(
        error("f I64 {\n    if a > 0 {\n        return 1\n    }\n    true\n}\n\nmain {\n}\n"),
        "main.hl:5:5: `f` ends with a `Bool`, but a `return` above gives an `I64`"
    );
    assert_eq!(
        error("main {\n    return 5\n}\n"),
        "main.hl:1:1: `main` can only give a `U8` exit code, end this line with `;` to discard the value"
    );
    assert_eq!(
        error("X = 1\nY = return\n\nmain {\n}\n"),
        "main.hl:2:5: expected a number, a name or `(`, found `return`"
    );
    assert_eq!(
        error("main {\n    return = 1\n}\n"),
        "main.hl:2:12: expected a number, a name or `(`, found `=`"
    );
}

#[test]
fn propagation_and_unwrapping_test_the_failure_case_directly() {
    let source = r#"number I64 -> I64? = if a > 0 { Some(a) } else { None }

checked I64 -> Result<I64> = if a > 0 { Ok(a) } else { Err("invalid") }

optional I64 -> I64? = Some(number(a)?)

required I64 -> Result<I64> = Ok(checked(a)?)

main {
    print(optional(1)!)
    print(required(2)!)
}
"#;
    let (dir, output) = build(source);
    assert!(
        output.status.success(),
        "{}",
        String::from_utf8_lossy(&output.stderr)
    );
    let c = read_to_string(dir.path().join("target/.c/main/main.c")).unwrap();
    assert!(!c.contains("if (!("), "{c}");
    assert_eq!(c.matches(".tag == OPTION_NONE)").count(), 2, "{c}");
    assert_eq!(c.matches(".tag == RESULT_ERR)").count(), 2, "{c}");
    assert!(c.contains("self->tag == RESULT_ERR"), "{c}");
}

#[test]
fn a_question_mark_passes_an_err_or_a_none_up() {
    let source =
        "half F64 -> Result<F64> = if a >= 0 { Ok(a / 2) } else { Err(\"{a} is below 0\") }

quarter F64 -> Result<F64> {
    first = half(a)?
    Ok(half(first)?)
}

eighth F64 -> Result<F64> {
    Ok(half(quarter(a)?)?)
}

first_word Text -> Text? {
    words = a.words
    if words.is_empty {
        return None
    }
    Some(words[0])
}

shout Text -> Text? = Some(first_word(a)? + \"!\")

check F64 -> Result {
    half(a)?
    Ok
}

main {
    print(quarter(8))
    print(quarter(-8))
    print(eighth(16))
    print(eighth(-1))
    print(shout(\"good morning\"))
    print(shout(\"\"))
    print(check(1))
    print(check(-1))
    print(half(5)? + 1)
    check(2)?
    print(half(-3)?)
    print(\"never\")
}
";
    let (printed, told) = stops(source);
    assert_eq!(
        printed,
        "Ok(2)\nErr(\"-8 is below 0\")\nOk(2)\nErr(\"-1 is below 0\")\nSome(\"good!\")\nNone\nOk\nErr(\"-1 is below 0\")\n3.5\n"
    );
    assert_eq!(told, "error: -3 is below 0\n");
}

#[test]
fn a_wrong_question_mark_is_refused() {
    let half = "half F64 -> Result<F64> = if a >= 0 { Ok(a / 2) } else { Err(\"low\") }\n\n";
    assert_eq!(
        error(&format!(
            "{half}f F64 -> F64 {{\n    half(a)?\n}}\n\nmain {{\n}}\n"
        )),
        "main.hl:4:12: this `?` passes an `Err` up, so `f` has to give a `Result`, but it gives an `F64`"
    );
    assert_eq!(
        error(&format!(
            "{half}f F64 -> F64? {{\n    Some(half(a)?)\n}}\n\nmain {{\n}}\n"
        )),
        "main.hl:4:17: this `?` passes an `Err` up, so `f` has to give a `Result`, but it gives a `F64?`"
    );
    assert_eq!(
        error("f I64 -> Result<I64> {\n    x: I64? = Some(a)\n    Ok(x?)\n}\n\nmain {\n}\n"),
        "main.hl:3:9: this `?` passes a `None` up, so `f` has to give an optional value, but it gives a `Result<I64>`"
    );
    assert_eq!(
        error("main {\n    x = 5\n    print(x?)\n}\n"),
        "main.hl:3:12: a `?` stands behind a `Result` or an optional value, but this is an `I64`"
    );
}

#[test]
fn main_accepts_optional_values_and_results_together() {
    let source = r#"main {
    x: I64? = Some(5)
    print(x?)
    print(read_folder(".")?.is_empty)
    missing: Text? = None
    print(missing?)
    print("never")
}
"#;
    let (printed, told) = stops(source);
    assert_eq!(printed, "5\nfalse\n");
    assert_eq!(told, "main.hl:6:18: `?` found `None`\n");
}

/// A way out in the middle of a value drops the values that were
/// computed already, and every local of the function.
#[test]
fn a_way_out_frees_every_list() {
    let source = "make I64 -> [I64] = [a a]

low I64 -> Result<[I64]> = if a > 0 { Ok([a]) } else { Err(\"low {a}\") }

both(x: [I64], y: [I64]) = x.count + y.count

sum I64 -> Result<I64> {
    kept = make(a)
    names = [\"a\" \"b\"]
    for name in names {
        if name == \"b\" {
            print(both(make(1), low(a)?) + kept.count + [make(2) low(a)?].count)
        }
    }
    Ok(both(make(1), low(a)?) + \"{make(3)} {low(a)?}\".count)
}

find [Text] -> Text? {
    for name in a + [\"z\"] {
        copy = [name.clone() name.clone()]
        if name == \"b\" {
            return Some(copy[0] + \"!\")
        }
    }
    None
}

main {
    print(sum(2))
    print(sum(0))
    print(find([\"a\" \"b\" \"c\"]))
    print(find([\"a\"]))
}
";
    let (dir, output) = build(source);
    assert!(
        output.status.success(),
        "{}",
        String::from_utf8_lossy(&output.stderr)
    );
    let program = Command::new(dir.path().join("target").join("main"))
        .env("HILEN_LISTS", "1")
        .output()
        .unwrap();
    assert!(program.status.success());
    assert_eq!(
        String::from_utf8(program.stdout).unwrap(),
        "7\nOk(12)\nErr(\"low 0\")\nSome(\"b!\")\nNone\n"
    );
    assert_eq!(
        String::from_utf8(program.stderr).unwrap(),
        "lists left: 0\n"
    );
}

const TYPED: &str = r#"Problem {
    message: Text
    line: I64
}

parse I64 -> Result<I64, Problem> {
    if a < 0 {
        return Err(Problem { message: "invalid {a}" line: 7 })
    }
    Ok(a)
}

check I64 -> Result<Void, Problem> {
    parse(a)?
    Ok
}
"#;

#[test]
fn typed_errors_move_through_different_success_types() {
    let source = format!(
        "{TYPED}main {{
    print(check(1))
    print(check(-2))
    print(parse(3)!)
    old: Result<I64, Text> = Ok(4)
    compact: Result<I64> = old
    print(compact)
}}"
    );
    assert_eq!(
        super::freed(&source),
        "Ok\nErr(Problem { message: \"invalid -2\" line: 7 })\n3\nOk(4)\n"
    );
}

#[test]
fn typed_errors_reach_main_and_unwrap() {
    let source = format!("{TYPED}main {{\n    check(-1)?\n}}");
    assert_eq!(
        stops(&source).1,
        "error: Problem { message: \"invalid -1\" line: 7 }\n"
    );
    let source = format!("{TYPED}main {{\n    print(parse(-1)!)\n}}");
    assert!(
        stops(&source)
            .1
            .contains("Err(Problem { message: \"invalid -1\" line: 7 })")
    );
}

#[test]
fn typed_errors_need_the_same_error_type() {
    let source = format!("{TYPED}other -> Result {{\n    check(-1)?\n    Ok\n}}\nmain {{}}");
    let reason = error(&source);
    assert!(
        reason.contains("passes a `Problem` error") && reason.contains("`Text`"),
        "{reason}"
    );
}

#[test]
fn typed_errors_reflect_both_types_and_keep_single_bindings() {
    let source = r"numeric T = T.type {
    Result(_ reason) reason == I64.type
    _ false
}

has_value T = T.type {
    Result(value) value {
        Some(_) true
        None false
    }
    _ false
}

main {
    failure: Result<Void, I64> = Err(42)
    success: Result<I64> = Ok(7)
    print(failure)
    print(numeric(failure))
    print(numeric(success))
    print(has_value(failure))
    print(has_value(success))
}
";
    assert_eq!(run(source), "Err(42)\ntrue\nfalse\nfalse\ntrue\n");
}

#[test]
fn typed_errors_propagate_in_a_generic_function() {
    let source = r#"discard<Value, Reason> Result<Value, Reason> -> Result<Void, Reason> {
    a?
    Ok
}

main {
    failure: Result<I64, [Text]> = Err(["bad" "input"])
    print(discard(failure))
    success: Result<Bool> = Ok(true)
    print(discard(success))
}
"#;
    assert_eq!(super::freed(source), "Err([\"bad\" \"input\"])\nOk\n");
}

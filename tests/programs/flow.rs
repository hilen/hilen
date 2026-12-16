//! `Bool`, its 2 values, the comparisons and the words of logic that give
//! one, and the 2 loops with `break` and `continue`.

use super::{error, folder, math, point_error, run, run_in, values};

#[test]
fn a_comparison_and_the_words_of_logic_give_a_bool() {
    assert_eq!(
        values(&[
            "true",
            "false",
            "1 < 2",
            "2 <= 1",
            "not true",
            "true and false",
            "false or true",
            "1 == 1 and 2 != 3",
            "true == false",
            "true != false",
            // `not` binds tighter than `and`, and `and` tighter than `or`.
            "not false and false",
            "true or false and false",
            "not 1 > 2",
        ]),
        [
            "true", "false", "true", "false", "false", "false", "true", "true", "false", "true",
            "false", "true", "true",
        ]
    );
}

#[test]
fn a_chain_of_comparisons_holds_when_each_pair_holds() {
    assert_eq!(
        values(&[
            "0 <= 0.5 < 1",
            "0 <= 2 < 1",
            "1 < 2 < 3 < 4",
            "1 < 3 < 2 < 4",
            "4 > 3 >= 3 > 2"
        ]),
        ["true", "false", "true", "false", "true"]
    );
}

/// The right value of `and` and `or` runs only when the left one does not
/// tell the answer. A chain computes each value once and stops at the
/// first pair that does not hold.
#[test]
fn logic_and_a_chain_compute_only_what_they_need() {
    let source = r"loud R {
    print(a)
    a > 0
}

count R {
    print(a)
    a
}

main {
    print(false and loud(1))
    print(true or loud(2))
    print(true and loud(3))
    print(5 < count(4) < 10)
    print(0 < count(5) < count(6))
    print(5 < count(1) < count(9))
}
";
    assert_eq!(
        run(source),
        "false\ntrue\n3\ntrue\n4\nfalse\n5\n6\ntrue\n1\nfalse\n"
    );
}

#[test]
fn a_bool_is_a_value_like_a_number() {
    let source = r"Light {
    on: Bool
    level: R
}

Light {
    bright = on and level > 5
}

positive R = a > 0

both(x: Bool, y: Bool) -> Bool = x and y

DEBUG = false

main {
    done = false
    print(done)
    done = 3 > 2
    print(done)
    flag: Bool = positive(-1)
    print(flag)
    light = Light { on: true level: 7 }
    print(light)
    print(light.bright)
    print(both(true, positive(2)))
    print(DEBUG)
    if done and not flag {
        print(1)
    }
}
";
    assert_eq!(
        run(source),
        "false\ntrue\nfalse\nLight { on: true level: 7 }\ntrue\ntrue\nfalse\n1\n"
    );
}

/// A library that gives a `Bool` writes `Bool` into its export, and a
/// function with a loop works through the export.
#[test]
fn a_library_gives_a_bool_and_a_loop() {
    let numbers = "positive R = a > 0

sum_to R {
    total = 0
    for i = 1..=a {
        total += i
    }
    total
}
";
    let app = "main {\n    print(positive(2) and not positive(-2))\n    print(sum_to(4))\n}\n";
    let dir = folder(&[
        ("geo/math.toml", "[package]\nname = \"geo\"\n"),
        ("geo/numbers.math", numbers),
        ("geo/export.math", "positive\nsum_to\n"),
        (
            "app/math.toml",
            "[package]\nname = \"app\"\n\n[dependencies]\ngeo = { path = \"../geo\" }\n",
        ),
        ("app/main.math", app),
    ]);
    assert_eq!(run_in(&dir, "app"), "true\n10\n");
    let output = math(&dir, &["export", "geo"]);
    let export = String::from_utf8(output.stdout).unwrap();
    assert!(
        export.starts_with("positive R -> Bool = a > 0\n"),
        "{export}"
    );
}

#[test]
fn a_while_runs_while_its_condition_holds() {
    let source = r"is_prime R {
    prime = a >= 2
    d = 2
    while d * d <= a and prime {
        if a / d == floor(a / d) {
            prime = false
        }
        d++
    }
    prime
}

main {
    n = 1
    while n < 100 {
        n = n * 2
    }
    print(n)
    while n < 0 {
        print(0)
    }
    for i = 1..=20 {
        if is_prime(i) {
            print(i)
        }
    }
}
";
    assert_eq!(run(source), "128\n2\n3\n5\n7\n11\n13\n17\n19\n");
}

#[test]
fn a_for_counts_from_its_first_end_to_its_last_one() {
    let source = r"main {
    total = 0
    for i = 1..=10 {
        total += i
    }
    print(total)
    for i = 3..=1 {
        print(i)
    }
    for i = 1..=2.5 {
        print(i)
    }
    for i = -1..=0 {
        print(i)
    }
    n = 3
    steps = 0
    for i = 1..=n {
        n = 10
        steps++
    }
    print(steps)
    for i = 7..=7 {
        print(i)
    }
}
";
    assert_eq!(run(source), "55\n1\n2\n-1\n0\n3\n7\n");
}

#[test]
fn break_and_continue_act_on_the_innermost_loop() {
    let source = r"main {
    found = 0
    for i = 2..=100 {
        if i * i > 50 {
            found = i
            break
        }
    }
    print(found)
    odd = 0
    for i = 1..=10 {
        if i / 2 == floor(i / 2) {
            continue
        }
        odd += i
    }
    print(odd)
    pairs = 0
    for i = 1..=3 {
        for j = 1..=3 {
            if j > i {
                break
            }
            pairs++
        }
    }
    print(pairs)
    k = 0
    seen = 0
    while k < 5 {
        k++
        if k == 3 {
            continue
        }
        seen += k
    }
    print(seen)
    for i = 1..=3 {
        print(i)
        break
        print(99)
    }
}
";
    assert_eq!(run(source), "8\n25\n6\n12\n1\n");
}

#[test]
fn a_wrong_bool_is_refused() {
    let main = |lines: &str| point_error(&format!("main {{\n{lines}}}\n"));
    assert_eq!(
        main("    print(1 < true)\n"),
        "main.math:4:15: a number is needed here, but this is a `Bool`"
    );
    assert_eq!(
        main("    print(true < false)\n"),
        "main.math:4:11: a number is needed here, but this is a `Bool`"
    );
    assert_eq!(
        main("    print(true == 1)\n"),
        "main.math:4:19: a `Bool` is needed here, but this is a `Z`"
    );
    assert_eq!(
        main("    print(not 1.5)\n"),
        "main.math:4:15: a `Bool` is needed here, but this is an `R`"
    );
    assert_eq!(
        main("    print(1 and true)\n"),
        "main.math:4:11: a `Bool` is needed here, but this is a `Z`"
    );
    assert_eq!(
        main("    print(true + 1)\n"),
        "main.math:4:16: `+` is not defined for a `Bool` and a `Z`"
    );
    assert_eq!(
        main("    print(true.x)\n"),
        "main.math:4:16: a `Bool` has no fields"
    );
    assert_eq!(
        error("Bool {\n    on: R\n}\n"),
        "main.math:1:1: `Bool` is built in and cannot be defined"
    );
    assert_eq!(
        error("Bool {\n    flip = not self\n}\n"),
        "main.math:1:1: `Bool` is built in and gets no methods"
    );
}

#[test]
fn a_wrong_loop_is_refused() {
    let main = |lines: &str| error(&format!("main {{\n{lines}}}\n"));
    assert_eq!(
        main("    break\n"),
        "main.math:2:5: `break` stands only inside a loop"
    );
    assert_eq!(
        main("    if 1 < 2 {\n        continue\n    }\n"),
        "main.math:3:9: `continue` stands only inside a loop"
    );
    assert_eq!(
        main("    while 1 {\n        print(1)\n    }\n"),
        "main.math:2:11: a `Bool` is needed here, but this is a `Z`"
    );
    assert_eq!(
        main("    for i = true..3 {\n        print(i)\n    }\n"),
        "main.math:2:13: the end of a range is a number, but this is a `Bool`"
    );
    assert_eq!(
        main("    for i = 1..3 {\n        i = 5\n    }\n"),
        "main.math:3:9: `i` is the counter of its loop and cannot change"
    );
    assert_eq!(
        main("    for i = 1..3 {\n        i++\n    }\n"),
        "main.math:3:9: `i` is the counter of its loop and cannot change"
    );
    assert_eq!(
        main("    i = 0\n    for i = 1..3 {\n        print(i)\n    }\n"),
        "main.math:3:9: `i` is already defined in this function"
    );
    assert_eq!(
        main("    for i = 1..3 {\n        print(i)\n    }\n    print(i)\n"),
        "main.math:5:11: unknown name `i`"
    );
    assert_eq!(
        main("    for i = 1..3 {\n        i\n    }\n"),
        "main.math:3:9: a loop gives no value, end this line with `;`"
    );
    assert_eq!(
        main("    for I = 1..3 {\n        print(I)\n    }\n"),
        "main.math:2:9: `I` is declared in a function, so it is written in small letters, like `i`"
    );
}

#[test]
fn a_range_includes_its_end_only_with_equals() {
    let source = "main {
    for i = 1..3 {
        print(i)
    }
    for i in 1..=3 {
        print(i)
    }
    for i = 4..4 {
        print(i)
    }
    for i in 4..2 {
        print(i)
    }
    for i = 4..=4 {
        print(i)
    }
}
";
    assert_eq!(run(source), "1\n2\n1\n2\n3\n4\n");
}

#[test]
fn a_range_keeps_its_end_and_continue_advances_the_counter() {
    let source = "main {
    end = 4
    for i in 1..end {
        end = 1
        if i == 2 {
            continue
        }
        print(i)
    }
    for i: U8 = 254..=255 {
        print(i)
        continue
    }
}
";
    assert_eq!(run(source), "1\n3\n254\n255\n");
}

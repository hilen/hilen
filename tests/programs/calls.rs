//! A call that takes no value is written by what it gives: with no `()` for
//! a value, like a field is read, and with `()` for nothing. Explicit code
//! writes `()` on every call, which works the same.

use super::{error, freed, run};

#[test]
fn the_counter_program_runs() {
    assert_eq!(
        run(r"Counter {
    count: R
    step: R
}

Counter {
    stepped {
        count += step
        count
    }

    bump {
        stepped;
    }

    doubled = 2 * count

    next -> Counter {
        copy = self
        copy.bump()
        copy
    }
}

main {
    c = Counter { count: 0 step: 5 }
    c.bump()
    print(c.count)
    print(c.doubled)
    print(c.next.count)
    print(c.count)
}
"),
        "5\n10\n10\n5\n"
    );
}

#[test]
fn a_call_that_gives_a_value_has_no_brackets() {
    let source = r"Counter { count: R }

Counter {
    bump { count = count + 1 }
    peek { count }
    bump_and_peek { bump() peek }
}

zero { 0.0 }
hello { print(7) }

main {
    c = Counter { count: zero }
    c.bump()
    print(c.peek)
    print(c.bump_and_peek)
    print(c.count)
    hello()
}
";
    assert_eq!(run(source), "1\n2\n2\n7\n");
}

/// A struct with a method of each kind, and a function of each kind.
const COUNTER: &str = "Counter { count: R }
Counter {
    bump { count = count + 1 }
    peek { count }
}
zero { 0.0 }
hello { print(7) }
";

/// The error of `line` in a `main` behind `COUNTER`, which is line 10 then.
fn refused(line: &str) -> String {
    error(&format!(
        "{COUNTER}main {{\n    c = Counter {{ count: 0 }}\n    {line}\n}}\n"
    ))
}

#[test]
fn a_call_in_the_wrong_form_is_refused() {
    assert_eq!(
        refused("print(c.peek(1))"),
        "main.math:10:13: wrong number of arguments for `peek`: 0 needed, 1 given"
    );
    assert_eq!(
        refused("c.bump"),
        "main.math:10:7: `bump` gives no value, so it is called with `()`"
    );
    assert_eq!(
        refused("print(zero(1))"),
        "main.math:10:11: wrong number of arguments for `zero`: 0 needed, 1 given"
    );
    assert_eq!(
        refused("hello"),
        "main.math:10:5: `hello` gives no value, so it is called with `()`"
    );
    assert_eq!(
        refused("print(c.zero)"),
        "main.math:10:13: `Counter` has no field and no method `zero`"
    );
    assert_eq!(
        refused("print(print)"),
        "main.math:10:11: unknown name `print`"
    );
}

#[test]
fn a_method_read_like_a_field_cannot_have_the_name_of_a_field() {
    assert_eq!(
        error(&format!("{COUNTER}Counter {{\n    count {{ 1 }}\n}}\n")),
        "main.math:9:5: `Counter` has a field `count`, a method that is called with no `()` cannot have its name"
    );
    // A method that takes a value is called with `()`, so it is no clash.
    let source = format!(
        "{COUNTER}Counter {{\n    count R {{ count * a }}\n}}\n\nmain {{\n    c = Counter {{ count: 3 }}\n    print(c.count(2))\n    print(c.count)\n}}\n"
    );
    assert_eq!(run(&source), "6\n3\n");
}

#[test]
fn a_call_with_no_brackets_can_change_its_struct() {
    let source = "Counter { count: R }
Counter {
    next { count = count + 1 count }
}
";
    let run_with = |lines: &str| format!("{source}main {{\n{lines}}}\n");
    assert_eq!(
        run(&run_with(
            "    c = Counter { count: 0 }\n    print(c.next)\n    print(c.next)\n"
        )),
        "1\n2\n"
    );
}

#[test]
fn a_parameter_is_a_copy_the_function_can_change() {
    let source = "Point {
    x: R
    tags: [Z]
}

Point {
    moved Point {
        a.x = 10
        a.tags.append(9)
        a
    }
}

Counter { count: R }
Counter { bump { count += 1 } }

bumped Counter -> Counter {
    a.bump()
    a
}

grow [Z] -> Z {
    a.append(4)
    a = [7 8]
    a.append(5)
    a.count
}

early [Z] -> Z {
    a.append(1)
    if a.count > 2 {
        return a.count
    }
    0
}

loud Text -> Text {
    a = a + \"!\"
    a
}

main {
    p = Point { x: 1 tags: [1] }
    print(p.moved(p))
    print(p)
    c = Counter { count: 0 }
    print(bumped(c))
    print(c)
    xs = [1 2 3]
    print(grow(xs))
    print(early(xs))
    print(xs)
    t = \"hi\"
    print(loud(t))
    print(t)
    ys = [[1 2] [3 4]]
    print(ys.map(a.pop()))
    print(ys)
}
";
    assert_eq!(
        freed(source),
        "Point { x: 10 tags: [1 9] }\nPoint { x: 1 tags: [1] }\nCounter { count: 1 }\nCounter { count: 0 }\n3\n4\n[1 2 3]\nhi!\nhi\n[Some(2) Some(4)]\n[[1 2] [3 4]]\n"
    );
}

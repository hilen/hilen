//! A plain value where an `Option` of its type is wanted becomes its
//! `Some` on its own.

use super::{error, run};

#[test]
fn a_value_becomes_the_some_of_the_option_its_place_wants() {
    let source = r#"Note {
    text: Text?
}

half F64 -> F64? = if a >= 0 { a / 2 } else { None }

first [I64] -> I64? {
    if a.is_empty {
        return None
    }
    return a[0]
}

named I64? -> Text? {
    a {
        Some(n) "number {n}"
        None None
    }
}

shown F64? = a.value_or(-1)

main {
    x: F64? = 5
    print(x)
    print(half(8))
    print(half(-8))
    print(first([4 5]))
    print(first([]))
    print(named(7))
    print(named(None))
    print(shown(2))
    note = Note { text: "hi" }
    print(note)
    note.text = None
    print(note)
    note.text = "again"
    print(note.text)
    kept: I64? = Some(3)
    print(kept)
    either: I64? = if x.value_or(0) > 1 { 1 } else { None }
    print(either)
}
"#;
    assert_eq!(
        run(source),
        "Some(5)\nSome(4)\nNone\nSome(4)\nNone\nSome(\"number 7\")\nNone\n2\nNote { text: Some(\"hi\") }\nNote { text: None }\nSome(\"again\")\nSome(3)\nSome(1)\n"
    );
}

#[test]
fn a_value_of_another_type_is_not_wrapped() {
    assert_eq!(
        error("f Text? = a.value_or(\"\")\n\nmain {\n    print(f(5))\n}\n"),
        "main.hl:4:13: a `Text?` is needed here, but this is an `I64`"
    );
}

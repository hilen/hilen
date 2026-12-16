//! The `!` behind a value, which gives what its `Some` or its `Ok` holds
//! and stops the program on a `None` or an `Err`.

use super::{error, freed, run, stops};

const HALF: &str =
    "half F64 -> Result<F64> = if a >= 0 { Ok(a / 2) } else { Err(\"{a} is below 0\") }\n\n";

/// A `!` stands behind a call, a local, a field, another `!`, in a
/// function written in place and in the value of a constant. Every list
/// and text it reads or drops is freed.
#[test]
fn an_exclamation_gives_what_the_some_or_the_ok_holds() {
    let source = format!(
        "{HALF}words I64 -> [Text]? = if a > 0 {{ Some([\"a\" \"bc\"]) }} else {{ None }}

save Text -> Result = if a == \"\" {{ Err(\"no name\") }} else {{ Ok }}

QUARTER = half(half(1)!)!

Named {{
    nick: Text?
}}

main {{
    print(half(8)!)
    print(half(half(16)!)! + 1)
    kept = words(2)
    print(kept!)
    print(kept![1].count)
    print(words(1)!.count)
    sizes: [F64] = [2 6]
    print(sizes.map(half(a)!))
    print(QUARTER)
    named = Named {{ nick: Some(\"far\") }}
    print(named.nick!)
    save(\"x\")!
}}
"
    );
    assert_eq!(
        freed(&source),
        "4\n5\n[\"a\" \"bc\"]\n2\n2\n[1 3]\n0.25\nfar\n"
    );
}

/// The type of the place tells the `T` of a call, like with a `?`.
#[test]
fn an_exclamation_takes_the_type_of_its_place() {
    let source = "Point {
    x: F64
    y: F64
}

main {
    p: Point = from_json(`{\"x\": 1, \"y\": 2}`)!
    print(p)
}
";
    assert_eq!(run(source), "Point { x: 1 y: 2 }\n");
}

#[test]
fn an_exclamation_on_a_none_stops_the_program_at_its_place() {
    let (printed, told) = stops(
        "first [I64] -> I64? = if a.count > 0 { Some(a[0]) } else { None }

main {
    print(first([7])!)
    print(first([])!)
    print(\"never\")
}
",
    );
    assert_eq!(printed, "7\n");
    assert_eq!(told, "main.hl:5:20: `!` found `None`\n");
}

#[test]
fn an_exclamation_on_an_err_stops_the_program_with_the_err() {
    let (printed, told) = stops(&format!(
        "{HALF}main {{\n    print(half(2)!)\n    print(half(-3)!)\n    print(\"never\")\n}}\n"
    ));
    assert_eq!(printed, "1\n");
    assert_eq!(told, "main.hl:5:19: `!` found Err(\"-3 is below 0\")\n");
}

/// The checker knows an option of reflection, so it decides its `!`.
#[test]
fn an_exclamation_on_a_value_of_reflection_is_decided_by_the_checker() {
    let source = |case: &str| {
        format!(
            "Move {{
    Step(F64)
    Turn(F64)
}}

main {{
    Move.type {{
        Enum(info) print(info.case(\"{case}\")!.name)
        _ {{}}
    }}
}}
"
        )
    };
    assert_eq!(run(&source("Turn")), "Turn\n");
    assert_eq!(error(&source("Jump")), "main.hl:8:43: `!` found `None`");
}

#[test]
fn an_exclamation_behind_a_value_of_no_option_and_no_result_is_refused() {
    assert_eq!(
        error("main {\n    x = 5\n    print(x!)\n}\n"),
        "main.hl:3:12: a `!` stands behind a `Result` or an optional value, but this is an `I64`"
    );
}

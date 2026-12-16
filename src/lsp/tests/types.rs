//! The types the server reads from operators, from a bare call in a method,
//! from the standard library and from written numbers.

use super::{alone, full, index, local, marked, method, symbol};
use crate::lsp::{
    index::{Role, Symbol, Ty},
    known::{Home, Known},
    shelf::books,
};

/// A struct with operators, and a number left of it.
const VECTOR: &str = "V { x: F64 y: F64 }

V {
    + V { V { x: x + a.x y: y + a.y } }
    * F64 { V { x: x * a y: y * a } }
    * V { x * a.x + y * a.y }
    - { V { x: -x y: -y } }
    size { self * self }
}

F64 {
    * V { a * self }
}

main {
    a = V { x: 1 y: 2 }
    sum = a + a
    dot = a * a
    scaled = a * 2
    left = 2 * a
    turned = -a
    mixed = -a + a * 2 * (dot + 1)
    print(sum.size)
}
";

#[test]
fn an_operator_gives_the_type_of_its_method() {
    let index = index(VECTOR);
    // `main` is the 7th function, after the 5 methods of `V` and the 1 of `F64`.
    let describe = |name: &str| alone(&index).describe(&local(6, name), VECTOR).unwrap();
    assert_eq!(describe("sum"), "sum: V");
    assert_eq!(describe("dot"), "dot: F64");
    assert_eq!(describe("scaled"), "scaled: V");
    assert_eq!(describe("left"), "left: V");
    assert_eq!(describe("turned"), "turned: V");
    assert_eq!(describe("mixed"), "mixed: V");
    assert_eq!(symbol(&index, VECTOR, "size)", 0), method("V", "size"));
    // In a method of `F64` the `self` is a number, and an operator is no name.
    assert_eq!(
        marked(&index, VECTOR, Role::Function),
        ["size", "main", "print", "size"]
    );
}

#[test]
fn a_bare_call_in_a_method_is_the_function_when_only_its_count_fits() {
    let source = "Wrap { v: F64 }\n\ndouble F64 { 2 * a }\n\nWrap {\n    double { double(v) }\n    twice { double }\n}\n";
    let index = index(source);
    assert_eq!(
        symbol(&index, source, "double(v)", 0),
        Symbol::Function("double".to_string())
    );
    assert_eq!(
        symbol(&index, source, "double }", 0),
        method("Wrap", "double")
    );
}

/// Inside the method `exp` of `C` the call `exp(r)` is the function of the
/// C library: the method takes no value. No method of the library has its
/// result written, each is read from its body.
#[test]
fn the_standard_library_reads_its_own_names() {
    let complex = &books()[2];
    let call = symbol(&complex.index, &complex.text, "exp(r)", 0);
    assert_eq!(call, Symbol::Function("exp".to_string()));
    let (home, _) = Known::new(&complex.index, books())
        .definition(&call)
        .unwrap();
    assert_eq!(home, Home::Library(1));
    assert_eq!(
        symbol(&complex.index, &complex.text, "whole(a) }", 0),
        method("C", "whole")
    );
    let known = Known::new(&complex.index, books());
    let describe = |name: &str| known.describe(&method("C", name), &complex.text).unwrap();
    assert_eq!(describe("conj"), "conj -> C");
    assert_eq!(describe("arg"), "arg -> F64");
    assert_eq!(describe("exp"), "exp -> C");
    assert_eq!(describe("log"), "log -> C");
    // `whole` calls itself, and `formula` calls methods below and above it.
    assert_eq!(describe("whole"), "whole F64 -> C");
    assert_eq!(describe("formula"), "formula C -> C");
    // The operators too: every one of them gives a `C`.
    let operators = complex
        .index
        .functions
        .iter()
        .filter(|item| item.name.len() == 1)
        .map(|item| item.result.as_ref().map(Ty::written))
        .collect::<Vec<_>>();
    assert_eq!(operators.len(), 16);
    assert!(
        operators
            .iter()
            .all(|result| result.as_deref() == Some("C")),
        "{operators:?}"
    );
}

/// A written number has the type its function settles for it, so a name
/// that starts as `0` and gets a real later is a real.
#[test]
fn a_written_number_has_the_type_its_function_gives_it() {
    let source = "takes U8 = a

main {
    total = 0
    total += 0.5
    count = 0
    count++
    byte = 7
    print(takes(byte))
    reals = [1 2.5]
    half: F32 = 0.5
    print(half)
}
";
    let index = full(source);
    let known = Known::new(&index, books());
    let describe = |name: &str| {
        let local = Symbol::Local {
            function: 1,
            name: name.to_string(),
        };
        known.describe(&local, source).unwrap()
    };
    assert_eq!(describe("total"), "total: F64");
    assert_eq!(describe("count"), "count: I64");
    assert_eq!(describe("byte"), "byte: U8");
    assert_eq!(describe("reals"), "reals: [F64]");
    assert_eq!(describe("half"), "half: F32");
    assert_eq!(marked(&index, source, Role::Number).len(), 7);
}

#[test]
fn a_value_behind_an_exclamation_has_the_type_its_some_or_its_ok_holds() {
    let source = "half F64 -> Result<F64> = Ok(a / 2)

main {
    whole = half(4)!
    home = env(\"HOME\")!
    letters = env(\"HOME\")!.count
}
";
    let index = full(source);
    let known = Known::new(&index, books());
    let describe = |name: &str| {
        let local = Symbol::Local {
            function: 1,
            name: name.to_string(),
        };
        known.describe(&local, source).unwrap()
    };
    assert_eq!(describe("whole"), "whole: F64");
    assert_eq!(describe("home"), "home: Text");
    assert_eq!(describe("letters"), "letters: I64");
}

#[test]
fn cli_fields_expose_their_parsed_types() {
    let source = "Args {\n    host: Named<Text> = \"local\"\n    recursive: Flag\n}\n\nmain {\n    options: Args = cli()?\n    target = options.host\n    deep = options.recursive\n}\n";
    let index = full(source);
    let known = Known::new(&index, books());
    assert_eq!(
        known.describe(&local(0, "target"), source).unwrap(),
        "target: Text"
    );
    assert_eq!(
        known.describe(&local(0, "deep"), source).unwrap(),
        "deep: Bool"
    );
}

#[test]
fn cli_direct_field_keeps_its_type() {
    let source =
        "Args { repo: Text }\n\nmain {\n    repo = cli<Args>()?.repo\n    print(repo)\n}\n";
    let index = full(source);
    let known = Known::new(&index, books());
    assert_eq!(
        known.describe(&local(0, "repo"), source).unwrap(),
        "repo: Text"
    );
}

use tempfile::tempdir;

use super::*;
use crate::{
    ast,
    check::{Used, World, check},
    error::Origin,
    lexer::lex,
    library::standard,
    parser::parse,
};

/// How many calls each function a build makes has when it goes into
/// the object file, by its symbol. `header` is the header of a library
/// `geo` the program uses, and `ready_std` says the standard library
/// comes from its object file.
fn checked(source: &str, header: Option<&str>, ready_std: bool) -> Program {
    let mut program = ast::Program::default();
    standard(&mut program).unwrap();
    if let Some(header) = header {
        parse(
            header,
            lex(header, Origin::Header(0)).unwrap(),
            &mut program,
        )
        .unwrap();
    }
    parse(source, lex(source, Origin::Program).unwrap(), &mut program).unwrap();
    let libraries = [Used {
        name: "geo".to_string(),
        uses: Vec::new(),
    }];
    let world = World {
        libraries: &libraries,
        uses: if header.is_some() { &[0] } else { &[] },
        ready_std,
        ..World::PROGRAM
    };
    check(&program, &world).unwrap()
}

fn calls_of(source: &str, header: Option<&str>, ready_std: bool) -> HashMap<String, usize> {
    let program = checked(source, header, ready_std);
    let mut found = HashMap::new();
    compile_watched(&program, false, None, |function, code| {
        let count = code
            .layout
            .blocks()
            .flat_map(|block| code.layout.block_insts(block))
            .filter(|inst| code.dfg.insts[*inst].opcode().is_call())
            .count();
        found.insert(function.symbol.clone(), count);
    })
    .unwrap();
    found
}

/// A program of 3 functions, the last one too big to be taken into
/// `main`. `factor` is a number in the big one.
fn three(factor: u32) -> String {
    let terms: Vec<String> = (1..=30).map(|at| format!("a * {at}")).collect();
    format!(
        "one R = a + 1\nbig R = {factor} * a + {}\nmain {{\n    print(one(1))\n    print(big(1))\n    print(3 + 4i)\n}}\n",
        terms.join(" + ")
    )
}

#[test]
fn a_function_is_compiled_once_and_then_taken_from_its_kept_code() {
    let dir = tempdir().unwrap();
    let kept = Kept {
        folder: dir.path(),
        stamp: "test",
    };
    let entries = || dir.path().read_dir().unwrap().count();
    let build = |source: &str| compile(&checked(source, None, true), false, Some(&kept)).unwrap();
    let first = build(&three(2));
    // The build compiled its 3 functions and kept the code of each.
    assert!(first.stored);
    assert_eq!(entries(), 3);
    // The same program again: nothing is compiled, and the object file
    // from the kept code is the same, byte for byte.
    let second = build(&three(2));
    assert!(!second.stored);
    assert_eq!(entries(), 3);
    assert_eq!(second.object, first.object);
    // A change in the big function compiles that 1 function. `main`
    // calls it and did not take its body in, so `main` is not new.
    let changed = build(&three(5));
    assert!(changed.stored);
    assert_eq!(entries(), 4);
    assert_ne!(changed.object, first.object);
    // A change in the small function compiles it and `main`, which
    // has its body in it.
    let small = build(&three(5).replace("one R = a + 1", "one R = a + 7"));
    assert!(small.stored);
    assert_eq!(entries(), 6);
    // Another compiler takes nothing of this one.
    let other = Kept {
        folder: dir.path(),
        stamp: "other",
    };
    assert!(
        compile(&checked(&three(2), None, true), false, Some(&other))
            .unwrap()
            .stored
    );
    assert_eq!(entries(), 9);
}

/// The texts of a function name its kept code, so a function that only
/// prints another text is compiled again and never runs its old code.
#[test]
fn a_function_that_prints_another_text_is_compiled_again() {
    let dir = tempdir().unwrap();
    let kept = Kept {
        folder: dir.path(),
        stamp: "test",
    };
    let build = |source: &str| compile(&checked(source, None, true), false, Some(&kept)).unwrap();
    let source = |word: &str| {
        format!(
            "Ticket {{\n    number: Z\n}}\n\nTicket {{\n    show {{\n        print(\"{word} {{number}}\")\n    }}\n}}\n\nmain {{\n    t = Ticket {{ number: 7 }}\n    t.show()\n}}\n"
        )
    };
    let first = build(&source("one"));
    let second = build(&source("two"));
    assert!(second.stored);
    assert_ne!(second.object, first.object);
}

fn calls(source: &str) -> HashMap<String, usize> {
    calls_of(source, None, false)
}

#[test]
fn a_small_function_of_a_library_costs_no_call() {
    let header = "Point { x: R y: R }
Point {
    + Point -> Point = Point { x: x + a.x y: y + a.y }
    far R -> R { self = .. }
}
double R -> R = 2 * a
big R -> R { .. }
";
    let small = "main {\n    p = Point { x: 1 y: 2 }\n    q = p + p\n    print(double(q.x))\n}\n";
    let calls = calls_of(small, Some(header), true);
    // Only the call that prints is left: the `+` and `double` of the
    // library are in `main` as their bodies.
    assert_eq!(calls["math_fn_main"], 1);
    // The build makes `main` and nothing of the library.
    assert_eq!(calls.len(), 1);
    // A function whose code only the library file holds stays a call.
    let hidden = "main {\n    print(big(1))\n    p = Point { x: 1 y: 2 }\n    print(p.far(1))\n}\n";
    let calls = calls_of(hidden, Some(header), true);
    assert_eq!(calls["math_fn_main"], 4);
    assert_eq!(calls.len(), 1);
}

#[test]
fn the_standard_library_is_not_made_again_when_its_object_file_is_ready() {
    let source = "main {\n    z = 3 + 4i\n    w = z + z\n    print(w.r)\n}\n";
    let ready = calls_of(source, None, true);
    assert_eq!(ready["math_fn_main"], 1);
    assert_eq!(ready.len(), 1);
    // Without the object file the build makes the standard library too.
    assert!(calls_of(source, None, false).len() > 10);
}

#[test]
fn a_sign_of_a_struct_costs_no_call() {
    let calls = calls("main {\n    z = 3 + 4i\n    w = z + z\n    print(w.r)\n}\n");
    // Only the call that prints is left.
    assert_eq!(calls["math_fn_main"], 1);
}

#[test]
fn a_small_function_goes_into_a_small_function() {
    let source = "double R = 2 * a\nfour R = double(double(a))\nmain {\n    print(four(3))\n}\n";
    let calls = calls(source);
    assert_eq!(calls["math_fn_four"], 0);
    assert_eq!(calls["math_fn_main"], 1);
}

#[test]
fn a_function_that_calls_itself_keeps_that_call() {
    let source = "factorial R = if a <= 1 { 1 } else { a * factorial(a - 1) }\nmain {\n    print(factorial(5))\n}\n";
    let calls = calls(source);
    assert_eq!(calls["math_fn_factorial"], 1);
    // The first step of the function is in `main`, the next one is the
    // call, and the other call prints.
    assert_eq!(calls["math_fn_main"], 2);
}

#[test]
fn a_big_function_stays_a_call() {
    let terms: Vec<String> = (1..=30).map(|at| format!("a * {at}")).collect();
    let source = format!(
        "big R = {}\nmain {{\n    print(big(2))\n}}\n",
        terms.join(" + ")
    );
    let calls = calls(&source);
    assert_eq!(calls["math_fn_main"], 2);
}

use super::{error, run};

#[test]
fn a_name_of_the_standard_library_cannot_be_defined() {
    let taken = "belongs to the standard library, a program cannot define it";
    assert_eq!(error("PI = 3\n"), format!("main.math:1:1: `PI` {taken}"));
    assert_eq!(error("C {}\n"), format!("main.math:1:1: `C` {taken}"));
    assert_eq!(
        error("sin R {\n    a\n}\n"),
        format!("main.math:1:1: `sin` {taken}")
    );
    assert_eq!(
        error("C {\n    abs {\n        1\n    }\n}\n"),
        format!("main.math:2:5: the method `abs` of `C` {taken}")
    );
    assert_eq!(
        error("C {\n    + C {\n        a\n    }\n}\n"),
        format!("main.math:2:5: `+` for these types {taken}")
    );
    assert_eq!(
        error("cot R\n"),
        "main.math:1:1: `cot` needs a body, a C function stands in a block like `import C <math.h> { cot R -> R }`"
    );
}

/// 6 digits behind the point, so the last digits of a C library that
/// rounds another way do not show.
const ROUND: &str = "near R { floor(a * 1000000 + 0.5) / 1000000 }
";

#[test]
fn the_functions_of_the_c_library_are_there() {
    let source = r"main {
    print(sqrt(16))
    print(floor(2.7))
    print(floor(-2.5))
    print(near(sin(PI / 2)))
    print(cos(0))
    print(exp(0))
    print(log(1))
    print(atan2(0, 1))
    print(near(atan2(1, 1) * 4 / PI))
}
";
    assert_eq!(
        run(&format!("{ROUND}{source}")),
        "4\n2\n-3\n1\n1\n1\n0\n0\n1\n"
    );
}

#[test]
fn the_number_functions_are_there() {
    let source = r"main {
    print(round(2.5))
    print(round(-2.5))
    print(round(2.4))
    print(ceil(2.1))
    print(ceil(-2.1))
    print(trunc(2.7))
    print(trunc(-2.7))
    print(near(tan(PI / 4)))
    print(near(asin(1) * 2 / PI))
    print(near(acos(0) * 2 / PI))
    print(near(atan(1) * 4 / PI))
    print(sinh(0))
    print(cosh(0))
    print(near(tanh(100)))
    print(near(log2(1024)))
    print(near(log10(0.001)))
}
";
    assert_eq!(
        run(&format!("{ROUND}{source}")),
        "3\n-3\n2\n3\n-2\n2\n-2\n1\n1\n1\n1\n0\n1\n1\n10\n-3\n"
    );
}

#[test]
fn abs_min_and_max_work_for_each_number_type() {
    let source = r"main {
    print(abs(-3))
    print(abs(2.5))
    print(abs(-2.5))
    i: I8 = -5
    print(abs(i))
    print(min(3, 8))
    print(max(3, 8))
    print(min(-1.5, 2))
    print(max(2.5, 1.5))
    u: U8 = 200
    print(max(u, 7))
    print([4 5 3].fold(0, max(a, b)))
}
";
    assert_eq!(run(source), "3\n2.5\n2.5\n5\n3\n8\n-1.5\n2.5\n200\n5\n");
}

#[test]
fn random_gives_numbers_that_seed_repeats() {
    let source = r"main {
    seed(1)
    x = random
    y = random
    seed(1)
    print(x == random and y == random)
    print(x != y)
    print(0 <= x < 1 and 0 <= y < 1)
    seed(2)
    print(x != random)
    total = 0.0
    for i = 1..=1000 {
        total += random
    }
    print(400 < total < 600)
}
";
    assert_eq!(run(source), "true\ntrue\ntrue\ntrue\ntrue\n");
    // With no `seed` each run has other numbers.
    let unseeded = "main {\n    print(random)\n}\n";
    assert_ne!(run(unseeded), run(unseeded));
}

#[test]
fn a_wrong_use_of_a_number_function_is_refused() {
    // A mistake in a copy of the standard library is told at the call,
    // with the line of the standard library it is in.
    let unsigned = error("main {\n    u: U8 = 3\n    print(abs(u))\n}\n");
    let start =
        "main.math:3:11: `-` is not defined for a `U8`, which holds no number below 0, in line ";
    assert!(unsigned.starts_with(start), "{unsigned}");
    assert!(
        unsigned.ends_with(" of `abs` with `T` as `U8`"),
        "{unsigned}"
    );
    let truths = error("main {\n    print(min(true, false))\n}\n");
    let start = "main.math:2:11: a number is needed here, but this is a `Bool`, in line ";
    assert!(truths.starts_with(start), "{truths}");
    assert!(truths.ends_with(" of `min` with `T` as `Bool`"), "{truths}");
    assert_eq!(
        error("main {\n    print(random(1))\n}\n"),
        "main.math:2:11: wrong number of arguments for `random`: 0 needed, 1 given"
    );
    assert_eq!(
        error("main {\n    seed\n}\n"),
        "main.math:2:5: wrong number of arguments for `seed`: 1 needed, 0 given"
    );
    assert_eq!(
        error("random R = a\n\nmain {\n    print(1)\n}\n"),
        "main.math:1:1: `random` belongs to the standard library, a program cannot define it"
    );
}

#[test]
fn complex_numbers_add_multiply_and_divide() {
    let source = r"main {
    z = 3 + 4i
    print(z)
    print(4i)
    print(1.5e1i)
    print(I)
    print(z.abs)
    print(z.conj)
    print(z * z.conj)
    print(I * I)
    print((1 + 2i) / (3 - 4i))
    print(2 * z - 1)
    print(z / 2)
    print(1 / I)
    print(-z)
    print(z + 1 - (1 - z) + z * 2)
}
";
    assert_eq!(
        run(source),
        "C { r: 3 i: 4 }
C { r: 0 i: 4 }
C { r: 0 i: 15 }
C { r: 0 i: 1 }
5
C { r: 3 i: -4 }
C { r: 25 i: 0 }
C { r: -1 i: 0 }
C { r: -0.2 i: 0.4 }
C { r: 5 i: 8 }
C { r: 1.5 i: 2 }
C { r: 0 i: -1 }
C { r: -3 i: -4 }
C { r: 12 i: 16 }
"
    );
}

/// A whole power is multiplied, so `I^2` is exactly -1, also when the
/// power stands in a name. Through the logarithm it would have an
/// imaginary part of 1.2246467991473532e-16.
#[test]
fn a_whole_power_of_a_complex_number_is_exact() {
    let source = r"main {
    z = 3 + 4i
    print(I^2)
    n = 2
    print(I^n)
    print(I^(2 + 0i))
    print(I^4)
    print(z^2)
    print(z^0)
    print(z^-1)
    print((1 + 1i)^10)
    print(2^(3 + 0i))
}
";
    assert_eq!(
        run(source),
        "C { r: -1 i: 0 }
C { r: -1 i: 0 }
C { r: -1 i: 0 }
C { r: 1 i: 0 }
C { r: -7 i: 24 }
C { r: 1 i: 0 }
C { r: 0.12 i: -0.16 }
C { r: 0 i: 32 }
C { r: 8 i: 0 }
"
    );
}

#[test]
fn a_power_that_is_not_whole_goes_through_the_logarithm() {
    let source = r"show C {
    print(near(a.r))
    print(near(a.i))
}

main {
    show(I^0.5)
    show(2.718281828459045^(I * PI))
    show((-4 + 0i)^0.5)
    show(I^I)
    show((1 + 1i).exp)
    show((1 + 1i).log)
    print(near((1 + 1i).arg * 4 / PI))
    print((0 * I)^0.5)
    print(I^(1 / 0))
}
";
    assert_eq!(
        run(&format!("{ROUND}{source}")),
        "0.707107
0.707107
-1
0
0
2
0.20788
0
1.468694
2.287355
0.346574
0.785398
1
C { r: 0 i: 0 }
C { r: nan i: nan }
"
    );
}

#[test]
fn the_triangle_program_runs() {
    assert_eq!(
        run(r"degrees R = a * 180 / PI

near R = floor(a * 100 + 0.5) / 100

main {
    x = 3
    y = 4
    print(sqrt(x^2 + y^2))
    print(near(degrees(atan2(x, y))))
    print(near(sin(PI / 6)))
    print(near(cos(PI / 3)))
    print(near(exp(1)))
    print(near(log(exp(2))))
}
"),
        "5\n36.87\n0.5\n0.5\n2.72\n2\n"
    );
}

#[test]
fn the_complex_program_runs() {
    assert_eq!(
        run(r"square T = a * a

main {
    z = 3 + 4i
    print(z)
    print(z.r)
    print(z.abs)
    print(z.conj)
    print(z * z.conj)
    print((1 + 2i) / (3 - 4i))
    print(2 * z - 1)
    print(I^2)
    print(z^2)
    print(square(I))
}
"),
        "C { r: 3 i: 4 }
3
5
C { r: 3 i: -4 }
C { r: 25 i: 0 }
C { r: -0.2 i: 0.4 }
C { r: 5 i: 8 }
C { r: -1 i: 0 }
C { r: -7 i: 24 }
C { r: -1 i: 0 }
"
    );
}

use super::{error, run};

#[test]
fn a_name_of_the_standard_library_cannot_be_defined() {
    let taken = "belongs to the standard library, a program cannot define it";
    assert_eq!(
        error("let PI = 3;\n"),
        format!("main.math:1:5: `PI` {taken}")
    );
    assert_eq!(
        error("struct C {}\n"),
        format!("main.math:1:8: `C` {taken}")
    );
    assert_eq!(
        error("fn sin(x: R) -> R {\n    x\n}\n"),
        format!("main.math:1:4: `sin` {taken}")
    );
    assert_eq!(
        error("impl C {\n    fn abs() -> R {\n        1\n    }\n}\n"),
        format!("main.math:2:8: the method `abs` of `C` {taken}")
    );
    assert_eq!(
        error("impl C {\n    fn +(z: C) -> C {\n        z\n    }\n}\n"),
        format!("main.math:2:8: `+` for these types {taken}")
    );
    // Only the standard library names a function of the C library.
    assert_eq!(
        error("fn tan(x: R) -> R;\n"),
        "main.math:1:4: `tan` needs a body"
    );
}

/// 6 digits behind the point, so the last digits of a C library that
/// rounds another way do not show.
const ROUND: &str = "fn round(x: R) -> R { floor(x * 1000000 + 0.5) / 1000000 }
";

#[test]
fn the_functions_of_the_c_library_are_there() {
    let source = r"fn main() {
    print(sqrt(16));
    print(floor(2.7));
    print(floor(-2.5));
    print(round(sin(PI / 2)));
    print(cos(0));
    print(exp(0));
    print(log(1));
    print(atan2(0, 1));
    print(round(atan2(1, 1) * 4 / PI));
}
";
    assert_eq!(
        run(&format!("{ROUND}{source}")),
        "4\n2\n-3\n1\n1\n1\n0\n0\n1\n"
    );
}

#[test]
fn complex_numbers_add_multiply_and_divide() {
    let source = r"fn main() {
    let z = 3 + 4i;
    print(z);
    print(4i);
    print(1.5e1i);
    print(I);
    print(z.abs());
    print(z.conj());
    print(z * z.conj());
    print(I * I);
    print((1 + 2i) / (3 - 4i));
    print(2 * z - 1);
    print(z / 2);
    print(1 / I);
    print(-z);
    print(z + 1 - (1 - z) + z * 2);
}
";
    assert_eq!(
        run(source),
        "C { r: 3, i: 4 }
C { r: 0, i: 4 }
C { r: 0, i: 15 }
C { r: 0, i: 1 }
5
C { r: 3, i: -4 }
C { r: 25, i: 0 }
C { r: -1, i: 0 }
C { r: -0.2, i: 0.4 }
C { r: 5, i: 8 }
C { r: 1.5, i: 2 }
C { r: 0, i: -1 }
C { r: -3, i: -4 }
C { r: 12, i: 16 }
"
    );
}

/// A whole power is multiplied, so `I^2` is exactly -1, also when the
/// power stands in a name. Through the logarithm it would have an
/// imaginary part of 1.2246467991473532e-16.
#[test]
fn a_whole_power_of_a_complex_number_is_exact() {
    let source = r"fn main() {
    let z = 3 + 4i;
    print(I^2);
    let n = 2;
    print(I^n);
    print(I^(2 + 0i));
    print(I^4);
    print(z^2);
    print(z^0);
    print(z^-1);
    print((1 + 1i)^10);
    print(2^(3 + 0i));
}
";
    assert_eq!(
        run(source),
        "C { r: -1, i: 0 }
C { r: -1, i: 0 }
C { r: -1, i: 0 }
C { r: 1, i: 0 }
C { r: -7, i: 24 }
C { r: 1, i: 0 }
C { r: 0.12, i: -0.16 }
C { r: 0, i: 32 }
C { r: 8, i: 0 }
"
    );
}

#[test]
fn a_power_that_is_not_whole_goes_through_the_logarithm() {
    let source = r"fn show(z: C) {
    print(round(z.r));
    print(round(z.i));
}

fn main() {
    show(I^0.5);
    show(2.718281828459045^(I * PI));
    show((-4 + 0i)^0.5);
    show(I^I);
    show((1 + 1i).exp());
    show((1 + 1i).log());
    print(round((1 + 1i).arg() * 4 / PI));
    print((0 * I)^0.5);
    print(I^(1 / 0));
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
C { r: 0, i: 0 }
C { r: nan, i: nan }
"
    );
}

#[test]
fn the_triangle_example_runs() {
    assert_eq!(
        run(include_str!("../../examples/triangle.math")),
        "5\n36.87\n0.5\n0.5\n2.72\n2\n"
    );
}

#[test]
fn the_complex_example_runs() {
    assert_eq!(
        run(include_str!("../../examples/complex.math")),
        "C { r: 3, i: 4 }
3
5
C { r: 3, i: -4 }
C { r: 25, i: 0 }
C { r: -0.2, i: 0.4 }
C { r: 5, i: 8 }
C { r: -1, i: 0 }
C { r: -7, i: 24 }
C { r: -1, i: 0 }
"
    );
}

//! The number types: the whole numbers with their sizes, `F32`, the type
//! a written number takes from its function, the operators between numbers,
//! and the changes from one number type to another.

use super::{error, run, stops};

/// The lines in a `main`, and what the program prints.
fn prints(lines: &str) -> String {
    run(&format!("main {{\n{lines}}}\n"))
}

/// The lines in a `main`, and what the compiler tells.
fn refused(lines: &str) -> String {
    error(&format!("main {{\n{lines}}}\n"))
}

/// The lines in a `main`, and what the program tells when it stops.
fn stopped(lines: &str) -> String {
    stops(&format!("main {{\n{lines}}}\n")).1
}

#[test]
fn a_whole_number_has_the_type_its_place_names() {
    let lines = "    a1: U8 = 200
    b1: U8 = 50
    print(a1 + b1)
    print(a1 / b1)
    print(a1 % b1)
    n: U64 = 18446744073709551615
    print(n)
    big: U128 = 340282366920938463463374607431768211455
    print(big)
    print(big / 3)
    low: I128 = -170141183460469231731687303715884105728
    print(low)
    print(low + 1)
    small: I8 = -128
    print(small)
    print(\"{a1} and {big}\")
";
    assert_eq!(
        prints(lines),
        "250\n4\n0\n18446744073709551615\n340282366920938463463374607431768211455\n113427455640312821154458202477256070485\n-170141183460469231731687303715884105728\n-170141183460469231731687303715884105727\n-128\n200 and 340282366920938463463374607431768211455\n"
    );
}

#[test]
fn single_letters_are_not_number_types() {
    for name in ["Z", "N", "R"] {
        let message = refused(&format!("    x: {name} = 1\n"));
        assert!(
            message.contains(&format!("unknown type `{name}`")),
            "{message}"
        );
    }
}

#[test]
fn a_division_of_whole_numbers_cuts_its_rest_off() {
    let lines = "    print(7 / 2)
    print(7 % 2)
    print(-7 / 2)
    print(-7 % 2)
    print(7.0 / 2)
    print(7.5 % 2)
    print(2^10)
    x: F64 = 7 / 2
    print(x)
";
    assert_eq!(prints(lines), "3\n1\n-3\n-1\n3.5\n1.5\n1024\n3.5\n");
}

#[test]
fn an_f32_keeps_32_bits() {
    let lines = "    half: F32 = 0.1
    print(half)
    print(half + half)
    third: F32 = 1.0 / 3
    print(third)
    wide: F64 = third
    print(wide)
";
    assert_eq!(prints(lines), "0.1\n0.2\n0.33333334\n0.3333333432674408\n");
}

/// With nothing that says a type, a number with no `.` is an `I64` and one
/// with a `.` is an `F64`. A later line of the function says another type.
#[test]
fn a_written_number_takes_its_type_from_its_function() {
    let source = "takes_byte U8 -> U8 = a

total_of [F64] -> F64 {
    total = 0
    for x in a {
        total += x
    }
    total
}

Pair { first: T second: T }
sum_of Pair<F64> -> F64 = a.first + a.second

main {
    total = 0
    total += 0.5
    print(total)
    i = 3
    print(takes_byte(i))
    xs = [1 2 3]
    print(total_of(xs))
    pair = Pair { first: 1 second: 2 }
    print(sum_of(pair))
    print(pair.first / 4)
    whole = 7
    print(whole / 2)
    mixed = [1 2.5]
    print(mixed)
}
";
    assert_eq!(run(source), "0.5\n3\n6\n3\n0.25\n3\n[1 2.5]\n");
}

#[test]
fn a_number_changes_its_type_by_itself_only_when_nothing_is_lost() {
    let lines = "    byte: U8 = 200
    wide: I64 = byte
    print(wide * 1000000)
    print(byte + wide)
    print(byte < wide)
    real: F64 = byte
    print(real / 3)
    short: I32 = -5
    print(real + short)
";
    assert_eq!(
        prints(lines),
        "200000000\n400\nfalse\n66.66666666666667\n195\n"
    );
    assert_eq!(
        refused("    z: I64 = 2\n    r: F64 = 0.5\n    print(z + r)\n"),
        "main.hl:4:13: `+` works on 2 numbers of 1 type, but these are an `I64` and an `F64`. Change 1 of them, like `I64(..)`"
    );
    assert_eq!(
        refused("    z: I64 = 2\n    u: U8 = z\n"),
        "main.hl:3:13: `u` is declared as a `U8`, but this is an `I64`"
    );
    assert_eq!(
        refused("    n: U64 = 2\n    z: I64 = 3\n    print(n < z)\n"),
        "main.hl:4:15: `<` compares 2 numbers of 1 type, but these are a `U64` and an `I64`. Change 1 of them, like `U64(..)`"
    );
}

#[test]
fn a_number_type_with_brackets_changes_the_type_of_a_number() {
    let lines = "    wide: I64 = 300
    print(F64(wide) / 8)
    print(I64(2.9))
    print(I64(-2.9))
    print(U8(255.9))
    print(I8(wide - 400))
    print(U128(wide) * 1000000000000000000000)
    print(F64(U128(wide)))
    print(F32(0.1) + F32(0.2))
    print(U64(7) - U64(7))
";
    assert_eq!(
        prints(lines),
        "37.5\n2\n-2\n255\n-100\n300000000000000000000000\n300\n0.3\n0\n"
    );
    assert_eq!(
        stopped("    z: I64 = 300\n    print(U8(z))\n"),
        "error: a number does not fit a `U8`, which holds 0 to 255\n"
    );
    assert_eq!(
        stopped("    z: I64 = -1\n    print(U64(z))\n"),
        "error: a number does not fit a `U64`, which holds 0 to 18446744073709551615\n"
    );
    assert_eq!(
        stopped("    r = 1e30\n    print(I64(r))\n"),
        "error: a number does not fit an `I64`, which holds -9223372036854775808 to 9223372036854775807\n"
    );
    assert_eq!(
        refused("    print(I64(true))\n"),
        "main.hl:2:15: `I64(..)` gives a number as an `I64`, but this is a `Bool`"
    );
}

#[test]
fn a_whole_number_that_leaves_its_type_stops_the_program() {
    assert_eq!(
        stopped("    a1: U8 = 200\n    b1: U8 = 100\n    print(a1 + b1)\n"),
        "error: the result of `+` does not fit a `U8`, which holds 0 to 255\n"
    );
    assert_eq!(
        stopped("    n: U64 = 0\n    print(n - 1)\n"),
        "error: the result of `-` does not fit a `U64`, which holds 0 to 18446744073709551615\n"
    );
    assert_eq!(
        stopped("    m: I64 = 9223372036854775807\n    print(m + 1)\n"),
        "error: the result of `+` does not fit an `I64`, which holds -9223372036854775808 to 9223372036854775807\n"
    );
    assert_eq!(
        stopped("    m: I32 = 65536\n    print(m * m)\n"),
        "error: the result of `*` does not fit an `I32`, which holds -2147483648 to 2147483647\n"
    );
    assert_eq!(
        stopped("    big: I128 = 170141183460469231731687303715884105727\n    print(big * 2)\n"),
        "error: the result of `*` does not fit an `I128`, which holds -170141183460469231731687303715884105728 to 170141183460469231731687303715884105727\n"
    );
    assert_eq!(
        stopped("    s: I8 = -128\n    print(s / -1)\n"),
        "error: the result of `/` does not fit an `I8`, which holds -128 to 127\n"
    );
    assert_eq!(
        stopped("    u: U8 = 2\n    print(u^8)\n"),
        "error: the result of `^` does not fit a `U8`, which holds 0 to 255\n"
    );
    assert_eq!(
        stopped("    x = 5\n    y = 0\n    print(x / y)\n"),
        "error: division by 0\n"
    );
    assert_eq!(
        stopped("    x = 5\n    y = 0\n    print(x % y)\n"),
        "error: division by 0\n"
    );
    assert_eq!(
        stopped("    print(2^-1)\n"),
        "error: a whole number has no power below 0\n"
    );
}

#[test]
fn a_written_number_that_does_not_fit_its_type_is_refused() {
    assert_eq!(
        refused("    x: U8 = 300\n"),
        "main.hl:2:13: `300` does not fit a `U8`, which holds 0 to 255"
    );
    assert_eq!(
        refused("    x: U8 = -1\n"),
        "main.hl:2:14: `-1` does not fit a `U8`, which holds 0 to 255"
    );
    assert_eq!(
        refused("    x: I8 = -129\n"),
        "main.hl:2:14: `-129` does not fit an `I8`, which holds -128 to 127"
    );
    assert_eq!(
        refused("    x: U8 = 5\n    print(-x)\n"),
        "main.hl:3:11: `-` is not defined for a `U8`, which holds no number below 0"
    );
    assert_eq!(
        refused("    x: I64 = 2.5\n"),
        "main.hl:2:14: `x` is declared as an `I64`, but this is an `F64`"
    );
}

/// The counter of a range has the type of its ends, and a range can end
/// at the biggest value of that type.
#[test]
fn a_range_counts_in_the_type_of_its_ends() {
    let lines = "    for k = 253..=255 {
        last: U8 = k
        print(last)
    }
    xs = [10 20 30]
    for i = 0..xs.count {
        print(xs[i])
    }
    empty: [I64] = []
    for i = 0..empty.count {
        print(i)
    }
    for x = 0.5..=2 {
        print(x)
    }
";
    assert_eq!(prints(lines), "253\n254\n255\n10\n20\n30\n0.5\n1.5\n");
    assert_eq!(
        refused("    z: I64 = 3\n    for i = 0.5..z {\n    }\n"),
        "main.hl:3:18: the 2 ends of a range are numbers of 1 type, but these are an `F64` and an `I64`"
    );
}

/// The index of an array is a whole number of any type, and a count is a
/// `I64`.
#[test]
fn an_index_is_a_whole_number() {
    let lines = "    xs = [10 20 30]
    at: U8 = 2
    print(xs[at])
    print(xs[xs.count - 1])
    count: I64 = xs.count
    print(count)
    print(\"abc\".count + 1)
";
    assert_eq!(prints(lines), "30\n30\n3\n4\n");
    assert_eq!(
        refused("    xs = [1 2 3]\n    print(xs[1.5])\n"),
        "main.hl:3:14: the index of an array is a whole number, but this is an `F64`"
    );
    assert_eq!(
        stopped("    xs = [1 2 3]\n    i = -1\n    print(xs[i])\n"),
        "error: the index -1 is out of range of an array of 3 elements\n"
    );
}

/// A whole number is a key by all its bits: the smallest `I64` and 0 are 2
/// keys, and so are -1 and a number with other bits set.
#[test]
fn a_whole_number_is_a_key_of_a_dictionary() {
    let lines = "    seen: [I64: Text] = [:]
    seen[0] = \"zero\"
    seen[-9223372036854775808] = \"least\"
    seen[-1] = \"minus one\"
    seen[-2] = \"minus two\"
    print(seen.count)
    print(seen[0])
    print(seen[-9223372036854775808])
    print(seen[-1])
    print(seen[-2])
    wide: [U128: I64] = [340282366920938463463374607431768211455: 1 1: 2]
    print(wide[340282366920938463463374607431768211455])
    print(wide.contains(2))
";
    assert_eq!(
        prints(lines),
        "4\nzero\nleast\nminus one\nminus two\n1\nfalse\n"
    );
}

/// An operator with a number left of it can be given to any number type.
#[test]
fn an_operator_has_a_number_type_left_of_it() {
    let source = "Point { x: I64 y: I64 }

I64 {
    * Point = Point { x: self * a.x y: self * a.y }
}

main {
    p = Point { x: 1 y: 2 }
    print(3 * p)
}
";
    assert_eq!(run(source), "Point { x: 3 y: 6 }\n");
    assert_eq!(
        error("I64 {\n    + I64 = self\n}\n\nmain {\n}\n"),
        "main.hl:2:5: `+` of numbers is built in and cannot be defined"
    );
    assert_eq!(
        error("U8 { x: F64 }\n\nmain {\n}\n"),
        "main.hl:1:1: `U8` is built in and cannot be defined"
    );
}

/// `and`, `or`, `xor` and `not` work bit by bit on whole numbers, and
/// `shl` and `shr` move the bits.
#[test]
fn the_logic_words_work_on_the_bits_of_whole_numbers() {
    let lines = "    a1: U8 = 12
    b1: U8 = 10
    print(a1 and b1)
    print(a1 or b1)
    print(a1 xor b1)
    print(not a1)
    small: I8 = 12
    print(not small)
    print(6 and 3)
    print(1 shl 10)
    print(-1024 shr 4)
    print(a1 shl 4)
    print(a1 shr 2)
    wide: U128 = 1
    print(wide shl 100)
    print(wide shl 100 shr 99)
    print(not wide)
    low: I128 = -8
    print(low shr 1)
    print(1 shl 4 > 10)
    print(true xor false)
    print(true xor true)
    print(true and not false)
";
    assert_eq!(
        prints(lines),
        "8\n14\n6\n243\n-13\n2\n1024\n-64\n192\n3\n1267650600228229401496703205376\n2\n340282366920938463463374607431768211454\n-4\ntrue\ntrue\nfalse\ntrue\n"
    );
    assert_eq!(
        stopped("    x: U8 = 1\n    n = 8\n    print(x shl n)\n"),
        "error: a shift moves a `U8` by 0 to 7 bits\n"
    );
    assert_eq!(
        stopped("    x = 1\n    n = -1\n    print(x shr n)\n"),
        "error: a shift moves an `I64` by 0 to 63 bits\n"
    );
    assert_eq!(
        refused("    a1: U8 = 1\n    z: I64 = 2\n    n: U64 = 3\n    print(z and n)\n"),
        "main.hl:5:13: `and` works bit by bit on 2 whole numbers of 1 type, but these are an `I64` and a `U64`"
    );
    assert_eq!(
        refused("    print(1.5 shl 2)\n"),
        "main.hl:2:11: a shift works on whole numbers, but this is an `F64`"
    );
    assert_eq!(
        refused("    print(1 and true)\n"),
        "main.hl:2:11: a `Bool` is needed here, but this is an `I64`"
    );
    assert_eq!(
        refused("    xor = 1\n"),
        "main.hl:2:5: expected a number, a name or `(`, found `xor`"
    );
}

/// A real is written with `.` up to the edge where it changes to the form
/// with `e`, and a whole real takes the same digits.
#[test]
fn a_real_changes_to_the_e_form_at_its_edges() {
    let lines = "    print(1e16)
    print(1e17)
    print(-1e17)
    print(36028797018963968.0)
    print(0.00001)
    print(0.000001)
    print(123456.75)
    big: F32 = 1e8
    print(big)
    bigger: F32 = 1e9
    print(bigger)
    small: F32 = 0.00001
    print(small)
";
    assert_eq!(
        prints(lines),
        "10000000000000000\n1e+17\n-1e+17\n36028797018963968\n0.00001\n1e-06\n123456.75\n100000000\n1e+09\n0.00001\n"
    );
}

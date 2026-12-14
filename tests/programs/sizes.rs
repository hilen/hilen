//! How many bytes values take: each type its own size, and an array its
//! count of elements times the size of 1, plus the capacity it keeps. The count
//! and the capacity of an array are in its value, not in its block.

use std::process::Command;

use super::{build, stops};

/// The most bytes the values of a program held at once. With the variable
/// `MATH_BYTES` set, a program tells it when it ends.
fn most_bytes(source: &str) -> i64 {
    let (dir, output) = build(source);
    assert!(
        output.status.success(),
        "{}",
        String::from_utf8_lossy(&output.stderr)
    );
    let program = Command::new(dir.path().join("target").join("main"))
        .env("MATH_BYTES", "1")
        .output()
        .unwrap();
    assert!(program.status.success());
    let told = String::from_utf8(program.stderr).unwrap();
    told.trim_end()
        .strip_prefix("most bytes: ")
        .unwrap()
        .parse()
        .unwrap()
}

#[test]
fn an_array_of_bytes_takes_1_byte_for_each_element() {
    let source = r"main {
    bytes: [U8] = []
    bytes.reserve(1000)
    for i = 1..1000 {
        bytes.append(U8(i % 256))
    }
    print(bytes.count)
}
";
    assert_eq!(most_bytes(source), 1000);
}

#[test]
fn a_growing_array_gets_capacity_for_half_its_count_more() {
    let source = r"main {
    bytes: [U8] = []
    for i = 1..1000 {
        bytes.append(U8(i % 256))
    }
    print(bytes.count)
}
";
    // The capacity grows from 4 by half each time: 6, 9, 13 and so on to 1066.
    assert_eq!(most_bytes(source), 1066);
}

#[test]
fn shrink_to_fit_gives_the_unused_capacity_back() {
    let source = r"main {
    first: [U8] = []
    first.reserve(2000)
    for i = 1..1000 {
        first.append(U8(i % 256))
    }
    first.shrink_to_fit()
    second: [U8] = []
    second.reserve(1000)
    print(first.count + second.count)
}
";
    assert_eq!(most_bytes(source), 2 * 1000);
}

#[test]
fn a_struct_in_an_array_lies_like_in_c() {
    let source = r"Item {
    id: Z
    kind: U8
    count: U32
    ok: Bool
}

main {
    items: [Item] = []
    items.reserve(100)
    for i = 1..100 {
        items.append(Item { id: i kind: 1 count: 2 ok: true })
    }
    print(items[99].id)
}
";
    assert_eq!(most_bytes(source), 100 * 24);
}

#[test]
fn an_optional_value_takes_a_tag_only_with_no_spare_value() {
    let capacity = |element: &str| {
        most_bytes(&format!(
            "main {{\n    xs: [{element}] = []\n    xs.reserve(10)\n    print(xs.count)\n}}\n"
        ))
    };
    assert_eq!(capacity("Text?"), 10 * 24);
    assert_eq!(capacity("Bool?"), 10);
    assert_eq!(capacity("U8?"), 10 * 2);
    assert_eq!(capacity("R?"), 10 * 16);
}

#[test]
fn reserve_takes_no_count_below_0() {
    let source = r"main {
    bytes: [U8] = []
    bytes.reserve(-1)
}
";
    assert_eq!(
        stops(source).1,
        "error: `reserve` takes a count from 0 on, not -1\n"
    );
}

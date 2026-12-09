//! Arrays and dictionaries: their values, an element or the value of a key
//! by `[ ]`, their built in methods, the loop over an array, and the copy
//! each value acts as.

use std::process::Command;

use super::{build, error, folder, math, run, run_in};

/// What a program prints to stderr when it stops with a mistake while it
/// runs, after what it printed to stdout.
fn stops(source: &str) -> (String, String) {
    let (dir, output) = build(source);
    assert!(
        output.status.success(),
        "{}",
        String::from_utf8_lossy(&output.stderr)
    );
    let program = Command::new(dir.path().join("target").join("main"))
        .output()
        .unwrap();
    assert_eq!(program.status.code(), Some(1));
    (
        String::from_utf8(program.stdout).unwrap(),
        String::from_utf8(program.stderr).unwrap(),
    )
}

#[test]
fn an_array_holds_values_and_acts_as_its_own_copy() {
    let source = r"main {
    xs: [R] = [3 1 4]
    print(xs)
    print(xs[0])
    print(xs.count)
    print(xs.is_empty)
    xs.append(1)
    xs += [5 9]
    print(xs)
    ys = xs
    ys[0] = 100
    print(xs[0])
    print(ys[0])
    grid: [[R]] = [[1 0] [0 1]]
    grid[1][0] = 7
    print(grid)
    copy = grid
    copy[0].append(5)
    print(grid)
    print(copy)
    empty: [R] = []
    print(empty)
    print(empty.is_empty)
    print([3 -4])
    print([3 - 4])
    print([true false])
}
";
    assert_eq!(
        run(source),
        "[3 1 4]\n3\n3\nfalse\n[3 1 4 1 5 9]\n3\n100\n[[1 0] [7 1]]\n[[1 0] [7 1]]\n[[1 0 5] [7 1]]\n[]\ntrue\n[3 -4]\n[-1]\n[true false]\n"
    );
}

#[test]
fn a_loop_walks_an_array_and_a_function_takes_and_gives_one() {
    let source = r"sum [R] {
    total = 0
    for x in a {
        total += x
    }
    total
}

squares R -> [R] {
    found: [R] = []
    for i = 1..a {
        found.append(i^2)
    }
    found
}

main {
    print(squares(3))
    print(sum(squares(3)))
    for x in [1 2 3] {
        if x == 2 {
            continue
        }
        print(x)
    }
    xs: [R] = [5 6]
    for x in xs {
        xs.append(x)
    }
    print(xs)
}
";
    assert_eq!(run(source), "[1 4 9]\n14\n1\n3\n[5 6 5 6]\n");
}

#[test]
fn a_dictionary_finds_the_value_of_a_key() {
    let source = r"Ip {
    V4
    V6
}

Point {
    x: R
    y: R
}

main {
    bits: [Ip: R] = [V4: 32 V6: 128]
    print(bits[V4])
    print(bits.count)
    print(bits.contains(V6))
    bits[V6] = 64
    print(bits[V6])
    bits.remove(V4)
    print(bits.contains(V4))
    print(bits.get(V4))
    print(bits.get(V6))
    print(bits.get(V4).value_or(0))
    print(bits)
    squares: [R: R] = [:]
    for i = 1..3 {
        squares[i] = i * i
    }
    print(squares.count)
    total = 0
    for key in squares.keys {
        total += squares[key]
    }
    print(total)
    empty: [R: R] = [:]
    print(empty)
    grid: [Point: R] = [:]
    grid[Point { x: 1 y: 2 }] = 5
    grid[Point { x: 1 y: 2 }] += 1
    print(grid[Point { x: 1 y: 2 }])
    print(grid.contains(Point { x: 2 y: 1 }))
    zeros: [R: R] = [0: 1]
    print(zeros[-0])
}
";
    assert_eq!(
        run(source),
        "32\n2\ntrue\n64\nfalse\nNone\nSome(64)\n0\n[V6: 64]\n3\n14\n[:]\n6\nfalse\n1\n"
    );
}

#[test]
fn a_struct_and_an_enum_hold_lists() {
    let source = r"Bag {
    items: [R]
}

Bag {
    add R {
        items.append(a)
    }

    size = items.count
}

main {
    bag = Bag { items: [] }
    bag.add(3)
    bag.add(4)
    other = bag
    other.add(5)
    print(bag)
    print(other.size)
    bags: [Bag] = [bag other]
    bags[1].add(6)
    print(bags[1].size)
    print(other.size)
    lists: [R: [R]] = [1: [1 2]]
    lists[1].append(3)
    print(lists[1])
    print(lists.get(2))
    print(lists.get(1))
    found: [R]? = lists.get(1)
    print(found.value_or([0]))
}
";
    assert_eq!(
        run(source),
        "Bag { items: [3 4] }\n3\n4\n3\n[1 2 3]\nNone\nSome([1 2 3])\n[1 2 3]\n"
    );
}

/// Each way a list goes, into a local, a field, an element, a value of a
/// key, a parameter, a result, a loop and a match, counts it up and down so
/// that the program frees every list it made.
#[test]
fn every_list_is_freed_when_no_value_uses_it() {
    let source = r"Bag {
    items: [R]
}

Bag {
    add R {
        items.append(a)
    }
}

double [R] -> [R] {
    found: [R] = []
    for x in a {
        found.append(2 * x)
    }
    found
}

first [R] = a[0]

main {
    xs: [R] = [1 2 3]
    ys = xs
    ys[0] = 9
    xs = double(ys)
    print(first(double(xs)))
    grid: [[R]] = [[1] [2]]
    grid[0].append(3)
    copy = grid
    copy[1][0] = 5
    bag = Bag { items: xs }
    bag.add(4)
    bags: [Bag] = [bag bag]
    bags[0].add(5)
    lists: [R: [R]] = [1: [1] 2: [2]]
    lists[1].append(1)
    lists[3] = [3]
    lists.remove(2)
    lists[1] = [7]
    print(lists.get(1))
    print(lists.get(9).value_or([0]))
    total = 0
    for key in lists.keys {
        total += lists[key].count
    }
    print(total)
    for x in xs + ys {
        if x > 10 {
            break
        }
    }
    found = lists.get(3)
    found {
        Some(list) print(list.count)
        None print(0)
    }
    i = 0
    while i < 3 {
        temp: [R] = [i]
        temp.append(i)
        i++
    }
    print([[1 2] [3]][1])
}
";
    let (dir, output) = build(source);
    assert!(
        output.status.success(),
        "{}",
        String::from_utf8_lossy(&output.stderr)
    );
    let program = Command::new(dir.path().join("target").join("main"))
        .env("MATH_LISTS", "1")
        .output()
        .unwrap();
    assert!(program.status.success());
    assert_eq!(
        String::from_utf8(program.stdout).unwrap(),
        "36\nSome([7])\n[0]\n2\n1\n[3]\n"
    );
    assert_eq!(
        String::from_utf8(program.stderr).unwrap(),
        "lists left: 0\n"
    );
}

/// A library writes list types and optional types into its header in the
/// form the source has, and a program calls its functions through it.
#[test]
fn a_library_gives_and_takes_lists() {
    let numbers = "evens R -> [R] {
    found: [R] = []
    for i = 1..a {
        if i / 2 == floor(i / 2) {
            found.append(i)
        }
    }
    found
}

first [R] -> R? = if a.is_empty { None } else { Some(a[0]) }
";
    let app =
        "main {\n    print(evens(6))\n    print(first(evens(6)))\n    print(first(evens(1)))\n}\n";
    let dir = folder(&[
        ("geo/math.toml", "[package]\nname = \"geo\"\n"),
        ("geo/numbers.math", numbers),
        (
            "app/math.toml",
            "[package]\nname = \"app\"\n\n[dependencies]\ngeo = { path = \"../geo\" }\n",
        ),
        ("app/main.math", app),
    ]);
    assert_eq!(run_in(&dir, "app"), "[2 4 6]\nSome(2)\nNone\n");
    let output = math(&dir, &["header", "geo"]);
    let header = String::from_utf8(output.stdout).unwrap();
    assert!(header.contains("\nevens R -> [R] {\n"), "{header}");
    assert!(header.contains("\nfirst [R] -> R? = "), "{header}");
}

#[test]
fn a_wrong_index_or_key_stops_the_program() {
    let (printed, told) =
        stops("main {\n    xs: [R] = [1 2 3]\n    print(xs[0])\n    print(xs[3])\n}\n");
    assert_eq!(printed, "1\n");
    assert_eq!(
        told,
        "error: the index 3 is out of range of an array of 3 elements\n"
    );
    let (_, told) = stops("main {\n    xs: [R] = [1 2 3]\n    print(xs[0.5])\n}\n");
    assert_eq!(
        told,
        "error: the index 0.5 of an array is no whole number\n"
    );
    let (_, told) = stops("main {\n    d: [R: R] = [1: 2]\n    print(d[2])\n}\n");
    assert_eq!(told, "error: the dictionary has no such key\n");
}

#[test]
fn a_wrong_list_is_refused() {
    let main = |lines: &str| error(&format!("main {{\n{lines}}}\n"));
    assert_eq!(
        main("    xs = []\n"),
        "main.math:2:10: an empty array needs its type written, like `xs: [R] = []`"
    );
    assert_eq!(
        main("    print([1 true])\n"),
        "main.math:2:14: a number is needed here, but this is a `Bool`"
    );
    assert_eq!(
        main("    xs: [R] = [1]\n    print(xs[true])\n"),
        "main.math:3:14: a number is needed here, but this is a `Bool`"
    );
    assert_eq!(
        main("    d: [[R]: R] = [:]\n"),
        "main.math:2:8: the key of a dictionary cannot hold an array or a dictionary"
    );
    assert_eq!(
        main("    for x in 5 {\n        print(x)\n    }\n"),
        "main.math:2:14: `for .. in` walks the elements of an array, but this is a number"
    );
    assert_eq!(
        main("    xs: [R] = [1]\n    for x in xs {\n        x = 2\n    }\n"),
        "main.math:4:9: `x` is the element of its loop and cannot change"
    );
    assert_eq!(
        main("    xs: [R] = [1]\n    xs.push(2)\n"),
        "main.math:3:8: an array has no method `push`"
    );
    assert_eq!(
        main("    xs: [R] = [1]\n    print(xs == xs)\n"),
        "main.math:3:11: `==` compares 2 numbers, 2 `Bool` values or 2 texts, but this is a `[R]`"
    );
    assert_eq!(
        main("    print(5[0])\n"),
        "main.math:2:12: a number has no elements, only an array or a dictionary has `[ ]`"
    );
    assert_eq!(
        error("add [R] {\n    a.append(1)\n}\n\nmain {\n    add([1])\n}\n"),
        "main.math:2:7: `append` changes an array, and `a` is a parameter, which cannot change"
    );
}

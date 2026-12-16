//! Arrays and dictionaries: their values, an element or the value of a key
//! by `[ ]`, their built in methods, the loop over an array, and the copy
//! each value acts as.

use std::{fs::read_to_string, process::Command};

use super::{build, error, folder, hilen, run, run_in, stops};

#[test]
fn text_keys_and_elements_use_the_text_callbacks() {
    let source = r#"main {
    scores = ["Anna": 10]
    names = ["Anna" "Sam"]
    print(scores["Anna"])
    print(names.contains("Sam"))
}
"#;
    assert_eq!(run(source), "10\ntrue\n");
    let (dir, output) = build(source);
    assert!(output.status.success());
    let c = read_to_string(dir.path().join("target/.c/main/main.c")).unwrap();
    assert!(c.contains(".key_hash = Text_hash_callback"), "{c}");
    assert!(c.contains(".key_same = Text_same_callback"), "{c}");
    assert!(c.matches("Text_same_callback").count() >= 2, "{c}");
    assert!(!c.contains("same_Text") && !c.contains("hash_Text"), "{c}");
}

#[test]
fn an_array_holds_values_and_a_clone_is_its_own_copy() {
    let source = r"main {
    xs: [F64] = [3 1 4]
    print(xs)
    print(xs[0])
    print(xs.count)
    print(xs.is_empty)
    xs.append(1)
    xs += [5 9]
    print(xs)
    ys = xs.clone()
    ys[0] = 100
    print(xs[0])
    print(ys[0])
    grid: [[F64]] = [[1 0] [0 1]]
    grid[1][0] = 7
    print(grid)
    copy = grid.clone()
    copy[0].append(5)
    print(grid)
    print(copy)
    empty: [F64] = []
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
    let source = r"sum [F64] {
    total = 0
    for x in a {
        total += x
    }
    total
}

squares F64 -> [F64] {
    found: [F64] = []
    for i = 1..=a {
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
    xs: [F64] = [5 6]
    for x in xs.clone() {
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
    x: F64
    y: F64
}

main {
    bits: [Ip: F64] = [V4: 32 V6: 128]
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
    squares: [F64: F64] = [:]
    for i = 1..=3 {
        squares[i] = i * i
    }
    print(squares.count)
    total = 0
    for key in squares.keys {
        total += squares[key]
    }
    print(total)
    empty: [F64: F64] = [:]
    print(empty)
    grid: [Point: F64] = [:]
    grid[Point { x: 1 y: 2 }] = 5
    grid[Point { x: 1 y: 2 }] += 1
    print(grid[Point { x: 1 y: 2 }])
    print(grid.contains(Point { x: 2 y: 1 }))
    zeros: [F64: F64] = [0: 1]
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
    items: [F64]
}

Bag {
    add F64 {
        items.append(a)
    }

    size = items.count
}

main {
    bag = Bag { items: [] }
    bag.add(3)
    bag.add(4)
    other = bag.clone()
    other.add(5)
    print(bag)
    print(other.size)
    bags: [Bag] = [bag other.clone()]
    bags[1].add(6)
    print(bags[1].size)
    print(other.size)
    lists: [F64: [F64]] = [1: [1 2]]
    lists[1].append(3)
    print(lists[1])
    print(lists.get(2))
    print(lists.get(1))
    found: [F64]? = lists.get(1)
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
    items: [F64]
}

Bag {
    add F64 {
        items.append(a)
    }
}

double [F64] -> [F64] {
    found: [F64] = []
    for x in a {
        found.append(2 * x)
    }
    found
}

first [F64] = a[0]

main {
    xs: [F64] = [1 2 3]
    ys = xs
    ys[0] = 9
    xs = double(ys)
    print(first(double(xs)))
    grid: [[F64]] = [[1] [2]]
    grid[0].append(3)
    copy = grid
    copy[1][0] = 5
    bag = Bag { items: xs.clone() }
    bag.add(4)
    bags: [Bag] = [bag.clone() bag]
    bags[0].add(5)
    lists: [F64: [F64]] = [1: [1] 2: [2]]
    lists[1].append(1)
    lists[3] = [3]
    lists.remove(2)
    lists[1] = [7]
    print(lists.get(1))
    print(lists.get(9).clone().value_or([0]))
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
        temp: [F64] = [i]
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
        .env("HILEN_LISTS", "1")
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

/// A library writes list types and optional types into its export in the
/// form the source has, and a program calls its functions through it.
#[test]
fn a_library_gives_and_takes_lists() {
    let numbers = "evens F64 -> [F64] {
    found: [F64] = []
    for i = 1..=a {
        if i / 2 == floor(i / 2) {
            found.append(i)
        }
    }
    found
}

first [F64] -> F64? = if a.is_empty { None } else { Some(a[0]) }
";
    let app =
        "main {\n    print(evens(6))\n    print(first(evens(6)))\n    print(first(evens(1)))\n}\n";
    let dir = folder(&[
        ("geo/hilen.toml", "[package]\nname = \"geo\"\n"),
        ("geo/numbers.hl", numbers),
        ("geo/export.hl", "evens\nfirst\n"),
        (
            "app/hilen.toml",
            "[package]\nname = \"app\"\n\n[dependencies]\ngeo = { path = \"../geo\" }\n",
        ),
        ("app/main.hl", app),
    ]);
    assert_eq!(run_in(&dir, "app"), "[2 4 6]\nSome(2)\nNone\n");
    let output = hilen(&dir, &["export", "geo"]);
    let export = String::from_utf8(output.stdout).unwrap();
    assert!(export.starts_with("evens F64 -> [F64] {\n"), "{export}");
    assert!(export.contains("\nfirst [F64] -> F64? = "), "{export}");
}

#[test]
fn a_wrong_index_or_key_stops_the_program() {
    let (printed, told) =
        stops("main {\n    xs: [F64] = [1 2 3]\n    print(xs[0])\n    print(xs[3])\n}\n");
    assert_eq!(printed, "1\n");
    assert_eq!(
        told,
        "error: the index 3 is out of range of an array of 3 elements\n"
    );
    assert_eq!(
        error("main {\n    xs: [F64] = [1 2 3]\n    print(xs[0.5])\n}\n"),
        "main.hl:3:14: the index of an array is a whole number, but this is an `F64`"
    );
    let (_, told) = stops("main {\n    d: [F64: F64] = [1: 2]\n    print(d[2])\n}\n");
    assert_eq!(told, "error: the dictionary has no such key\n");
}

#[test]
fn a_wrong_list_is_refused() {
    let main = |lines: &str| error(&format!("main {{\n{lines}}}\n"));
    assert_eq!(
        main("    xs = []\n"),
        "main.hl:2:10: an empty array needs its type written, like `xs: [F64] = []`"
    );
    assert_eq!(
        main("    print([1 true])\n"),
        "main.hl:2:14: an `I64` is needed here, but this is a `Bool`"
    );
    assert_eq!(
        main("    xs: [F64] = [1]\n    print(xs[true])\n"),
        "main.hl:3:14: the index of an array is a whole number, but this is a `Bool`"
    );
    assert_eq!(
        main("    d: [[F64]: F64] = [:]\n"),
        "main.hl:2:8: the key of a dictionary cannot hold an array, a dictionary, a function, a heap or a `Weak`"
    );
    assert_eq!(
        main("    for x in 5 {\n        print(x)\n    }\n"),
        "main.hl:2:14: `for .. in` walks the elements of an array, but this is an `I64`"
    );
    assert_eq!(
        main("    xs: [F64] = [1]\n    for x in xs {\n        x = 2\n    }\n"),
        "main.hl:4:9: `x` is the element of its loop and cannot change"
    );
    assert_eq!(
        main("    xs: [F64] = [1]\n    xs.push(2)\n"),
        "main.hl:3:8: an array has no method `push`"
    );
    assert_eq!(
        main("    xs: [F64] = [1]\n    print(xs == xs)\n"),
        "main.hl:3:11: `==` compares 2 numbers, 2 `Bool` values, 2 texts or 2 structs, but this is a `[F64]`"
    );
    assert_eq!(
        main("    print(5[0])\n"),
        "main.hl:2:12: an `I64` has no elements, only an array or a dictionary has `[ ]`"
    );
}

/// An array is 1 address, so a struct and an enum can hold an array of
/// themselves, and a dictionary too. Such a value is written by a function
/// that calls itself.
#[test]
fn a_struct_holds_an_array_of_itself() {
    let source = r#"Tree { value: I64 kids: [Tree] }

Json {
    Num(F64)
    Word(Text)
    List([Json])
    Map([Text: Json])
}

main {
    leaf = Tree { value: 1 kids: [] }
    root = Tree { value: 2 kids: [leaf.clone() Tree { value: 3 kids: [leaf.clone()] }] }
    print(root.kids.map(a.value))
    print(leaf)
    print(root)
    print([leaf])
    print("tree {leaf} here")
    print(Json.List([Json.Num(1) Json.Word("a") Json.List([]) Json.Map(["k": Json.Num(2)])]))
}
"#;
    assert_eq!(
        run(source),
        "[1 3]
Tree { value: 1 kids: [] }
Tree { value: 2 kids: [Tree { value: 1 kids: [] } Tree { value: 3 kids: [Tree { value: 1 kids: [] }] }] }
[Tree { value: 1 kids: [] }]
tree Tree { value: 1 kids: [] } here
List([Num(1) Word(\"a\") List([]) Map([\"k\": Num(2)])])
"
    );
}

/// A library takes a function, gives one, and holds one written in place
/// inside a function whose code stays in the library file.
#[test]
fn a_library_gives_and_takes_functions() {
    let values = "apply(f: F64 -> F64, x: F64) = f(x)

folded(f: (F64, F64) -> F64, x: F64) -> F64 {
    f(x, 1) + f(x, 2) + f(x, 3) + f(x, 4) + f(x, 5) + f(x, 6) + f(x, 7) + f(x, 8) + f(x, 9) + f(x, 10) + f(x, 11) + f(x, 12)
}

adder F64 -> F64 -> F64 {
    k = a
    a + k
}

maker F64 {
    k = a
    g: F64 -> F64 = a * k
    g
}

scaled [F64] -> [F64] {
    k = a.count * 1 + a.count * 2 + a.count * 3 + a.count * 4 + a.count * 5 + a.count * 6 + a.count * 7 + a.count * 8
    a.map(a * F64(k))
}
";
    let app = "main {
    print(apply(a + 1, 2))
    print(geo.apply(sqrt, 16))
    print(folded(a * b, 2))
    add = adder(10)
    print(add(5))
    m = maker(3)
    print(m(4))
    print(scaled([1 2]))
}
";
    let dir = folder(&[
        ("geo/hilen.toml", "[package]\nname = \"geo\"\n"),
        ("geo/values.hl", values),
        ("geo/export.hl", "apply\nfolded\nadder\nmaker\nscaled\n"),
        (
            "app/hilen.toml",
            "[package]\nname = \"app\"\n\n[dependencies]\ngeo = { path = \"../geo\" }\n",
        ),
        ("app/main.hl", app),
    ]);
    assert_eq!(run_in(&dir, "app"), "3\n4\n156\n15\n12\n[72 144]\n");
    let output = hilen(&dir, &["export", "geo"]);
    let export = String::from_utf8(output.stdout).unwrap();
    assert!(
        export.starts_with("apply(f: F64 -> F64, x: F64) -> F64 = f(x)\n"),
        "{export}"
    );
    assert!(
        export.contains("\nfolded(f: (F64, F64) -> F64, x: F64) -> F64 { .. }\n"),
        "{export}"
    );
    // The export writes the type of a function that a function gives.
    assert!(export.contains("\nmaker F64 -> F64 -> F64 {\n"), "{export}");
}

/// The long forms of a list: the types `Array<T>` and `Dictionary<K, V>`,
/// and the values `Array.new(..)`, `Array.empty()`, `Dictionary.new(..)`
/// and `Dictionary.empty()`. They mix with the short forms.
#[test]
fn a_list_can_be_written_with_its_long_names() {
    let source = r#"main {
    primes: Array<F64> = Array.new(2, 3, 5)
    primes.append(7)
    print(primes)
    empty: Array<I64> = Array.empty()
    print(empty.is_empty)
    grid: Array<[I64]> = Array.new(Array.new(1, 0), [0 1])
    print(grid)
    ages: Dictionary<Text, I64> = Dictionary.new("ann": 30, "john": 40)
    print(ages["john"])
    none: [Text: I64] = Dictionary.empty()
    print(none.count)
}
"#;
    assert_eq!(run(source), "[2 3 5 7]\ntrue\n[[1 0] [0 1]]\n40\n0\n");
}

#[test]
fn array_takes_1_type_and_dictionary_2() {
    assert_eq!(
        error("main {\n    xs: Array<F64, F64> = []\n}\n"),
        "main.hl:2:9: `Array` takes 1 type, like `Array<F64>`"
    );
    assert_eq!(
        error("main {\n    xs: Dictionary<F64> = [:]\n}\n"),
        "main.hl:2:9: `Dictionary` takes 2 types, like `Dictionary<Text, F64>`"
    );
    assert_eq!(
        error("Array {\n    x: F64\n}\n"),
        "main.hl:1:1: `Array` is built in and cannot be defined"
    );
}

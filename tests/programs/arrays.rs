//! The built in methods of an array.

use std::fs::read_to_string;

use super::{build, error, freed, stops};

#[test]
fn an_array_gives_its_elements_in_another_order_and_parts_of_them() {
    let source = r#"main {
    xs = [3 1 4 1 5]
    print(xs.sorted)
    print(xs.reversed)
    print(xs.first)
    print(xs.last)
    print(xs.slice(1, 3))
    print(xs.slice(2, 1))
    print(xs.contains(4))
    print(xs.contains(7))
    print(xs.index_of(1))
    print(xs.index_of(7))
    print(xs)
    print(["a" "b" "c"].join("-"))
    print(["a"].join("-"))
}
"#;
    assert_eq!(
        freed(source),
        "[1 1 3 4 5]\n[5 1 4 1 3]\nSome(3)\nSome(5)\n[1 4 1]\n[]\ntrue\nfalse\nSome(1)\nNone\n[3 1 4 1 5]\na-b-c\na\n"
    );
}

#[test]
fn a_method_takes_a_function() {
    let source = r#"main {
    xs = [3 1 4 1 5]
    k = 10
    print(xs.map(a * a + k))
    print(xs.filter(a > 2))
    print(xs.sorted_by(a > b))
    print(xs.find(a > 3))
    print(xs.find(a > 9))
    print(xs.any(a > 4))
    print(xs.all(a > 1))
    print(xs.fold(0, a + b))
    print(xs.fold(0.5, a + F64(b)))
    words = ["pear" "apple" "fig" "app"]
    print(words.map("{a}!"))
    print(words.filter(a.count > 3))
    print(words.fold("", a + b))
    print(words.map(a.count).fold(0, max(a, b)))
    print([[1 2] [3]].map(a.fold(0, a + b)))
}
"#;
    assert_eq!(
        freed(source),
        "[19 11 26 11 35]\n[3 4 5]\n[5 4 3 1 1]\nSome(4)\nNone\ntrue\nfalse\n14\n14.5\n[\"pear!\" \"apple!\" \"fig!\" \"app!\"]\n[\"pear\" \"apple\"]\npearapplefigapp\n5\n[3 3]\n"
    );
}

/// A change shows only in the name it is made on, like every change of
/// an array.
#[test]
fn remove_insert_and_pop_change_the_array() {
    let source = r#"main {
    words = ["pear" "apple" "fig" "app"]
    kept = words.clone()
    words.insert(4, "kiwi")
    words.insert(0, "lime")
    words.remove(1)
    print(words)
    print(words.pop())
    print(words.pop())
    print(words)
    print(kept)
    grid = [[1 2] [3]]
    grid[0].insert(1, 9)
    print(grid[1].pop())
    print(grid)
}
"#;
    assert_eq!(
        freed(source),
        "[\"lime\" \"apple\" \"fig\" \"app\" \"kiwi\"]\nSome(\"kiwi\")\nSome(\"app\")\n[\"lime\" \"apple\" \"fig\"]\n[\"pear\" \"apple\" \"fig\" \"app\"]\nSome(3)\n[[1 9 2] []]\n"
    );
}

#[test]
fn an_empty_array_has_every_method() {
    let source = r"main {
    e: [F64] = []
    print(e.sorted)
    print(e.reversed)
    print(e.first)
    print(e.last)
    print(e.pop())
    print(e.fold(1, a + b))
    print(e.any(a > 0))
    print(e.all(a > 0))
    print(e.map(a + 1))
    print(e.filter(a > 0))
    print(e.find(a > 0))
    print(e.slice(0, -1))
    print(e.index_of(2))
    print(e.contains(2))
    print(e.sorted_by(a < b))
}
";
    assert_eq!(
        freed(source),
        "[]\n[]\nNone\nNone\nNone\n1\nfalse\ntrue\n[]\n[]\nNone\n[]\nNone\nfalse\n[]\n"
    );
}

/// `sorted` knows the order of each number type and of texts, which is
/// the order of their bytes. 2 elements that are the same for the order
/// keep their places.
#[test]
fn elements_of_every_type_are_sorted_and_found() {
    let source = r#"Point { x: F64 y: F64 }

Named { name: Text size: I64 }

main {
    print(["pear" "apple" "fig" "app"].sorted)
    print(["pear" "apple" "fig" "app"].sorted_by(a.count < b.count))
    us: [U8] = [200 3 100]
    print(us.sorted)
    wide: [I128] = [5 -7 2]
    print(wide.sorted)
    big: [U64] = [18446744073709551615 1]
    print(big.sorted)
    small: [F32] = [2.5 -1.5 0.1]
    print(small.sorted)
    print([2.5 -1 3].sorted.reversed)
    ps = [Point { x: 3 y: 1 } Point { x: 1 y: 2 } Point { x: 3 y: 0 }]
    print(ps.sorted_by(a.x < b.x))
    print(ps.contains(Point { x: 1 y: 2 }))
    print(ps.index_of(Point { x: 3 y: 0 }))
    ns = [Named { name: "b" size: 2 } Named { name: "a" size: 2 }]
    print(ns.index_of(Named { name: "a" size: 2 }))
    print(ns.sorted_by(a.size < b.size).map(a.name))
    print(ns.sorted_by(a.name < b.name).map(a.name))
}
"#;
    assert_eq!(
        freed(source),
        "[\"app\" \"apple\" \"fig\" \"pear\"]\n[\"fig\" \"app\" \"pear\" \"apple\"]\n[3 100 200]\n[-7 2 5]\n[1 18446744073709551615]\n[-1.5 0.1 2.5]\n[3 2.5 -1]\n[Point { x: 1 y: 2 } Point { x: 3 y: 1 } Point { x: 3 y: 0 }]\ntrue\nSome(2)\nSome(1)\n[\"b\" \"a\"]\n[\"a\" \"b\"]\n"
    );
}

#[test]
fn a_wrong_index_stops_the_program() {
    let stopped = |line: &str| stops(&format!("main {{\n    xs = [1 2]\n    {line}\n}}\n")).1;
    assert_eq!(
        stopped("xs.remove(5)"),
        "error: the index 5 is out of range of an array of 2 elements\n"
    );
    assert_eq!(
        stopped("xs.insert(3, 5)"),
        "error: the index 3 is out of range of an array of 2 elements\n"
    );
    assert_eq!(
        stopped("print(xs.slice(1, 2))"),
        "error: the slice 1 to 2 is out of range of an array of 2 elements\n"
    );
}

#[test]
fn a_wrong_array_method_is_refused() {
    let wrong = |line: &str| error(&format!("main {{\n    xs = [1 2]\n    {line}\n}}\n"));
    assert_eq!(
        wrong("print(xs.sorted(1))"),
        "main.hl:3:14: `sorted` takes no value"
    );
    assert_eq!(
        wrong("print(xs.map)"),
        "main.hl:3:14: `map` of an array is called with `()`"
    );
    assert_eq!(
        wrong("print(xs.join(\",\"))"),
        "main.hl:3:14: `join` is a method of `[Text]`, but this is a `[I64]`"
    );
    assert_eq!(
        wrong("print(xs.map(a + 1, 2))"),
        "main.hl:3:14: wrong number of arguments for `map`: 1 needed, 2 given"
    );
    assert_eq!(
        wrong("print(xs.filter(a + 1))"),
        "main.hl:3:23: a `Bool` is needed here, but this is an `I64`"
    );
    assert_eq!(
        wrong("print(xs.map(xs))"),
        "main.hl:3:18: a function that takes an `I64` is needed here, but this is a `[I64]`"
    );
    assert_eq!(
        error(
            "Point { x: F64 y: F64 }\n\nmain {\n    ps = [Point { x: 1 y: 2 }]\n    print(ps.sorted)\n}\n"
        ),
        "main.hl:5:14: `sorted` puts in order numbers, texts and values whose type has its own `<`, but this is a `[Point]`. Say the order with `sorted_by`, like `xs.sorted_by(a.size < b.size)`"
    );
    assert_eq!(
        error("main {\n    xs = [[1] [2]]\n    print(xs.contains([1]))\n}\n"),
        "main.hl:3:14: `contains` compares the elements, and an element that holds an array, a dictionary or a function cannot be compared"
    );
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

/// A method of a list that C does is its C function, called where the
/// method is called, and `count` and `is_empty` read the field of the list.
/// No function of C stands in between, and a number C takes by its address
/// is written in the call.
#[test]
fn a_method_of_c_is_called_where_it_stands() {
    let source = "main {\n    array = [1 2 3]\n    array.append(4)\n    print(array.count)\n    print(array.is_empty)\n}\n";
    assert_eq!(freed(source), "4\nfalse\n");
    let (dir, output) = build(source);
    assert!(output.status.success());
    let c = read_to_string(dir.path().join("target/.c/main/main.c")).unwrap();
    for line in [
        "Array_append(&array, &table_I64_list, &(int64_t){4});",
        "hilen_print_int64_line(array.count);",
        "hilen_print_bool_line(array.count == 0);",
    ] {
        assert!(c.contains(line), "{line} is not in:\n{c}");
    }
    assert!(!c.contains("Array_I64_"), "{c}");
}

/// A list of lists, a dictionary of lists and a list of heaps name the
/// functions of the standard library in their tables, with the table of
/// what an element holds. The C has no function of its own for them.
#[test]
fn a_list_of_lists_takes_the_functions_of_the_standard_library() {
    let source = r#"Node {
    value: I64
}

main {
    lists = [[1] [2 3]]
    copy = lists.clone()
    print(copy)
    named: [Text: [I64]] = ["a": [4]]
    print(named.clone())
    groups = [["a": 4]]
    print(groups.clone())
    nodes = [Heap.new(Node { value: 5 })]
    print(nodes[0].value)
}
"#;
    assert_eq!(
        freed(source),
        "[[1] [2 3]]\n[\"a\": [4]]\n[[\"a\": 4]]\n5\n"
    );
    let (dir, output) = build(source);
    assert!(output.status.success());
    let c = read_to_string(dir.path().join("target/.c/main/main.c")).unwrap();
    for line in [
        "    .clone = Array_clone_callback,\n    .release = Array_drop_callback,\n    .write = Array_write_callback,\n    .inner = &table_I64_list,\n",
        "    .write = hilen_write_int64_callback,\n",
        "    .key_write = hilen_write_text_callback,\n",
        "    .release = Heap_drop_callback,\n    .inner = &table_Node_list,\n",
    ] {
        assert!(c.contains(line), "{line} is not in:\n{c}");
    }
    assert!(!c.contains("in_place"), "{c}");
    assert!(!c.contains("static void write_"), "{c}");
}

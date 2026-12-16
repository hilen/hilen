//! Type names declared in `< >`: a template with more than 1 type, or with
//! a type named other than `T`, writes its type names behind its name.

use super::{error, folder, hilen, run, run_in};

const TABLE: &str = "Table<Key, Value> { keys: [Key] values: [Value] }
";

/// The error of a program that starts with `TABLE`, which takes 1 line.
fn table_error(rest: &str) -> String {
    error(&format!("{TABLE}{rest}"))
}

#[test]
fn a_struct_declares_its_type_names() {
    let source = r#"Table<Key, Value> {
    keys: [Key]
    values: [Value]
}

Box<Item> {
    item: Item
}

main {
    t = Table { keys: ["a"] values: [1.5] }
    print(t)
    print(t.values[0] * 2)
    numbers: Table<I64, I64> = Table { keys: [] values: [] }
    print(numbers)
    print(Box { item: true })
}
"#;
    assert_eq!(
        run(source),
        "Table { keys: [\"a\"] values: [1.5] }\n3\nTable { keys: [] values: [] }\nBox { item: true }\n"
    );
}

/// A block of methods has the type names of its struct with no `< >`. A
/// method declares a name of its own, which a call can write.
#[test]
fn a_method_has_the_type_names_of_its_struct() {
    let source = r#"Table<Key, Value> {
    keys: [Key]
    values: [Value]
}

Table {
    first_value -> Value? = values.first

    with_values<Other> [Other] -> Table<Key, Other> = Table { keys: keys.clone() values: a }

    pairs -> [Text] {
        out: [Text] = []
        for at = 0..keys.count {
            out.append("{keys[at]}={values[at]}")
        }
        out
    }
}

main {
    t = Table { keys: ["a" "b"] values: [1 2] }
    print(t.first_value)
    print(t.with_values(["x" "y"]).pairs)
    print(t.with_values<Bool>([true false]))
}
"#;
    assert_eq!(
        run(source),
        "Some(1)\n[\"a=x\" \"b=y\"]\nTable { keys: [\"a\" \"b\"] values: [true false] }\n"
    );
}

/// A case alone tells only some types of an enum, its place tells the
/// others.
#[test]
fn an_enum_declares_its_type_names() {
    let source = r#"Either<First, Second> {
    Left(First)
    Right(Second)
}

show Either<I64, Text> -> Text = a {
    Left(number) "number {number}"
    Right(text) "text {text}"
}

main {
    print(show(Left(1)))
    print(show(Right("a")))
    other: Either<Bool, F64> = Right(0.5)
    print(other)
}
"#;
    assert_eq!(run(source), "number 1\ntext a\nRight(0.5)\n");
}

/// The values of a call tell the types, or the call writes them in `< >`
/// with a `_` for one its values tell, or the place of the call tells one
/// that only what the function gives has.
#[test]
fn a_function_declares_its_type_names() {
    let source = r#"Both<First, Second> {
    first: First
    second: Second
}

pair<First, Second>(first: First, second: Second) -> Both<First, Second> = Both { first: first second: second }

swap<First, Second> Both<First, Second> -> Both<Second, First> = Both { first: a.second second: a.first }

apply<From, To>(xs: [From], f: From -> To) -> [To] = xs.map(f(a))

convert<From, To> From -> To? = To.type {
    Text Some("{a}")
    _ None
}

kinds<First, Second> Both<First, Second> -> Text = "{First.type} and {Second.type}"

main {
    p = pair(1, "a")
    print(p)
    print(swap(p.clone()))
    print(apply([1 2], a * 10))
    print(apply([1 2], "<{a}>"))
    print(convert<I64, Text>(5))
    print(convert<_, Text>(true))
    t: Text? = convert(2.5)
    print(t)
    print(kinds(p))
}
"#;
    assert_eq!(
        run(source),
        "Both { first: 1 second: \"a\" }\nBoth { first: \"a\" second: 1 }\n[10 20]\n[\"<1>\" \"<2>\"]\nSome(\"5\")\nSome(\"true\")\nSome(\"2.5\")\nI64 and Text\n"
    );
}

/// A head that writes a template struct with no `< >` takes it with any
/// types. Its `T` is still the one a call writes in `< >`.
#[test]
fn a_bare_template_struct_in_a_head_takes_any_types() {
    let source = r#"Table<Key, Value> { keys: [Key] values: [Value] }

size Table -> I64 = a.keys.count

beside(t: Table, x: T) -> T = x

main {
    print(size(Table { keys: ["a" "b"] values: [1 2] }))
    print(size(Table { keys: [true] values: ["x"] }))
    print(beside(Table { keys: [1] values: [2] }, "t"))
    print(beside<F64>(Table { keys: [1] values: [2] }, 3))
}
"#;
    assert_eq!(run(source), "2\n1\nt\n3\n");
}

/// A library gives a template with type names in its export as the
/// source has it, and a program uses it.
#[test]
fn a_library_gives_its_type_names() {
    let library = "Table<Key, Value> {
    keys: [Key]
    values: [Value]
}

Table {
    first_key -> Key? = keys.first
}

keys_of<Key, Value> Table<Key, Value> -> [Key] = a.keys
";
    let program = "main {
    t = store.Table { keys: [\"a\"] values: [1] }
    print(t.first_key)
    print(store.keys_of(t))
}
";
    let dir = folder(&[
        ("store/hilen.toml", "[package]\nname = \"store\"\n"),
        ("store/table.hl", library),
        ("store/export.hl", "Table\nkeys_of\n"),
        (
            "app/hilen.toml",
            "[package]\nname = \"app\"\n\n[dependencies]\nstore = { path = \"../store\" }\n",
        ),
        ("app/main.hl", program),
    ]);
    assert_eq!(run_in(&dir, "app"), "Some(\"a\")\n[\"a\"]\n");
    let output = hilen(&dir, &["export", "store"]);
    let export = String::from_utf8(output.stdout).unwrap();
    assert!(export.starts_with("Table<Key, Value> {\n"), "{export}");
    assert!(
        export.contains("\nkeys_of<Key, Value> Table<Key, Value> -> [Key] = a.keys\n"),
        "{export}"
    );
}

#[test]
fn a_wrong_use_of_type_names_is_refused() {
    assert_eq!(
        table_error("f Table<F64> = 1\n"),
        "main.hl:2:3: `Table` has 2 types, `Key` and `Value`, but this `< >` gives 1"
    );
    assert_eq!(
        error("f<Item>(x: Item, y: T) = 1\n"),
        "main.hl:1:21: `T` is not declared here, the `< >` of the head names every type it uses, like `<T>`"
    );
    assert_eq!(
        error("f<F64>(x: F64, y: F64) = 1\n"),
        "main.hl:1:3: `F64` is a type already, a type name needs a name of its own"
    );
    assert_eq!(
        table_error("f<Table>(x: Table, y: F64) = 1\n"),
        "main.hl:2:3: `Table` is a type already, a type name needs a name of its own"
    );
    assert_eq!(
        error("f<A, A>(x: A, y: A) = 1\n"),
        "main.hl:1:6: the type name `A` is declared twice"
    );
    assert_eq!(
        error("f<a>(x: F64, y: F64) = 1\n"),
        "main.hl:1:3: the type name `a` starts with a capital letter, like a struct"
    );
    assert_eq!(
        error("K = 1\nf<K>(x: K, y: K) = 1\n"),
        "main.hl:2:3: `K` is a constant already, a type name needs a name of its own"
    );
    assert_eq!(
        error("f<>(x: F64, y: F64) = 1\n"),
        "main.hl:1:2: a `< >` behind a name holds the names of its types, like `<Key, Value>`"
    );
    assert_eq!(
        error("Box<Item, Other> { item: Item }\n"),
        "main.hl:1:11: the type name `Other` stands in no field and no case of `Box`, so no value could tell its type"
    );
}

/// A struct field and a body name every type of a template struct, only
/// a head takes one with no `< >`.
#[test]
fn a_template_struct_needs_its_types_outside_a_head() {
    assert_eq!(
        table_error("Holder { table: Table }\n"),
        "main.hl:2:17: `Table` is written with its types in `< >` here, like `Table<F64, F64>`"
    );
    assert_eq!(
        table_error("main {\n    t: Table = Table { keys: [1] values: [2] }\n}\n"),
        "main.hl:3:8: `Table` is written with its types in `< >` here, like `Table<F64, F64>`"
    );
}

#[test]
fn a_call_that_tells_no_type_is_refused() {
    assert_eq!(
        error("f<A, B>(x: A, y: B) = 1\nmain {\n    print(f<F64>(1, 2))\n}\n"),
        "main.hl:3:11: `f` has 2 type names, `A` and `B`, but this `< >` gives 1"
    );
    assert_eq!(
        error("convert<From, To> From -> To? = None\nmain {\n    print(convert(1))\n}\n"),
        "main.hl:3:11: nothing here says what `To` of `convert` is. Give the place a type, like `p: Point = convert(..)`, or write it in the call, like `convert<_, Point>(..)`"
    );
    assert_eq!(
        error("same<A, B>(x: A, y: A, z: B) = 1\nmain {\n    print(same(1, \"a\", 2))\n}\n"),
        "main.hl:3:19: `A` is an `I64` in this call, but this is a `Text`"
    );
}

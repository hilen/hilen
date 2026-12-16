//! Templates in the index of a file: `T`, a struct with a `< >`, and what
//! a use of a template gives.

use super::{
    Home, Known, Role, Symbol, Ty, byte, full, index, known, labels, local, marked, method,
};

const PAIR: &str = "square T = a * a

Pair { first: T second: T }

Pair {
    swapped = Pair { first: second second: first }
    + Pair = Pair { first: first + a.first second: second + a.second }
    * F64 = Pair { first: first * a second: second * a }
    sum = first + second
}

flip Pair = a.swapped

total Pair<F64> = a.first + a.second

main {
    p = Pair { first: 1 second: 2 }
    q = Pair { first: 1i second: 2 + 3i }
    typed: Pair<Pair<F64>> = Pair { first: p second: p }
    turned = flip(q)
    both = p + p
    scaled = q * 2
    part = q.first
    back = p.swapped
    deep = typed.first.second
    whole = total(p)
    print(square(3))
}
";

/// `main` is the 8th function, after `square`, the 4 methods of `Pair`,
/// `flip` and `total`.
const MAIN: usize = 7;

#[test]
fn t_is_the_type_of_a_template() {
    let index = full(PAIR);
    assert_eq!(marked(&index, PAIR, Role::TypeParameter), ["T", "T", "T"]);
    let any = index.name_at(byte(PAIR, "T", 0)).unwrap().symbol.clone();
    assert_eq!(any, Symbol::Type(Ty::any()));
    assert_eq!(known(&index).describe(&any, PAIR).unwrap(), "T");
    assert!(
        Known::about(&any)
            .unwrap()
            .starts_with("The type of a template.")
    );
    // It is built in, so it has no place in a source.
    assert_eq!(known(&index).definition(&any), None);
}

/// The hover of a name shows the type its value has. The values of a
/// template struct say what its `T` is.
#[test]
fn a_value_of_a_template_struct_has_the_type_of_its_values() {
    let index = full(PAIR);
    let describe = |name: &str| known(&index).describe(&local(MAIN, name), PAIR).unwrap();
    assert_eq!(describe("p"), "p: Pair<F64>");
    assert_eq!(describe("q"), "q: Pair<C>");
    assert_eq!(describe("typed"), "typed: Pair<Pair<F64>>");
    // A field, a method and an operator of a template struct give the `T` of
    // the value they are used on.
    assert_eq!(describe("part"), "part: C");
    assert_eq!(describe("back"), "back: Pair<F64>");
    assert_eq!(describe("deep"), "deep: F64");
    assert_eq!(describe("both"), "both: Pair<F64>");
    assert_eq!(describe("scaled"), "scaled: Pair<C>");
    // A function takes the `T` from the value of the call.
    assert_eq!(describe("turned"), "turned: Pair<C>");
    assert_eq!(describe("whole"), "whole: F64");
}

#[test]
fn a_template_says_what_it_gives_as_far_as_the_tokens_tell() {
    let index = full(PAIR);
    let function = |name: &str| {
        let symbol = Symbol::Function(name.to_string());
        known(&index).describe(&symbol, PAIR).unwrap()
    };
    // A `Pair` with no `< >` is the one of `T`.
    assert_eq!(function("flip"), "flip Pair -> Pair");
    assert_eq!(function("total"), "total Pair<F64> -> F64");
    // What an operator gives for 2 values of `T` depends on the type.
    assert_eq!(function("square"), "square T");
    let of_pair = |name: &str| known(&index).describe(&method("Pair", name), PAIR).unwrap();
    assert_eq!(of_pair("swapped"), "swapped -> Pair");
    assert_eq!(of_pair("sum"), "sum");
}

#[test]
fn a_struct_in_angle_brackets_is_a_name_like_any_other() {
    let index = full(PAIR);
    // The `Pair` of `total Pair<F64>`.
    let pair = index
        .name_at(byte(PAIR, "Pair<F64> =", 0))
        .unwrap()
        .symbol
        .clone();
    assert_eq!(pair, Symbol::Type(Ty::Struct("Pair".to_string())));
    let defined = byte(PAIR, "Pair {", 0);
    assert_eq!(
        known(&index).definition(&pair),
        Some((Home::Here, defined..defined + 4))
    );
    assert_eq!(index.uses(&pair).len(), PAIR.matches("Pair").count());
    // The `F64` in the `< >` too.
    let real = index
        .name_at(byte(PAIR, "F64> =", 0))
        .unwrap()
        .symbol
        .clone();
    assert_eq!(real, Symbol::Type(Ty::Real));
    // A dot behind a value of a template struct offers what every `Pair`
    // has.
    let offers = known(&index).offers(byte(PAIR, "q.first", 0) + 2, PAIR);
    assert_eq!(labels(&offers), ["first", "second", "swapped", "sum"]);
}

/// A `>=` behind a type is its `>` and the `=` of a body, and a `<` with
/// nothing behind it yet ends nothing.
#[test]
fn a_type_that_is_still_typed_is_read() {
    let glued = "total Pair<F64>= a\nX: Pair<F64>= total\n";
    let index = index(glued);
    let pair = Ty::one("Pair", Ty::Real);
    assert_eq!(index.functions[0].locals[0].ty, Some(pair.clone()));
    assert_eq!(index.functions[0].result, Some(pair.clone()));
    let total = Symbol::Function("total".to_string());
    let alone = Known::new(&index, &[]);
    assert_eq!(
        alone.describe(&total, glued).unwrap(),
        "total Pair<F64> -> Pair<F64>"
    );
    assert_eq!(index.constants[0].ty, Some(pair));

    let open = "Pair { first: T second: T }\n\nmain {\n    p = Pair { first: 1 second: 2 }\n    x: Pair<\n";
    let index = self::index(open);
    assert_eq!(marked(&index, open, Role::Variable), ["p", "x"]);
}

const TABLE: &str = "Table<Key, Value> {
    keys: [Key]
    values: [Value]
}

Table {
    first_key -> Key? = keys.first
}

zip<First, Second>(xs: [First], ys: [Second]) -> [Table<First, Second>] {
    out: [Table<First, Second>] = []
    out
}

show<Item> Item -> Text = \"{Item}\"

main {
    t: Table<Text, F64> = Table { keys: [\"a\"] values: [1] }
    keys = t.keys
    first = t.first_key
    pairs = zip<Text, _>([\"a\"], [true])
    made = Table { keys: [true] values: [\"x\"] }
    shown = show(2)
}
";

/// A type name a template declares in `< >` has the color of `T`, in its
/// declaration, in the types of the template and in its body. Its hover
/// names it, and a jump goes to where it is declared.
#[test]
fn a_declared_type_name_is_the_type_of_a_template() {
    let index = full(TABLE);
    assert_eq!(
        marked(&index, TABLE, Role::TypeParameter),
        [
            "Key", "Value", "Key", "Value", "Key", "First", "Second", "First", "Second", "First",
            "Second", "First", "Second", "Item", "Item", "Item"
        ]
    );
    let name = index
        .name_at(byte(TABLE, "Value", 1))
        .unwrap()
        .symbol
        .clone();
    assert_eq!(name, Symbol::TypeName("Value".to_string()));
    assert_eq!(known(&index).describe(&name, TABLE).unwrap(), "Value");
    assert!(
        Known::about(&name)
            .unwrap()
            .starts_with("A type name of a template")
    );
    let start = byte(TABLE, "Value", 0);
    assert_eq!(
        known(&index).definition(&name),
        Some((Home::Here, start..start + "Value".len()))
    );
    // The struct and the function are read with their type names, and a
    // block of methods of the struct still is one.
    let functions = marked(&index, TABLE, Role::Function);
    for name in ["first_key", "zip", "show", "main"] {
        assert!(functions.contains(&name), "{functions:?}");
    }
}

/// A value of a template with type names has the types the tokens tell:
/// its field and its method take them from the value, a call from its
/// `< >` and its values, and a struct value from its fields.
#[test]
fn a_value_of_a_template_with_type_names_has_its_types() {
    let index = full(TABLE);
    let main = index.functions.len() - 1;
    let describe = |name: &str| known(&index).describe(&local(main, name), TABLE).unwrap();
    assert_eq!(describe("t"), "t: Table<Text, F64>");
    assert_eq!(describe("keys"), "keys: [Text]");
    assert_eq!(describe("first"), "first: Text?");
    assert_eq!(describe("pairs"), "pairs: [Table<Text, Bool>]");
    assert_eq!(describe("made"), "made: Table<Bool, Text>");
    assert_eq!(describe("shown"), "shown: Text");
}

#[test]
fn default_type_of_a_field() {
    let source = r#"Pair<A, B = A> { first: A second: B }

main {
    pair: Pair<Text> = Pair { first: "one" second: "two" }
    answer = pair.second
}
"#;
    let index = full(source);
    let main = index.functions.len() - 1;
    let description = known(&index)
        .describe(&local(main, "answer"), source)
        .unwrap();
    assert_eq!(description, "answer: Text");
}

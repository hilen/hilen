//! A heap and a `Weak` offer the fields and the methods of their value.

use super::{Home, alone, books, byte, full, index, known, labels, local};

const HEAPS: &str = r#"Tree {
    kids: [Heap<Node>]
}

Node {
    value: Z
    parent: Weak<Node>
}

Node {
    grow {
        value++
    }
}

main {
    h: Heap<Node> = Heap.new(Node { value: 1 parent: Weak.empty })
    h.value
    w: Weak<Node> = h
    w.parent
    made = Heap.new(Node { value: 2 parent: Weak.empty })
    tree = Heap.new(Tree { kids: [] })
    first = tree.kids[0]
    for kid in tree.kids {
        kid.value
    }
}
"#;

#[test]
fn a_heap_and_a_weak_offer_the_members_of_their_value() {
    let index = full(HEAPS);
    let offers = known(&index).offers(byte(HEAPS, "h.value", 0) + 2, HEAPS);
    assert_eq!(labels(&offers), ["weak", "drop", "value", "parent", "grow"]);
    let offers = known(&index).offers(byte(HEAPS, "w.parent", 0) + 2, HEAPS);
    assert_eq!(
        labels(&offers),
        ["get", "alive", "copy", "drop", "value", "parent", "grow"]
    );
}

#[test]
fn a_heap_shows_its_type() {
    let index = index(HEAPS);
    let known = alone(&index);
    let describe = |name: &str| known.describe(&local(1, name), HEAPS).unwrap();
    assert_eq!(describe("made"), "made: Heap<Node>");
    assert_eq!(describe("h"), "h: Heap<Node>");
    assert_eq!(describe("w"), "w: Weak<Node>");
    assert_eq!(describe("first"), "first: Weak<Node>");
    assert_eq!(describe("kid"), "kid: Weak<Node>");
}

const STATICS: &str = r#"Point {
    x: R
    y: R
}

Point {
    static origin -> Point = Point { x: 0 y: 0 }

    length = sqrt(x * x + y * y)
}

main {
    p = Point.origin
    p.x
    made = Heap.new(Point { x: 1 y: 2 })
}
"#;

#[test]
fn a_static_function_gives_its_type() {
    let index = index(STATICS);
    let known = alone(&index);
    let describe = |name: &str| known.describe(&local(2, name), STATICS).unwrap();
    assert_eq!(describe("p"), "p: Point");
    assert_eq!(describe("made"), "made: Heap<Point>");
    let offers = known.offers(byte(STATICS, "p.x", 0) + 2, STATICS);
    assert_eq!(labels(&offers), ["x", "y", "length"]);
}

const JUMPS: &str = "Node {
    value: Z
}

main {
    h = Heap.new(Node { value: 1 })
    w = h.weak
    print(w.get)
    e: Weak<Node> = Weak.empty
}
";

#[test]
fn the_functions_of_a_heap_lead_to_std_heap_math() {
    let index = full(JUMPS);
    let known = known(&index);
    for name in ["new", "weak", "get", "empty"] {
        let found = index.name_at(byte(JUMPS, name, 0));
        let symbol = found.map(|found| found.symbol.clone());
        let symbol = symbol.unwrap_or_else(|| panic!("no symbol at `{name}`"));
        let Some((Home::Library(at), bytes)) = known.definition(&symbol) else {
            panic!("`{name}` leads nowhere in the standard library: {symbol:?}");
        };
        let book = &books()[at];
        assert_eq!(
            &*book.text,
            include_str!("../../../std/heap.math"),
            "{name}"
        );
        assert_eq!(&book.text[bytes], name);
    }
    let describe = |name: &str| known.describe(&local(0, name), JUMPS).unwrap();
    assert_eq!(describe("h"), "h: Heap<Node>");
    assert_eq!(describe("w"), "w: Weak<Node>");
}

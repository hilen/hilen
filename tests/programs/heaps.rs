//! Heaps, values with 1 owner in a block of their own, and `Weak` values
//! that point to a heap and do not own it.

use super::{error, freed, stops};

#[test]
fn a_heap_is_read_and_changed_where_it_is() {
    let source = r#"Point {
    x: F64
    y: F64
}

Point {
    shift F64 {
        x += a
    }
}

main {
    h = Heap.new(Point { x: 1 y: 2 })
    print(h)
    print(h.x)
    h.y = 5
    print(h)
    h.shift(10)
    print(h.x)
    w: Weak<Point> = h
    print(w)
    print(w.x)
    w.x = 7
    print(h.x)
    other = h
    print(other.y)
    print(w)
}
"#;
    assert_eq!(
        freed(source),
        "Heap<Point> { x: 1 y: 2 }\n1\nHeap<Point> { x: 1 y: 5 }\n11\nWeak<Point>\n11\n7\n5\nWeak<Point>\n"
    );
}

#[test]
fn a_tree_points_up_with_weak_values() {
    let source = r#"Node {
    value: I64
    parent: Weak<Node>
    kids: [Heap<Node>]
}

Node {
    adopt Heap<Node> {
        kids.append(a)
    }
}

sum Weak<Node> -> I64 {
    total = a.value
    for kid in a.kids {
        total += sum(kid)
    }
    total
}

main {
    root = Heap.new(Node { value: 1 parent: Weak.empty kids: [] })
    kid = Heap.new(Node { value: 2 parent: root kids: [] })
    root.adopt(kid)
    leaf = Heap.new(Node { value: 3 parent: root.kids[0] kids: [] })
    root.kids[0].adopt(leaf)
    print(sum(root))
    print(root.kids[0].parent.value)
    up = root.kids[0].kids[0].parent.clone()
    print(up.value)
    print(root.kids.count)
    print(root.parent)
}
"#;
    assert_eq!(freed(source), "6\n1\n2\n1\nWeak<Node> empty\n");
}

#[test]
fn a_weak_is_empty_once_its_heap_is_dropped() {
    let source = r#"Box {
    value: I64
}

keep Weak<Box> -> I64 = a.value

main {
    w: Weak<Box> = Weak.empty
    print(w)
    h = Heap.new(Box { value: 4 })
    w = h
    print(keep(w))
    h = Heap.new(Box { value: 5 })
    print(w)
    print(h.value)
}
"#;
    assert_eq!(freed(source), "Weak<Box> empty\n4\nWeak<Box> empty\n5\n");
}

#[test]
fn a_moved_heap_has_no_value() {
    assert_eq!(
        error(
            "B {\n    v: I64\n}\n\nmain {\n    h = Heap.new(B { v: 1 })\n    g = h\n    print(h.v)\n}\n"
        ),
        "main.hl:8:11: `h` moved away on line 7, so it has no value here"
    );
}

#[test]
fn a_gone_or_empty_weak_stops_the_program() {
    let source = r#"Box {
    value: I64
}

main {
    w: Weak<Box> = Weak.empty
    h = Heap.new(Box { value: 1 })
    w = h
    print(w.value)
    h = Heap.new(Box { value: 2 })
    print(w.value)
}
"#;
    assert_eq!(
        stops(source),
        (
            "1\n".to_string(),
            "error: the `Box` of this `Weak` is gone\n".to_string()
        )
    );
    let empty = "Box {\n    value: I64\n}\n\nmain {\n    w: Weak<Box> = Weak.empty\n    print(w.value)\n}\n";
    assert_eq!(
        stops(empty),
        (
            String::new(),
            "error: this `Weak<Box>` is empty\n".to_string()
        )
    );
}

#[test]
fn a_list_of_heaps_is_walked_and_changed() {
    let source = r#"Node {
    value: I64
    next: Heap<Node>?
}

total Weak<Node> -> I64 {
    sum = a.value
    next = a.next else { return sum }
    sum + total(next)
}

main {
    last = Heap.new(Node { value: 3 next: None })
    middle = Heap.new(Node { value: 2 next: last })
    head = Heap.new(Node { value: 1 next: middle })
    print(total(head))
    print(head.next!.value)
    head.next!.value = 20
    print(total(head))
    second: Weak<Node> = head.next!
    print(second.next!.value)
    held: Heap<Node>? = Heap.new(Node { value: 9 next: None })
    owner = held else { return }
    print(owner.value)
    stack = [Heap.new(Node { value: 4 next: None }) Heap.new(Node { value: 5 next: None })]
    top = stack.pop()!
    print(top.value)
    print(stack.count)
    for node in stack {
        print(node.value)
    }
}
"#;
    assert_eq!(freed(source), "6\n2\n24\n3\n9\n5\n1\n4\n");
}

#[test]
fn a_heap_gives_its_value_where_the_value_is_wanted() {
    let source = r#"Point {
    x: F64
    y: F64
}

length Point -> F64 = sqrt(a.x * a.x + a.y * a.y)

main {
    h = Heap.new(Point { x: 3 y: 4 })
    print(length(h))
    w: Weak<Point> = h
    print(length(w))
    copy: Point = h
    h.x = 0
    print(copy)
    print(h)
}
"#;
    assert_eq!(
        freed(source),
        "5\n5\nPoint { x: 3 y: 4 }\nHeap<Point> { x: 0 y: 4 }\n"
    );
}

#[test]
fn a_heap_moves_once() {
    let node = "Node {\n    value: I64\n    next: Heap<Node>?\n}\n\n";
    assert_eq!(
        error(&format!(
            "{node}main {{\n    h = Heap.new(Node {{ value: 1 next: None }})\n    nodes: [Heap<Node>] = []\n    for i in [1 2] {{\n        nodes.append(h)\n    }}\n}}\n"
        )),
        "main.hl:10:22: `h` moves in a loop, so the next round has no value for it. Give it a new value in the loop after the move"
    );
    assert_eq!(
        error(&format!(
            "{node}main {{\n    h = Heap.new(Node {{ value: 1 next: None }})\n    if true {{\n        g = h\n    }}\n    print(h.value)\n}}\n"
        )),
        "main.hl:11:11: `h` moved away on line 9, so it has no value here"
    );
    assert_eq!(
        error(&format!(
            "{node}main {{\n    first = Heap.new(Node {{ value: 1 next: None }})\n    second = Heap.new(Node {{ value: 2 next: first }})\n    taken: Heap<Node>? = second.next\n}}\n"
        )),
        "main.hl:9:33: a `Heap<Node>?` cannot move out of a heap, which keeps its value"
    );
    assert_eq!(
        error(&format!(
            "{node}show Weak<Node> = a.value\n\nmain {{\n    first = Heap.new(Node {{ value: 1 next: None }})\n    print(show(first.next))\n}}\n"
        )),
        "main.hl:10:22: a `Weak<Node>` is needed here, but this is a `Heap<Node>?`"
    );
    assert_eq!(
        error("main {\n    keys = [Heap.new(1): 2]\n}\n"),
        "main.hl:2:18: the key of a dictionary cannot hold an array, a dictionary, a function, a heap or a `Weak`"
    );
}

#[test]
fn a_node_in_use_cannot_be_reached_or_changed() {
    let method = r#"Node {
    value: I64
    me: Weak<Node>
}

Node {
    poke {
        value = 1
        print(me.value)
    }
}

main {
    n = Heap.new(Node { value: 0 me: Weak.empty })
    n.me = n
    n.poke()
}
"#;
    assert_eq!(
        stops(method),
        (
            String::new(),
            "error: this `Node` is in use by a changing method\n".to_string()
        )
    );
    let looped = r#"Node {
    items: [I64]
    kids: [Heap<Node>]
    me: Weak<Node>
}

main {
    n = Heap.new(Node { items: [] kids: [Heap.new(Node { items: [] kids: [] me: Weak.empty })] me: Weak.empty })
    n.me = n
    for kid in n.kids {
        print(kid.items.count)
        n.me.items.append(1)
    }
}
"#;
    assert_eq!(
        stops(looped),
        (
            "0\n".to_string(),
            "error: this `Node` is in use by a loop or a call, so it cannot change now\n"
                .to_string()
        )
    );
}

#[test]
fn a_loop_that_returns_leaves_its_node_free() {
    let source = r#"Node {
    items: [I64]
    kids: [Heap<Node>]
}

first Weak<Node> -> I64 {
    for kid in a.kids {
        return kid.items.count
    }
    -1
}

main {
    n = Heap.new(Node { items: [] kids: [Heap.new(Node { items: [7] kids: [] })] })
    print(first(n))
    n.items.append(1)
    print(n.items)
}
"#;
    assert_eq!(freed(source), "1\n[1]\n");
}

#[test]
fn a_function_written_in_place_keeps_a_weak_to_a_heap() {
    let source = r#"Counter {
    value: I64
}

main {
    c = Heap.new(Counter { value: 5 })
    plus: I64 -> I64 = a + c.value
    print(plus(1))
    c.value = 10
    print(plus(1))
}
"#;
    assert_eq!(freed(source), "6\n11\n");
    let gone = r#"Counter {
    value: I64
}

main {
    c = Heap.new(Counter { value: 5 })
    plus: I64 -> I64 = a + c.value
    c = Heap.new(Counter { value: 0 })
    print(plus(1))
}
"#;
    assert_eq!(
        stops(gone),
        (
            String::new(),
            "error: the `Counter` of this `Weak` is gone\n".to_string()
        )
    );
}

#[test]
fn a_value_that_holds_a_heap_is_lent_and_never_copied() {
    let tree = "Node {\n    value: I64\n}\n\nTree {\n    root: Heap<Node>\n    count: I64\n}\n\n";
    assert_eq!(
        freed(&format!(
            "{tree}grow Tree {{\n    a.count = 1\n}}\nmain {{\n    t = Tree {{ root: Heap.new(Node {{ value: 3 }}) count: 0 }}\n    grow(t)\n    print(t.count)\n}}\n"
        )),
        "1\n"
    );
    assert_eq!(
        error(&format!(
            "{tree}main {{\n    t = Tree {{ root: Heap.new(Node {{ value: 1 }}) count: 0 }}\n    f: I64 -> I64 = a + t.count\n}}\n"
        )),
        "main.hl:12:23: a function written in place cannot keep `t`, which holds a heap"
    );
    assert_eq!(
        freed(&format!(
            "{tree}main {{\n    t = Tree {{ root: Heap.new(Node {{ value: 1 }}) count: 0 }}\n    for i in [t] {{\n        print(i.root.value)\n    }}\n}}\n"
        )),
        "1\n"
    );
}

#[test]
fn json_writes_and_reads_a_heap_and_refuses_a_weak() {
    let source = r#"Node {
    value: I64
    next: Heap<Node>?
}

main {
    n = Heap.new(Node { value: 1 next: Heap.new(Node { value: 2 next: None }) })
    print(json(n))
    back: Node = from_json("\{\"value\":3,\"next\":\{\"value\":4}}")!
    print(back)
    print(back.next!.value)
}
"#;
    assert_eq!(
        freed(source),
        "{\"value\":1,\"next\":{\"value\":2}}\nNode { value: 3 next: Some(Heap<Node> { value: 4 next: None }) }\n4\n"
    );
    let node = "Node {\n    value: I64\n    up: Weak<Node>\n}\n\n";
    assert_eq!(
        error(&format!(
            "{node}main {{\n    n = Heap.new(Node {{ value: 1 up: Weak.empty }})\n    print(json(n))\n}}\n"
        )),
        "main.hl:8:11: json cannot write the field up of Node, a `Weak` has no form in JSON. Give Node a method `json`, for the field `up`, in line 120 of `value` with `T` as `Node`"
    );
    assert_eq!(
        error(&format!(
            "{node}main {{\n    back: Node = from_json(\"\")!\n}}\n"
        )),
        "main.hl:7:18: from_json cannot read the field up of Node, a `Weak` has no form in JSON, for the field `up`, in line 352 of `value` with `T` as `Node`"
    );
}

#[test]
fn get_of_a_weak_gives_its_value_while_it_is_there() {
    let source = r#"Box {
    value: I64
}

Node {
    value: I64
    kids: [Heap<Node>]
}

main {
    h = Heap.new(Box { value: 4 })
    w: Weak<Box> = h
    print(w.get)
    w.get {
        Some(held) print(held.value)
        None print("gone")
    }
    alive = w.get else { return }
    print(alive.value)
    h = Heap.new(Box { value: 5 })
    print(w.get)
    empty: Weak<Box> = Weak.empty
    print(empty.get)
    n = Heap.new(Node { value: 7 kids: [Heap.new(Node { value: 8 kids: [] })] })
    m: Weak<Node> = n
    print(m.get!.kids.count)
    print(m.get!.value)
}
"#;
    assert_eq!(
        freed(source),
        "Some(Box { value: 4 })\n4\n4\nNone\nNone\n1\n7\n"
    );
}

#[test]
fn the_methods_of_std_heap_hilen_are_there() {
    let source = r#"Box {
    value: I64
}

main {
    h = Heap.new(Box { value: 1 })
    w = h.weak
    print(w.alive)
    print(w.value)
    h = Heap.new(Box { value: 2 })
    print(w.alive)
}
"#;
    assert_eq!(freed(source), "true\n1\nfalse\n");
}

#[test]
fn print_shows_a_heap_as_its_type_and_its_value_in_braces() {
    let source = r#"Shape {
    Circle(F64)
    Rect(F64 F64)
}

Spot {
    x: F64
    y: F64
}

Spot {
    text = "({x}, {y})"
}

Node {
    value: I64
    next: Heap<Node>?
}

main {
    print(Heap.new(1))
    print([Heap.new(1) Heap.new(2)])
    print(Heap.new([1 2]))
    print(Heap.new(Shape.Rect(3 4)))
    print(Heap.new(Spot { x: 1 y: 2 }))
    print(Heap.new("hi"))
    print(Heap.new(Node { value: 1 next: Heap.new(Node { value: 2 next: None }) }))
    w: Weak<Spot> = Weak.empty
    print(w)
}
"#;
    assert_eq!(
        freed(source),
        "Heap<I64> { 1 }\n[Heap<I64> { 1 } Heap<I64> { 2 }]\nHeap<[I64]> { [1 2] }\nHeap<Shape> { Rect(3 4) }\nHeap<Spot> { (1, 2) }\nHeap<Text> { \"hi\" }\nHeap<Node> { value: 1 next: Some(Heap<Node> { value: 2 next: None }) }\nWeak<Spot> empty\n"
    );
}

#[test]
fn an_array_of_heaps_cannot_change_in_its_loop() {
    let node = "Node {\n    value: I64\n    kids: [Heap<Node>]\n}\n\n";
    assert_eq!(
        error(&format!(
            "{node}main {{\n    nodes = [Heap.new(Node {{ value: 1 kids: [] }})]\n    for n in nodes {{\n        nodes.append(Heap.new(Node {{ value: n.value kids: [] }}))\n    }}\n}}\n"
        )),
        "main.hl:9:15: `append` changes an array, and `nodes` is an array that a `for` loop walks, which cannot change"
    );
    assert_eq!(
        error(&format!(
            "{node}main {{\n    t = Node {{ value: 1 kids: [Heap.new(Node {{ value: 2 kids: [] }})] }}\n    for k in t.kids {{\n        t = Node {{ value: 3 kids: [] }}\n    }}\n}}\n"
        )),
        "main.hl:9:9: `t.kids` is an array that a `for` loop walks and cannot change"
    );
}

#[test]
fn the_nodes_of_a_walked_array_can_change() {
    let source = r#"Node {
    value: I64
    kids: [Heap<Node>]
}

main {
    nodes = [Heap.new(Node { value: 1 kids: [] }) Heap.new(Node { value: 2 kids: [] })]
    for n in nodes {
        nodes[0].value += n.value
        nodes[1].kids.append(Heap.new(Node { value: 5 kids: [] }))
    }
    print(nodes[0].value)
    print(nodes[1].kids.count)
}
"#;
    assert_eq!(freed(source), "4\n2\n");
}

#[test]
fn take_invalidates_weak_references_and_preserves_the_value() {
    let source = r#"Node { name: Text }
main {
    h = Heap.new(Node { name: "one" })
    w = h.weak
    other = h.weak
    node = h.take()
    print(w.alive)
    print(other.get)
    print(node.name)
    print(Heap.new("two").take())
}
"#;
    assert_eq!(freed(source), "false\nNone\none\ntwo\n");
}

#[test]
fn take_needs_a_live_owner() {
    let source = r#"main {
    h = Heap.new("one")
    w = h.weak
    print(h.take())
    print(h)
}
"#;
    let message = error(source);
    assert!(message.contains("moved away on line 4"), "{message}");
    let message = error(&source.replace("h.take()", "w.take()"));
    assert!(message.contains("take"), "{message}");
}

#[test]
fn take_moves_nested_heaps_out_of_a_loop() {
    let source = r#"Node { label: Text }
Tree { root: Heap<Node> }
main {
    trees = [Heap.new(Tree { root: Heap.new(Node { label: "a" }) }) Heap.new(Tree { root: Heap.new(Node { label: "b" }) })]
    for owner in trees {
        tree = owner.take()
        node = tree.root.take()
        print(node.label)
    }
}
"#;
    assert_eq!(freed(source), "a\nb\n");
}

#[test]
fn take_drops_only_the_new_owner() {
    let source = r#"File { name: Text }
File {
    drop { print("close {name}") }
}
main {
    h = Heap.new(File { name: "one" })
    file = h.take()
    print(file.name)
}
"#;
    assert_eq!(freed(source), "one\nclose one\n");
}

#[test]
fn take_preserves_child_owners_and_expires_self_references() {
    let source = r#"Node { name: Text me: Weak<Node> child: Heap<Node>? }
main {
    child = Heap.new(Node { name: "child" me: Weak.empty child: None })
    w = child.weak
    h = Heap.new(Node { name: "parent" me: Weak.empty child: Some(child) })
    h.me = h
    node = h.take()
    print(node.me.alive)
    print(w.alive)
    print(node.child!.name)
}
"#;
    assert_eq!(freed(source), "false\ntrue\nchild\n");
}

#[test]
fn take_rejects_borrowed_heaps() {
    let source = r#"Node { child: Heap<Text> }
main {
    h = Heap.new(Node { child: Heap.new("one") })
    print(h.child.take())
}
"#;
    let message = error(source);
    assert!(message.contains("cannot move out of a heap"), "{message}");
    let message = error("read(a: &Heap<Text>) -> Text = a.take()\nmain {}\n");
    assert!(message.contains("lent"), "{message}");
}

#[test]
fn take_refuses_a_live_weak_borrow() {
    let source = r#"Node { words: [Text] }
main {
    h = Heap.new(Node { words: ["one"] })
    w = h.weak
    for word in w.words {
        print(h.take())
        return
    }
}
"#;
    let (_, why) = stops(source);
    assert!(why.contains("in use by a loop or a call"), "{why}");
}

#[test]
fn take_chains_through_an_owned_field() {
    let source = r#"Tree { root: Heap<Text> }
main {
    h = Heap.new(Tree { root: Heap.new("one") })
    print(h.take().root.take())
}
"#;
    assert_eq!(freed(source), "one\n");
}

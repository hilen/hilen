use std::env::args;

struct Node(Option<(Box<Node>, Box<Node>)>);

fn tree(depth: u32) -> Box<Node> {
    Box::new(Node((depth > 0).then(|| (tree(depth - 1), tree(depth - 1)))))
}

fn check(node: &Node) -> u64 {
    match &node.0 {
        Some((left, right)) => 1 + check(left) + check(right),
        None => 1,
    }
}

fn main() {
    let depth = args().nth(1).unwrap().parse::<u32>().unwrap().max(6);
    let stretch = depth + 1;
    println!("stretch tree of depth {stretch}\t check: {}", check(&tree(stretch)));
    let long = tree(depth);
    for d in (4..=depth).step_by(2) {
        let count = 1 << (depth - d + 4);
        let total: u64 = (0..count).map(|_| check(&tree(d))).sum();
        println!("{count}\t trees of depth {d}\t check: {total}");
    }
    println!("long lived tree of depth {depth}\t check: {}", check(&long));
}

use super::{error, run};

#[test]
fn sets_keep_distinct_keys() {
    let source = r#"main {
    names = Set<Text>()
    print(names.is_empty)
    print(names.insert("one"))
    print(names.insert("one"))
    print(names.contains("one"))
    print(names.remove("missing"))
    print(names.remove("one"))
    print(names.count)
    left = [3 1 1].set
    right = [1 2].set
    print(left.union(right).values.sorted)
    print(left.intersection(right).values)
    print(left.difference(right).values)
    total = 0
    for item in left {
        total += item
    }
    print(total)
    left.clear()
    print(left.is_empty)
}"#;
    assert_eq!(
        run(source),
        "true\ntrue\nfalse\ntrue\nfalse\ntrue\n0\n[1 2 3]\n[1]\n[3]\n4\ntrue\n"
    );
}

#[test]
fn set_elements_follow_dictionary_key_rules() {
    assert!(error("main { print(Set<[I64]>()) }").contains("key of a dictionary"));
}

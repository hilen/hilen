use super::{error_in, folder, run_in};

#[test]
fn integer_call() {
    let dir = folder(&[(
        "sum.hl",
        "add(a: I64, b: I64) -> I64 = a + b\nmain { print(add(2, 3)) }\n",
    )]);
    assert_eq!(run_in(&dir, "sum.hl"), "5\n");
}

#[test]
fn wrong_argument() {
    let dir = folder(&[(
        "wrong.hl",
        "add(a: I64, b: I64) -> I64 = a + b\nmain { print(add(2, true)) }\n",
    )]);
    let message = error_in(&dir, &["run", "wrong.hl"]);
    assert!(message.contains("wrong.hl:2:21"), "{message}");
    assert!(message.contains("I64") && message.contains("Bool"), "{message}");
}

#[test]
fn fields_loops_and_returns() {
    let dir = folder(&[
        ("app/hilen.toml", "[package]\nname = \"app\"\n"),
        (
            "app/point.hl",
            r"Point { x: I64 y: I64 }

bigger(p: Point) -> I64 {
    if p.x > p.y { return p.x }
    p.y
}
",
        ),
        (
            "app/main.hl",
            r#"main {
    p = Point { y: 3 x: 2 }
    total = 0
    for i = 1..=bigger(p) { total += i }
    while total > 4 { total = total - 1 }
    print(total)
    print(total == 4)
    print("done")
    print(1.5 + 2.25)
}
"#,
        ),
    ]);
    assert_eq!(run_in(&dir, "app"), "4\ntrue\ndone\n3.75\n");
}

#[test]
fn calls_run_in_order() {
    let dir = folder(&[(
        "order.hl",
        r"show(n: I64) -> I64 {
    print(n)
    n
}

subtract(x: I64, y: I64) -> I64 = x - y

main { print(subtract(show(7), show(2))) }
",
    )]);
    assert_eq!(run_in(&dir, "order.hl"), "7\n2\n5\n");
}

#[test]
fn path_dependency() {
    let dir = folder(&[
        ("geo/hilen.toml", "[package]\nname = \"geo\"\n"),
        ("geo/export.hl", "Point\nsum\n"),
        (
            "geo/point.hl",
            "Point { x: I64 y: I64 }\nsum(p: Point) -> I64 = p.x + p.y\n",
        ),
        (
            "app/hilen.toml",
            "[package]\nname = \"app\"\n[dependencies]\ngeo = { path = \"../geo\" }\n",
        ),
        (
            "app/main.hl",
            "main { p: geo.Point = geo.Point { x: 2 y: 3 }\n print(geo.sum(p)) }\n",
        ),
    ]);
    assert_eq!(run_in(&dir, "app"), "5\n");
}

#[test]
fn constants_and_arrays() {
    let dir = folder(&[(
        "values.hl",
        r"COUNT = 2
LIMIT = COUNT + 1

main {
    values: [I64] = []
    for i = 0..LIMIT { values.append(i * i) }
    print(values.count)
    print(values[2])
}
",
    )]);
    assert_eq!(run_in(&dir, "values.hl"), "3\n4\n");
}

#[test]
fn later_constant_is_hidden() {
    let dir = folder(&[("later.hl", "A = B\nB = 1\nmain { print(A) }\n")]);
    let message = error_in(&dir, &["run", "later.hl"]);
    assert!(message.contains("later.hl:1:5: unknown name `B`"), "{message}");
}

#[test]
fn method_and_field_updates() {
    let dir = folder(&[(
        "counter.hl",
        r"Counter { n: I64 }

Counter {
    bump(step: I64) { n += step }
    double -> I64 = n * 2
}

main {
    c = Counter { n: 1 }
    c.bump(2)
    print(c.double)
    c.n = 7
    print(c.n)
}
",
    )]);
    assert_eq!(run_in(&dir, "counter.hl"), "6\n7\n");
}

#[test]
fn enum_cases_and_match() {
    let dir = folder(&[(
        "cases.hl",
        r"Color { Red Green Blue }

value(color: Color) -> I64 {
    color {
        Red 1
        Green 2
        _ 3
    }
}

main {
    print(value(Color.Green))
    print(value(Blue))
    print(Color.Red == Color.Green)
}
",
    )]);
    assert_eq!(run_in(&dir, "cases.hl"), "2\n3\nfalse\n");
}

#[test]
fn results_and_options() {
    let dir = folder(&[(
        "cases.hl",
        r#"read(n: I64) -> Result<I64> {
    if n < 0 { return Err("negative") }
    Ok(n)
}

double(n: I64) -> Result<I64> {
    x = read(n)?
    Ok(x * 2)
}

maybe(n: I64) -> I64? {
    if n > 0 { return Some(n) }
    None
}

main {
    double(3) {
        Ok(number) print(number)
        Err(why) print(why)
    }
    double(-1) {
        Ok(number) print(number)
        Err(why) print(why)
    }
    maybe(4) {
        Some(number) print(number)
        None print(0)
    }
}
"#,
    )]);
    assert_eq!(run_in(&dir, "cases.hl"), "6\nnegative\n4\n");
}

#[test]
fn integer_widths() {
    let dir = folder(&[(
        "numbers.hl",
        r"main {
    n: U8 = 200
    print(n + 50)
    print(n / 2)
    wide: U128 = 340282366920938463463374607431768211455
    print(wide / 3)
    small: I128 = 9223372036854775808
    print(-small)
}
",
    )]);
    assert_eq!(
        run_in(&dir, "numbers.hl"),
        "250\n100\n113427455640312821154458202477256070485\n-9223372036854775808\n"
    );
}

#[test]
fn dictionary_entries() {
    let dir = folder(&[(
        "entries.hl",
        r#"main {
    ages: [Text: I64] = ["first": 5]
    ages["second"] = 3
    ages["first"] = 7
    print(ages.count)
    print(ages["first"])
    print(ages.contains("missing"))
    ages.get("second") {
        Some(n) print(n)
        None print(0)
    }
}
"#,
    )]);
    assert_eq!(run_in(&dir, "entries.hl"), "2\n7\nfalse\n3\n");
}

#[test]
fn iterate_arrays() {
    let dir = folder(&[(
        "iterate.hl",
        r"main {
    numbers = [1 2 3 4]
    for n in numbers {
        if n == 2 { continue }
        if n == 4 { break }
        print(n)
    }
    print(numbers.count)
}
",
    )]);
    assert_eq!(run_in(&dir, "iterate.hl"), "1\n3\n4\n");
}

#[test]
fn sets_and_field_defaults() {
    let dir = folder(&[(
        "names.hl",
        r#"Settings {
    name: Text = "desk"
    values: [I64] = []
}

main {
    settings = Settings {}
    seen = Set<Text>()
    print(seen.insert(settings.name))
    print(seen.insert("desk"))
    print(seen.contains("desk"))
    print(settings.values.count)
}
"#,
    )]);
    assert_eq!(run_in(&dir, "names.hl"), "true\nfalse\ntrue\n0\n");
}

#[test]
fn text_and_control_flow() {
    let dir = folder(&[(
        "text.hl",
        r#"main {
    name = "pond"
    name += "s"
    print("{name}: {name.count}")
    copy = name.clone()
    print(copy.part(1, 2))
    n = if name.contains("on") { 4 } else { 6 }
    print(0 < n <= 4)
    print(I64(2.9))
    print(Text.from_bytes(name.bytes)?)
}
"#,
    )]);
    assert_eq!(run_in(&dir, "text.hl"), "ponds: 5\non\ntrue\n2\nponds\n");
}

#[test]
fn arrays_clone_independently() {
    let dir = folder(&[(
        "copy.hl",
        r"main {
    a = [[1 2] [3 4]]
    b = a.clone()
    b[0][0] = 9
    print(a[0][0])
    print(b[0][0])
}
",
    )]);
    assert_eq!(run_in(&dir, "copy.hl"), "1\n9\n");
}

#[test]
fn receiver_reads_before_mutation() {
    let dir = folder(&[(
        "receiver.hl",
        r"Counter { n: I64 }
Counter {
    bump(step: I64) { n += step }
}
main {
    c = Counter { n: 2 }
    c.bump(c.n)
    print(c.n)
}
",
    )]);
    assert_eq!(run_in(&dir, "receiver.hl"), "4\n");
}

#[test]
fn an_optional_project_type_is_defined_before_its_wrapper() {
    let dir = folder(&[
        ("app/hilen.toml", "[package]\nname = \"app\"\n"),
        ("app/point.hl", "Point { x: I64 }\n"),
        (
            "app/main.hl",
            "main { p: Point? = Some(Point { x: 4 })\n print(p!) }\n",
        ),
    ]);
    assert_eq!(run_in(&dir, "app"), "Point { x: 4 }\n");
}

#[test]
fn a_default_can_construct_a_set_in_a_plain_struct() {
    let dir = folder(&[(
        "tags.hl",
        "Tags { names: Set<Text> = Set<Text>() }\nmain { print(Tags {}.names.count) }\n",
    )]);
    assert_eq!(run_in(&dir, "tags.hl"), "0\n");
}

use std::fs::read_to_string;

use super::freed;

#[test]
fn joins_worker() {
    let source = r"double I64 = 2 * a

main {
    job = Thread.spawn(21, double)
    print(job.join)
    print(job.finished)
}
";
    assert_eq!(freed(source), "42\ntrue\n");
}

#[test]
fn shared_values() {
    let source = r"bump Atomic<I64> -> I64 {
    for i in 0..1000 {
        a.add(1);
    }
    1
}

main {
    n = Atomic.new(0)
    one = Thread.spawn(n, bump)
    two = Thread.spawn(n, bump)
    print(one.join + two.join)
    print(n.load)
    print(n.compare_exchange(2000, 7))
    print(n.swap(9))
    n.store(12)
    print(n.load)
    flag = Atomic.new(false)
    print(flag.swap(true))
    print(flag.load)
    box = Mutex.new(4)
    box.update(a + 3)
    print(box.load)
}
";
    assert_eq!(freed(source), "2\n2000\ntrue\n7\n12\nfalse\ntrue\n7\n");
}

#[test]
fn channel_closes_after_messages() {
    let source = r#"read Channel<Text> -> Text = a.receive.join.value_or("empty")

main {
    q: Channel<Text> = Channel.new
    print(q.try_receive.value_or("none"))
    job = Thread.spawn(q, read)
    print(q.send("hello"))
    print(job.join)
    q.send("last")
    q.close()
    print(q.send("late"))
    print(read(q))
    print(read(q))
}
"#;
    assert_eq!(freed(source), "none\ntrue\nhello\nfalse\nlast\nempty\n");
}

#[test]
fn captures_and_nested_results() {
    let source = r#"main {
    suffix = "!"
    job = Thread.spawn("hello", [a + suffix])
    print(job.join)
    print(job.join)
}
"#;
    assert_eq!(freed(source), "[\"hello!\"]\n[\"hello!\"]\n");
}

#[test]
fn rejects_unsafe_values() {
    for (line, reason) in [
        ("v = Atomic.new(\"text\")", "an atomic value needs"),
        ("v = Atomic.new(true)\n    v.add(false)", "atomic addition"),
        (
            "v: Channel<Weak<I64>> = Channel.new",
            "cannot be copied between threads",
        ),
        ("v = Atomic { state: 0 }", "constructor"),
        (
            "v: Weak<I64> = Weak.empty\n    job = Thread.spawn(1, if v.alive { a } else { 0 })",
            "cannot be copied between threads",
        ),
    ] {
        let message = super::error(&format!("main {{\n    {line}\n}}\n"));
        assert!(message.contains(reason), "{message}");
    }
}

#[test]
fn mutex_and_thread_local_state() {
    let source = r#"fill Mutex<I64> -> Text {
    seed(23)
    for i in 0..500 {
        a.update(a + 1)
    }
    "draw {random}"
}

main {
    total = Mutex.new(0)
    seed(23)
    left = Thread.spawn(total, fill)
    right = Thread.spawn(total, fill)
    expected = "draw {random}"
    print(left.join == expected)
    print(right.join == expected)
    print(total.load)
    text = Mutex.new("one")
    text.update(a + " two")
    print(text.load)
}
"#;
    assert_eq!(freed(source), "true\ntrue\n1000\none two\n");
}

#[test]
fn close_wakes_workers_and_drops_unread_messages() {
    let source = r#"wait Channel<I64> -> I64 = a.receive.join.value_or(9)

main {
    q: Channel<I64> = Channel.new
    first = Thread.spawn(q, wait)
    second = Thread.spawn(q, wait)
    print(first.finished)
    q.close()
    print(first.join + second.join)
    texts: Channel<[Text]> = Channel.new
    texts.send(["ab" + "cd"])
    print("done")
}
"#;
    assert_eq!(freed(source), "false\n18\ndone\n");
}

#[test]
fn signed_atomic_keeps_its_width() {
    let source = r"main {
    n = Atomic.new(I8(-2))
    print(n.add(I8(1)))
    print(n.compare_exchange(I8(-1), I8(5)))
    print(n.compare_exchange(I8(-1), I8(0)))
    print(n.load)
}
";
    assert_eq!(freed(source), "-2\ntrue\nfalse\n5\n");
}

#[test]
fn last_handle_waits_for_the_worker() {
    let source = r"main {
    n = Atomic.new(0)
    job = Thread.spawn(n, a.add(1))
    other = job.clone()
    job.drop()
    other.drop()
    print(n.load)
}
";
    assert_eq!(freed(source), "1\n");
}

#[test]
fn local_atomics_use_native_storage() {
    let source = r"main {
    n = Atomic.new(7)
    small = Atomic.new(I8(127))
    flag = Atomic.new(false)
    print(n.add(2))
    print(n.load)
    print(small.add(I8(1)))
    print(small.load)
    flag.store(true)
    print(flag.compare_exchange(true, false))
    print(flag.swap(true))
}
";
    assert_eq!(freed(source), "7\n9\n127\n-128\ntrue\nfalse\n");
    let (dir, output) = super::build(source);
    assert!(output.status.success());
    let c = read_to_string(dir.path().join("target/.c/main/main.c")).unwrap();
    for native in [
        "_Atomic int64_t n",
        "_Atomic int8_t small",
        "_Atomic bool flag",
        "atomic_fetch_add(",
        "atomic_compare_exchange_strong(",
    ] {
        assert!(c.contains(native), "{native} missing in {c}");
    }
    assert!(!c.contains("hilen_atomic_alloc"), "{c}");
}

#[test]
fn shared_atomics_keep_their_type_and_lifetime() {
    let source = r"make I64 -> Atomic<I16> {
    n = Atomic.new(I16(a))
    n
}

main {
    n = make(-3)
    copy = n.clone()
    job = Thread.spawn(n, a.add(I16(2)))
    print(job.join)
    print(copy.load)
    print(n.compare_exchange(I16(-1), I16(9)))
    print(copy.load)
    flag = Atomic.new(false)
    worker = Thread.spawn(flag, a.swap(true))
    print(worker.join)
    print(flag.load)
}
";
    assert_eq!(freed(source), "-3\n-1\ntrue\n9\nfalse\ntrue\n");
}

#[test]
fn rejects_atomic_dog_in_a_field() {
    let source = r"Dog { bones: Heap<I64> }

Kennel { dog: Atomic<Dog> }

main {
    print(1)
}
";
    let message = super::error(source);
    assert!(message.contains("an atomic value needs"), "{message}");
}

#[test]
fn rejects_atomic_dog_at_construction() {
    let source = r"Dog { bones: Heap<I64> }

main {
    dog = Dog { bones: Heap.new(1) }
    value = Atomic.new(dog)
}
";
    let message = super::error(source);
    assert!(message.contains("an atomic value needs"), "{message}");
}

#[test]
fn rejects_unsupported_atomic_types_in_signatures() {
    for ty in ["Text", "[I64]", "Heap<I64>", "Atomic<I64>"] {
        let source = format!("read(value: Atomic<{ty}>) = 1\n\nmain {{\n    print(1)\n}}\n");
        let message = super::error(&source);
        assert!(
            message.contains("an atomic value needs"),
            "{ty} gave {message}"
        );
    }
}

#[test]
fn float_atomics_keep_fractional_updates() {
    let source = r"bump Atomic<F64> -> I64 {
    for i in 0..1000 {
        a.add(0.25);
    }
    1
}

main {
    n = Atomic.new(0.5)
    first = Thread.spawn(n, bump)
    second = Thread.spawn(n, bump)
    print(first.join + second.join)
    print(n.load)
    print(n.compare_exchange(500.5, 2.25))
    print(n.swap(3.75))
    x = Atomic.new(F32(1.25))
    print(x.add(F32(0.5)))
    print(x.load)
    print(x.compare_exchange(F32(1.75), F32(5.5)))
    x.store(F32(0.25))
    print(x.swap(F32(0.5)))
    print(x.load)
}
";
    assert_eq!(
        freed(source),
        "2\n500.5\ntrue\n2.25\n1.25\n1.75\ntrue\n0.25\n0.5\n"
    );
}

#[test]
fn wide_atomics_keep_the_high_bits() {
    let source = r"main {
    big = U128(1) shl 80
    n = Atomic.new(big)
    print(n.add(U128(1)) == big)
    print(n.compare_exchange(big + 1, big + 2))
    print(n.load == big + 2)
    s = Atomic.new(I128(-5))
    job = Thread.spawn(s, a.add(I128(8)))
    print(job.join)
    print(s.load)
}
";
    assert_eq!(freed(source), "true\ntrue\ntrue\n-5\n3\n");
}

#[test]
fn plain_aggregates_can_be_atomic() {
    let source = r"Point { x: I64 y: I64 }

Light {
    Red
    Green
}

main {
    p = Point { x: 1 y: 2 }
    q = Point { x: 3 y: 4 }
    position = Atomic.new(p)
    print(position.compare_exchange(p, q))
    print(position.load.x)
    print(position.swap(Point { x: 5 y: 6 }).y)
    print(position.load.y)
    shared = Atomic.new(p)
    job = Thread.spawn(shared, a.swap(Point { x: 7 y: 8 }))
    print(job.join.x)
    print(shared.load.y)
    signal = Atomic.new(Light.Red)
    print(signal.swap(Light.Green))
    print(signal.load)
}
";
    assert_eq!(freed(source), "true\n3\n4\n6\n1\n8\nRed\nGreen\n");
}

#[test]
fn atomic_checks_fields_declared_later() {
    let source = r"Kennel { dog: Atomic<Dog> }

Dog { names: [Text] }

main {
    print(1)
}
";
    assert!(super::error(source).contains("an atomic value needs"));
}

#[test]
fn atomic_c_handles_keep_the_pointer_type() {
    let source = r"import C <stdio.h> {
    File = FILE *
    stdout: File
    stderr: File
    fflush File -> I32
}

main {
    stream = Atomic.new(stdout)
    print(stream.compare_exchange(stdout, stderr))
    print(fflush(stream.load))
}
";
    assert_eq!(freed(source), "true\n0\n");
}

#[test]
fn large_atomic_values_are_exchanged_whole() {
    let source = r"Triple { x: I64 y: I64 z: I64 }

main {
    n = Atomic.new(Triple { x: 1 y: 2 z: 3 })
    other = n.clone()
    print(other.swap(Triple { x: 4 y: 5 z: 6 }).z)
    print(n.load.x)
}
";
    assert_eq!(freed(source), "3\n4\n");
}

#[test]
fn shared_clone_and_drop_call_the_runtime_directly() {
    let source = r#"read Channel<Text> -> Text = a.receive.join.value_or("closed")

main {
    inbox: Channel<Text> = Channel.new
    worker = Thread.spawn(inbox, read)
    copy = worker.clone()
    inbox.send("hello")
    inbox.close()
    print(copy.join)
    n = Atomic.new(1)
    other = n.clone()
    print(other.load)
    text = Mutex.new("word")
    shared = text.clone()
    print(shared.load)
}
"#;
    assert_eq!(freed(source), "hello\n1\nword\n");
    let (dir, output) = super::build(source);
    assert!(output.status.success());
    let c = read_to_string(dir.path().join("target/.c/main/main.c")).unwrap();
    for line in c.lines() {
        assert!(
            !(line.starts_with("static ") && line.ends_with(");")),
            "{line}"
        );
    }
    for class in ["Channel_Text", "Thread_Text", "Atomic_I64", "Mutex_Text"] {
        for method in ["clone", "drop"] {
            let wrapper = format!("{class}_{method}(");
            assert!(!c.contains(&wrapper), "unexpected {wrapper}");
        }
    }
    for runtime in ["hilen_shared", "hilen_atomic"] {
        for method in ["clone", "drop"] {
            assert!(c.contains(&format!("{runtime}_{method}(")), "{c}");
        }
    }
}

#[test]
fn tasks_are_lazy() {
    let source = r"async count(n: Atomic<I64>) -> I64 = n.add(1)

async main {
    n = Atomic.new(0)
    work = count(n)
    print(n.load)
    print(work.await)
    print(n.load)
}
";
    assert_eq!(freed(source), "0\n0\n1\n");
}

#[test]
fn tasks_on_workers() {
    let source = r"sum(x: I64, y: I64) = x + y

async double I64 = a * 2

main {
    one = spawn sum(10, 11)
    two = detach double(21)
    print(one.join)
    print(two.join)
}
";
    assert_eq!(freed(source), "21\n42\n");
}

#[test]
fn tasks_nested_waits() {
    let source = r"async twice(x: I64) -> I64 {
    sleep(0.001).await
    2 * x
}

async nested(x: I64) -> I64 {
    job = spawn twice(x)
    job.await
}

async fn main() -> Void {
    job = spawn nested(21)
    print(job.await)
}
";
    assert_eq!(super::freed_with_workers(source, "1"), "42\n");
}

#[test]
fn tasks_void_and_channel() {
    let source = r#"async send(q: Channel<Text>) {
    q.send("hello");
}

async exchange(q: Channel<Text>) -> Text {
    job = spawn send(q)
    message = q.receive.await.value_or("closed")
    job.await
    message
}

async main {
    q: Channel<Text> = Channel.new
    job = spawn exchange(q)
    print(job.await)
}
"#;
    assert_eq!(super::freed_with_workers(source, "1"), "hello\n");
}

#[test]
fn tasks_early_exit() {
    let source = r#"async wait(q: Channel<I64>) {
    q.send(1)
    sleep(0.1).await
    print("late")
}

async failed -> Result<Text> = Err("failed")

async fail(q: Channel<I64>) -> Result<Text> {
    job = spawn wait(q)
    print(q.receive.await.value_or(0))
    reason = failed.await?
    Ok(reason)
}

async main {
    q: Channel<I64> = Channel.new
    print(fail(q).await)
}
"#;
    let out = freed(source);
    assert!(out.starts_with("1\n") && out.contains("failed"), "{out}");
    assert!(!out.contains("late"), "{out}");
}

#[test]
fn tasks_methods_and_errors() {
    let source = r#"Page { body: Text }

Page {
    async read -> Result<Text> = Ok(body)
}

async page(name: Text) -> Result<Page> {
    if name == "" { Err("empty") } else { Ok(Page { body: name }) }
}

async check(name: Text) -> Result<Text> {
    job = spawn page(name)
    Ok(job.await?.read.await? + "!")
}

async main {
    print(check("hello").await?)
    print(check("").await)
}
"#;
    let out = freed(source);
    assert!(out.starts_with("hello!\n"), "{out}");
    assert!(out.contains("empty"), "{out}");
}

#[test]
fn tasks_detach_outlives_creator() {
    let source = r#"async listen(q: Channel<Text>) -> Text = q.receive.await.value_or("closed")

start(q: Channel<Text>) -> DetachedTask<Text> = detach listen(q)

async main {
    q: Channel<Text> = Channel.new
    job = start(q)
    q.send("message")
    print(job.await)
}
"#;
    assert_eq!(super::freed_with_workers(source, "1"), "message\n");
}

#[test]
fn tasks_shutdown_cleans_up() {
    let source = r#"async wait(q: Channel<I64>) {
    text = "value " + "held"
    q.send(1)
    sleep(0.5).await
    print(text)
}

main {
    q: Channel<I64> = Channel.new
    detach wait(q)
    print(q.receive.join.value_or(0))
}
"#;
    assert_eq!(super::freed_with_workers(source, "1"), "1\n");
}

#[test]
fn tasks_refuse_invalid_uses() {
    for (body, reason) in [
        ("main { print(later(1).await) }", "needs an async function"),
        ("main { later(1); }", "unused future"),
        ("bad = spawn later(1)\nmain {}", "scoped task"),
        (
            "main {\n    job = spawn later(1)\n    other = job.clone()\n}",
            "cannot be cloned",
        ),
        (
            "async main {\n    job = spawn later(1)\n    print(job.join)\n}",
            "ordinary function",
        ),
        ("main {\n    v = 1\n    job = spawn v\n}", "function call"),
    ] {
        let message = super::error(&format!("async later I64 = a\n\n{body}\n"));
        assert!(message.contains(reason), "{message}");
    }
}

#[test]
fn tasks_explicit_round_trip() {
    let source = "async twice I64 = 2 * a\n\nasync main {\n    job = spawn twice(21)\n    print(job.await)\n}\n";
    let dir = super::folder(&[("main.hl", source)]);
    let output = super::hilen(&dir, &["explicit", "main.hl"]);
    assert!(
        output.status.success(),
        "{}",
        String::from_utf8_lossy(&output.stderr)
    );
    let explicit = String::from_utf8(output.stdout).unwrap();
    assert!(explicit.contains("async fn twice"), "{explicit}");
    assert!(explicit.contains("spawn twice"), "{explicit}");
    assert_eq!(freed(&explicit), "42\n");
}

#[test]
fn tasks_lazy_start_and_single_evaluation() {
    let source = r"async next(n: Atomic<I64>) -> I64 = n.add(1)

async main {
    n = Atomic.new(7)
    f = next(n)
    print(f.await)
    print(f.await)
    print(n.load)
}
";
    assert_eq!(super::freed_with_workers(source, "invalid"), "7\n7\n8\n");
}

#[test]
fn tasks_cancel_a_waiting_child() {
    let source = r#"async listen(started: Channel<I64>, empty: Channel<Text>) {
    held = "received " + "value"
    started.send(1)
    item = empty.receive.await
    print(held)
    print(item)
}

async parent(started: Channel<I64>, empty: Channel<Text>) {
    job = spawn listen(started, empty)
    print(started.receive.await.value_or(0))
}

async main {
    started: Channel<I64> = Channel.new
    empty: Channel<Text> = Channel.new
    job = spawn parent(started, empty)
    job.await
    print("done")
}
"#;
    assert_eq!(super::freed_with_workers(source, "1"), "1\ndone\n");
}

#[test]
fn tasks_generic_and_ordinary_work() {
    let source = r#"async identity<T>(value: T) -> T = value

greet(name: Text) -> Text = "hello " + name

async main {
    first = spawn greet("one")
    second = spawn identity("two")
    print(first.await)
    print(second.await)
}
"#;
    assert_eq!(freed(source), "hello one\ntwo\n");
}

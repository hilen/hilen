use super::{error, freed, freed_with_workers};

#[test]
fn blocking_guard_and_immediate_attempt() {
    let source = r#"edit(box: Mutex<Text>) {
    held = box.lock.join
    held.store("hello")
    held.update(a + "!")
    print(held.load)
    print(box.try_lock { Some(other) other.load None "busy" })
}

main {
    box = Mutex.new("empty")
    edit(box)
    held = box.try_lock!
    print(held.load)
}
"#;
    assert_eq!(freed(source), "hello!\nbusy\nhello!\n");
}

#[test]
fn waiting_for_a_lock_yields_the_only_worker() {
    let source = r"async owner(box: Mutex<I64>, ready: Channel<I64>, release: Channel<I64>) {
    held = box.lock.await
    held.store(40)
    ready.send(1)
    amount = release.receive.await.value_or(0)
    held.update(a + amount)
}

async increment(box: Mutex<I64>, release: Channel<I64>) -> I64 {
    release.send(1)
    held = box.lock.await
    held.update(a + 1)
    held.load
}

async main {
    box = Mutex.new(0)
    ready: Channel<I64> = Channel.new
    release: Channel<I64> = Channel.new
    first = spawn owner(box, ready, release)
    print(ready.receive.await.value_or(0))
    second = spawn increment(box, release)
    print(second.await)
    first.await
}
";
    assert_eq!(freed_with_workers(source, "1"), "1\n42\n");
}

#[test]
fn cancellation_releases_a_guard() {
    let source = r#"async hold(box: Mutex<Text>, ready: Channel<I64>, empty: Channel<I64>) {
    held = box.lock.await
    held.store("done")
    ready.send(1)
    value = empty.receive().await
    print(value)
}

stop(box: Mutex<Text>) {
    ready: Channel<I64> = Channel.new
    empty: Channel<I64> = Channel.new
    job = spawn hold(box, ready, empty)
    print(ready.receive.join.value_or(0))
}

main {
    box = Mutex.new("start")
    stop(box)
    held = box.try_lock!
    print(held.load)
}
"#;
    assert_eq!(freed_with_workers(source, "1"), "1\ndone\n");
}

#[test]
fn waiting_is_lazy() {
    let source = r"main {
    inbox: Channel<I64> = Channel.new
    pending = inbox.receive
    inbox.send(11)
    print(inbox.try_receive.value_or(0))
    inbox.send(22)
    print(pending.join.value_or(0))
    inbox.close()
    print(inbox.receive().join.value_or(33))
    box = Mutex.new(5)
    lock = box.lock
    box.update(a + 2)
    held = lock.join
    box.drop()
    print(held.load)
    timer = sleep(0.001)
    timer.join
}
";
    assert_eq!(freed(source), "11\n22\n33\n7\n");
}

#[test]
fn wait_modes_and_guard_ownership_are_checked() {
    for (head, line, reason) in [
        ("main", "sleep(1).await", "needs an async function"),
        ("async main", "sleep(1).join", "ordinary function"),
        ("main", "held = box.lock.await", "needs an async function"),
        ("async main", "held = box.lock.join", "ordinary function"),
        ("async main", "print(box.load)", "lock.await"),
        (
            "main",
            "held = box.lock.join\n    other = held.clone()",
            "cannot be cloned",
        ),
        (
            "main",
            "print(inbox.receive.await)",
            "needs an async function",
        ),
        (
            "async main",
            "print(inbox.receive.join)",
            "ordinary function",
        ),
    ] {
        let source = format!(
            "{head} {{\n    box = Mutex.new(0)\n    inbox: Channel<I64> = Channel.new\n    {line}\n}}\n"
        );
        let message = error(&source);
        assert!(message.contains(reason), "{source}\n{message}");
    }
}

#[test]
fn cancelling_a_waiter_keeps_the_owners_lock() {
    let source = r"async wait(box: Mutex<I64>, ready: Channel<I64>) {
    ready.send(1)
    held = box.lock.await
    held.store(999)
}

stop(box: Mutex<I64>) {
    ready: Channel<I64> = Channel.new
    job = spawn wait(box, ready)
    print(ready.receive.join.value_or(0))
}

main {
    box = Mutex.new(7)
    held = box.lock.join
    stop(box)
    print(box.try_lock { Some(other) 0 None held.load })
    held.drop()
    next = box.try_lock!
    print(next.load)
}
";
    assert_eq!(freed_with_workers(source, "1"), "1\n7\n7\n");
}

#[test]
fn a_question_mark_releases_the_lock() {
    let source = r#"async fail -> Result<I64> = Err("failed")

async change(box: Mutex<I64>) -> Result<I64> {
    held = box.lock.await
    held.store(2)
    value = fail.await?
    held.store(value)
    Ok(value)
}

async main {
    box = Mutex.new(1)
    result = change(box).await
    held = box.try_lock!
    print(held.load)
}
"#;
    assert_eq!(freed(source), "2\n");
}

#[test]
fn explicit_waits_keep_their_types() {
    let source = r"async main {
    box = Mutex.new(4)
    inbox: Channel<I64> = Channel.new
    message = inbox.receive
    timer = sleep(0.001)
    lock = box.lock
    held = lock.await
    timer.await
    inbox.send(held.load)
    print(message.await.value_or(0))
}
";
    let dir = super::folder(&[("main.hl", source)]);
    let output = super::hilen(&dir, &["explicit", "main.hl"]);
    assert!(
        output.status.success(),
        "{}",
        String::from_utf8_lossy(&output.stderr)
    );
    let explicit = String::from_utf8(output.stdout).unwrap();
    assert!(explicit.contains("MutexGuard<I64>"), "{explicit}");
    assert!(explicit.contains("Future<Void>"), "{explicit}");
    assert_eq!(freed(&explicit), "4\n");
}

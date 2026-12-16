//! The functions of time and the `Time` of the standard library.

use super::{error, run, stops};

/// What the `Time` at a stamp on the clock of UTC writes, then its weekday.
fn at(stamp: &str) -> String {
    run(&format!(
        "main {{\n    t = Time {{ stamp: {stamp} zone: 0 }}\n    print(t)\n    print(t.weekday)\n}}\n"
    ))
}

#[test]
fn a_time_has_the_date_of_the_calendar() {
    assert_eq!(at("-62135596800000"), "0001-01-01 00:00:00\n1\n");
    assert_eq!(at("951782400000"), "2000-02-29 00:00:00\n2\n");
    assert_eq!(at("1709164800000"), "2024-02-29 00:00:00\n4\n");
    assert_eq!(at("4102444799000"), "2099-12-31 23:59:59\n4\n");
    assert_eq!(at("-1"), "1969-12-31 23:59:59\n3\n");
}

#[test]
fn seconds_move_a_time_by_whole_milliseconds() {
    let source = "main {
    t = Time { stamp: 0 zone: 0 }
    print((t + 0.0004).stamp)
    print((t + 0.0005).stamp)
    print((t - 1.5).stamp)
    print(t - (t + 90))
    print((t + 86400).day)
}
";
    assert_eq!(run(source), "0\n1\n-1500\n-90\n2\n");
}

#[test]
fn a_zone_moves_the_clock_and_not_the_moment() {
    let source = "main {
    t = Time { stamp: 0 zone: -18000 }
    print(t)
    print(t.day)
    print(t.utc)
    print(t.utc - t)
}
";
    assert_eq!(
        run(source),
        "1969-12-31 19:00:00\n31\n1970-01-01 00:00:00\n0\n"
    );
}

#[test]
fn now_has_the_parts_of_its_date_on_the_clock_of_this_place() {
    let source = "main {
    t = now
    back = time(t.year, t.month, t.day, t.hour, t.minute, t.second)
    print(0 <= t.stamp - back.stamp < 1000)
    print(t.zone == back.zone)
}
";
    assert_eq!(run(source), "true\ntrue\n");
}

#[test]
fn clock_goes_on_while_a_program_sleeps() {
    let source = "main {
    start = clock
    sleep(0.05).join
    sleep(0).join
    sleep(-1).join
    print(clock - start >= 0.05)
}
";
    assert_eq!(run(source), "true\n");
}

#[test]
fn a_part_past_its_end_goes_on_into_the_next_one() {
    let source = "main {
    print(time(2026, 13, 1, 0, 0, 0))
    print(time(2026, 2, 29, 24, 0, 61))
}
";
    assert_eq!(run(source), "2027-01-01 00:00:00\n2026-03-02 00:01:01\n");
}

#[test]
fn a_part_too_big_for_a_date_stops_the_program() {
    let (printed, told) =
        stops("main {\n    print(1)\n    print(time(3000000000, 1, 1, 0, 0, 0))\n}\n");
    assert_eq!(printed, "1\n");
    assert_eq!(told, "error: the part 3000000000 of a time is too big\n");
}

#[test]
fn a_wrong_use_of_time_is_refused() {
    assert_eq!(
        error("main {\n    print(now(1))\n}\n"),
        "main.hl:2:11: wrong number of arguments for `now`: 0 needed, 1 given"
    );
    assert_eq!(
        error("main {\n    sleep\n}\n"),
        "main.hl:2:5: wrong number of arguments for `sleep`: 1 needed, 0 given"
    );
    assert_eq!(
        error("main {\n    print(time(2026, 1))\n}\n"),
        "main.hl:2:11: wrong number of arguments for `time`: 6 needed, 2 given"
    );
    assert_eq!(
        error("main {\n    sleep(\"a\")\n}\n"),
        "main.hl:2:11: an `F64` is needed here, but this is a `Text`"
    );
    assert_eq!(
        error("now = 1\n\nmain {\n    print(now)\n}\n"),
        "main.hl:1:1: `now` belongs to the standard library, a program cannot define it"
    );
}

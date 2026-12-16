//! The C that hilen writes checks its numbers through the functions of
//! `std/number.h` and writes no check of its own.

use super::c_of_programs;

#[test]
fn the_c_of_hilen_writes_no_check_in_place() {
    let mut found = Vec::new();
    for (file, c) in c_of_programs(&["tests/sources", "examples", "benchmarks"]) {
        for (at, line) in c.lines().enumerate() {
            if line.contains("ckd_") || line.contains("hilen_fail(") {
                found.push(format!(
                    "{}, line {} of the C: {}",
                    file.display(),
                    at + 1,
                    line.trim()
                ));
            }
        }
    }
    assert!(found.is_empty(), "{}", found.join("\n"));
}

//! `math test`: builds the tests of a program or a project into 1 program,
//! and runs each test in a program of its own, so a test that stops cannot
//! stop the others.

use std::{
    io::{self, Read, Write, pipe, stdout},
    path::Path,
    process::{Command, ExitCode, Stdio},
    time::Instant,
};

use crate::{
    build::{Failed, Made, Start, build},
    error::Error,
    options::Wanted,
    tell_times, with_program,
};

/// How the tests ended.
struct Ran {
    passed: usize,
    failed: usize,
}

/// Builds the tests of the program or the project at `source` and runs
/// each. A passed test is 1 line, `ok` and its name. A failed one is
/// `failed` and its name, then what it printed, with an indent. The last
/// line counts both. The exit code is 1 when a test failed. `wanted` are
/// the flags of the build.
pub fn test(source: &Path, wanted: &Wanted) -> Result<ExitCode, Failed> {
    let started = Instant::now();
    let Made::Program { place, fresh } = build(source, Start::Tests, wanted)? else {
        return Err(Error::new("a build of the tests made no program").into());
    };
    let built = started.elapsed();
    let ran = with_program(place, run_all)?;
    tell_times(fresh, built, started.elapsed() - built);
    Ok(if ran.failed == 0 {
        ExitCode::SUCCESS
    } else {
        ExitCode::FAILURE
    })
}

/// Runs each test of the program at `path`, in the order the program lists
/// them.
fn run_all(path: &Path) -> Result<Ran, Failed> {
    let listed = Command::new(path)
        .stdin(Stdio::null())
        .output()
        .map_err(|error| cannot_start(&error))?;
    if !listed.status.success() {
        return Err(Error::new(format!(
            "the program of the tests did not list them: {}",
            String::from_utf8_lossy(&listed.stderr).trim_end()
        ))
        .into());
    }
    let names = String::from_utf8_lossy(&listed.stdout).into_owned();
    let mut ran = Ran {
        passed: 0,
        failed: 0,
    };
    let mut out = stdout();
    for (number, name) in names.lines().enumerate() {
        let (passed, printed) = run_one(path, number)?;
        let told = if passed {
            ran.passed += 1;
            format!("ok {name}\n")
        } else {
            ran.failed += 1;
            let lines: String = printed
                .lines()
                .map(|line| format!("    {line}\n"))
                .collect();
            format!("failed {name}\n{lines}")
        };
        write_out(&mut out, &told)?;
    }
    let summary = if names.is_empty() {
        "no tests\n".to_string()
    } else {
        format!("{} passed, {} failed\n", ran.passed, ran.failed)
    };
    write_out(&mut out, &summary)?;
    Ok(ran)
}

/// Runs the test `number` in a program of its own. Gives whether it
/// passed, and what it printed to stdout and stderr in the order it
/// printed it.
fn run_one(path: &Path, number: usize) -> Result<(bool, String), Failed> {
    let fault = |error: io::Error| Error::new(format!("cannot read a test: {error}"));
    let (mut reader, writer) = pipe().map_err(fault)?;
    let both = writer.try_clone().map_err(fault)?;
    // The command holds the only writers, so the pipe ends with the test.
    let mut child = Command::new(path)
        .arg(number.to_string())
        .stdin(Stdio::null())
        .stdout(writer)
        .stderr(both)
        .spawn()
        .map_err(|error| cannot_start(&error))?;
    let mut bytes = Vec::new();
    reader.read_to_end(&mut bytes).map_err(fault)?;
    let status = child.wait().map_err(fault)?;
    let mut printed = String::from_utf8_lossy(&bytes).into_owned();
    // A test that a signal ended has no exit code and printed no reason.
    if status.code().is_none() {
        printed.push_str(&format!("the test ended with {status}\n"));
    }
    Ok((status.success(), printed))
}

fn cannot_start(error: &io::Error) -> Failed {
    Error::new(format!("cannot start the program of the tests: {error}")).into()
}

fn write_out(out: &mut impl Write, text: &str) -> Result<(), Failed> {
    out.write_all(text.as_bytes())
        .and_then(|()| out.flush())
        .map_err(|error| Error::new(format!("math test: cannot write: {error}")).into())
}

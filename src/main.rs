mod ast;
mod build;
mod cache;
mod check;
mod codegen;
mod error;
mod format;
mod header;
mod lexer;
mod libfile;
mod library;
mod link;
mod lsp;
mod names;
mod number;
mod parser;
mod project;
#[cfg(unix)]
mod slot;
mod target;
mod typed;

use std::{
    env::args,
    io::{Read, Write, stdin, stdout},
    path::Path,
    process::{Command, ExitCode, ExitStatus},
    time::{Duration, Instant},
};

use crate::{
    build::{Failed, Made, Place, build, header_of},
    error::Error,
    format::{Refused, format},
    lsp::serve,
};
#[cfg(unix)]
use crate::{
    cache::root,
    slot::{Held, take},
};

/// The word after `math` that starts the language server.
const SERVER: &str = "lsp";
/// The word after `math` that builds a program and starts it.
const RUN: &str = "run";
/// The word after `math` that formats the program on stdin.
const FORMAT: &str = "fmt";
/// The word after `math` that prints the header of a library.
const HEADER: &str = "header";
/// The name of the text on stdin in the place of a mistake, like
/// `<stdin>:2:5`. An editor knows by it that the code only does not parse
/// yet.
const STDIN: &str = "<stdin>";

fn main() -> ExitCode {
    let arguments: Vec<String> = args().skip(1).collect();
    let outcome = match arguments.as_slice() {
        [word] if word == SERVER => serve()
            .map(|()| ExitCode::SUCCESS)
            .map_err(|error| error.describe("math lsp")),
        [word] if word == FORMAT => fmt(),
        [word, file] if word == RUN => run(Path::new(file), None).map_err(told(file)),
        [word, file, function] if word == RUN => {
            run(Path::new(file), Some(function)).map_err(told(file))
        }
        [word, file] if word == HEADER => header_of(Path::new(file))
            .map_err(told(file))
            .and_then(|text| print(&text, "math header")),
        [file] => build(Path::new(file), None)
            .map(|_| ExitCode::SUCCESS)
            .map_err(told(file)),
        _ => {
            eprintln!(
                "usage: math <file.math or project folder>\n       math run <file.math or project folder> [function that takes no value]\n       math header <library file or project folder>\n       math fmt < file.math\n       math lsp"
            );
            return ExitCode::from(2);
        }
    };
    outcome.unwrap_or_else(|message| {
        eprintln!("{message}");
        ExitCode::FAILURE
    })
}

/// Tells a failed build as a line for a person. `file` is the path the
/// build was asked for.
fn told(file: &str) -> impl Fn(Failed) -> String + '_ {
    move |failed| failed.error.describe_in(file, &failed.texts)
}

/// Writes a text to stdout. `job` names the command in a message.
fn print(text: &str, job: &str) -> Result<ExitCode, String> {
    stdout()
        .write_all(text.as_bytes())
        .map_err(|error| format!("{job}: cannot write the text: {error}"))?;
    Ok(ExitCode::SUCCESS)
}

/// A time as a person reads it: `12.3 ms` below a second, `1.25 s` from
/// there on.
fn span(time: Duration) -> String {
    if time < Duration::from_secs(1) {
        format!("{:.1} ms", time.as_secs_f64() * 1000.0)
    } else {
        format!("{:.2} s", time.as_secs_f64())
    }
}

/// The program at `built` in a kept program file, on a mac, where the
/// first start of a new program file is slow. None on other systems, when
/// every kept file is held, and when none can be written: the program then
/// starts from the file it was built into.
#[cfg(unix)]
fn kept_program(built: &Path) -> Option<Held> {
    if !cfg!(target_os = "macos") {
        return None;
    }
    let folder = root()?.join("run");
    match take(&folder, built) {
        Ok(held) => held,
        Err(error) => {
            eprintln!(
                "math: the program starts from a new file, no kept one could be written: {error}"
            );
            None
        }
    }
}

/// Reads a program on stdin and prints it formatted. A text that does not
/// parse prints nothing, the error names the place of the mistake.
fn fmt() -> Result<ExitCode, String> {
    let mut source = String::new();
    stdin()
        .read_to_string(&mut source)
        .map_err(|error| format!("math fmt: cannot read the text: {error}"))?;
    let text = match format(&source) {
        Ok(text) => text,
        Err(Refused::Unparsed(error)) => return Err(error.describe(STDIN)),
        Err(Refused::Changed) => {
            return Err(
                "math fmt: the formatted text would not read as the same code, so it is not given"
                    .to_string(),
            );
        }
    };
    print(&text, "math fmt")
}

/// Builds the program into its `target` folder, starts it and gives its
/// exit code. A program whose sources did not change is not built again.
/// `start` is the function it starts in, `main` with none. A function that
/// gives a value prints it. When the program has ended, 1 line says how
/// long the build took and how long the program ran. It goes to stderr, so
/// what the program printed stays as it is.
fn run(source: &Path, start: Option<&str>) -> Result<ExitCode, Failed> {
    let started = Instant::now();
    let (place, fresh) = match build(source, start)? {
        Made::Program { place, fresh } => (place, fresh),
        Made::Library => {
            let problem = "this project has no `main`, so it is a library and cannot run";
            return Err(Error::new(problem).into());
        }
    };
    let built = started.elapsed();
    let (status, ran) = match place {
        Place::Target(program) => {
            let held = program
                .hold()
                .map_err(|error| Error::new(format!("cannot hold the program: {error}")))?;
            let ran = started_program(&program.path)?;
            if let Err(error) = held.unlock() {
                eprintln!("math: the program was not given back to the next build: {error}");
            }
            ran
        }
        Place::Loose { path, folder } => {
            #[cfg(unix)]
            let held = kept_program(&path);
            #[cfg(unix)]
            let path = held.as_ref().map_or(path, |held| held.program.clone());
            let ran = started_program(&path)?;
            #[cfg(unix)]
            if let Some(held) = held
                && let Err(error) = held.free()
            {
                eprintln!("math: the kept program file was not given back: {error}");
            }
            drop(folder);
            ran
        }
    };
    if fresh {
        eprintln!("no change since the last build, ran in {}", span(ran));
    } else {
        eprintln!("built in {}, ran in {}", span(built), span(ran));
    }
    // A program that a signal ended has no code.
    let code = status.code().and_then(|code| u8::try_from(code).ok());
    Ok(code.map_or(ExitCode::FAILURE, ExitCode::from))
}

/// Starts the program at `path` and waits for its end. Gives how it ended
/// and how long it ran.
fn started_program(path: &Path) -> Result<(ExitStatus, Duration), Failed> {
    let started = Instant::now();
    let status = Command::new(path)
        .status()
        .map_err(|error| Error::new(format!("cannot start the program: {error}")))?;
    Ok((status, started.elapsed()))
}

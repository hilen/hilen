mod ast;
mod build;
mod c_mode;
mod cache;
mod cdecl;
mod check;
mod compare;
mod error;
mod explicit;
mod export;
mod format;
mod header_names;
mod layout;
mod lexer;
mod libfile;
mod library;
mod link;
mod lsp;
mod macros;
mod meta;
mod names;
mod number;
mod options;
mod parser;
mod project;
mod script;
#[cfg(unix)]
mod slot;
mod target;
mod testing;
mod typed;

#[cfg(unix)]
use std::os::unix::process::CommandExt;
use std::{
    env::args,
    io::{Read, Write, stdin, stdout},
    path::{Path, PathBuf},
    process::{Command, ExitCode, ExitStatus},
    time::{Duration, Instant},
};

use crate::{
    build::{
        Failed, Made, Place, Start, build,
        c_view::c_of,
        explicit::{explicit_of, export_of},
    },
    compare::{Asked, RUNS, compare},
    error::Error,
    format::{Refused, format},
    lsp::serve,
    options::Wanted,
    testing::test,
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
/// The word after `math` that builds the tests of a program and runs each.
const TEST: &str = "test";
/// The word in front of the arguments that `math run` passes on to the
/// program.
const ARGUMENTS: &str = "--";
/// The word after `math` that formats the program on stdin.
const FORMAT: &str = "fmt";
/// The word after `math` that prints what a library exports.
const EXPORT: &str = "export";
/// The word after `math` that prints the explicit code of a file.
const EXPLICIT: &str = "explicit";
/// The word after `math` that prints the C of a file, see `c_mode`.
const C: &str = "c";
/// The word after `math` that compares a program with variants of its C,
/// see `compare`.
const COMPARE: &str = "compare";
/// The flag of `math compare` that says how many times each program runs.
const RUNS_FLAG: &str = "--runs";
/// The flag of `math compare` that names the folder for the disassembly.
const ASM_FLAG: &str = "--asm";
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
        [word, rest @ ..] if word == RUN => {
            let (wanted, rest) = build_flags(rest);
            let Some((file, rest)) = rest.split_first() else {
                return usage();
            };
            match run_words(rest) {
                Some((start, passed)) => {
                    run(Path::new(file), start, passed, &wanted, true).map_err(told(file))
                }
                None => return usage(),
            }
        }
        [word, rest @ ..] if word == TEST => match build_flags(rest) {
            (wanted, [file]) => test(Path::new(file), &wanted).map_err(told(file)),
            _ => return usage(),
        },
        [word, file] if word == EXPORT => export_of(Path::new(file))
            .map_err(told(file))
            .and_then(|text| print(&text, "math export")),
        [word, file] if word == EXPLICIT => explicit_of(Path::new(file))
            .map_err(told(file))
            .and_then(|text| print(&text, "math explicit")),
        [word, rest @ ..] if word == COMPARE => match compare_words(rest) {
            Some((asked, file)) => compare(&asked)
                .map(|same| {
                    if same {
                        ExitCode::SUCCESS
                    } else {
                        ExitCode::FAILURE
                    }
                })
                .map_err(told(file)),
            None => return usage(),
        },
        [word, file] if word == C => c_of(Path::new(file))
            .map_err(told(file))
            .and_then(|code| print(&code.text, "math c")),
        [file, passed @ ..] if script::is_script(Path::new(file)) => run(
            Path::new(file),
            Start::Main,
            passed,
            &Wanted::default(),
            false,
        )
        .map_err(told(file)),
        words => match build_flags(words) {
            (wanted, [file]) => build(Path::new(file), Start::Main, &wanted)
                .map(|_| ExitCode::SUCCESS)
                .map_err(told(file)),
            _ => return usage(),
        },
    };
    outcome.unwrap_or_else(|message| {
        eprintln!("{message}");
        ExitCode::FAILURE
    })
}

/// The flags of a build in front of the file, and the words behind them.
fn build_flags(words: &[String]) -> (Wanted, &[String]) {
    let mut wanted = Wanted::default();
    let taken = words
        .iter()
        .take_while(|word| *word != ARGUMENTS && wanted.take(word))
        .count();
    (wanted, &words[taken..])
}

/// What `math compare` is asked by the words behind `compare`: build
/// flags, the program, then its variants, `--runs` and `--asm` in any
/// order. Gives the path of the program as written too. None for words
/// that ask nothing of it.
fn compare_words(words: &[String]) -> Option<(Asked<'_>, &str)> {
    let (wanted, rest) = build_flags(words);
    let (file, mut rest) = rest.split_first()?;
    let mut asked = Asked {
        path: Path::new(file),
        wanted,
        variants: Vec::new(),
        runs: RUNS,
        asm: None,
    };
    while let Some((word, more)) = rest.split_first() {
        rest = match (word.as_str(), more) {
            (RUNS_FLAG, [count, more @ ..]) => {
                asked.runs = count.parse().ok().filter(|runs| *runs > 0)?;
                more
            }
            (ASM_FLAG, [folder, more @ ..]) => {
                asked.asm = Some(PathBuf::from(folder));
                more
            }
            (flag, _) if flag.starts_with('-') => return None,
            _ => {
                asked.variants.push(PathBuf::from(word));
                more
            }
        };
    }
    Some((asked, file))
}

/// Tells how to call `math`.
fn usage() -> ExitCode {
    eprintln!(
        "usage: math <script with #!/usr/bin/env math> [arguments]\n       math [build flags] <file.math or project folder>\n       math run [build flags] <file.math or project folder> [function that takes no value] [-- arguments]\n       math test [build flags] <file.math or project folder>\n       math export <library file or project folder>\n       math explicit <file.math>\n       math c <file.math or library folder>\n       math compare [build flags] <file.math or project folder> [<file>.<label>.c ...] [--runs N] [--asm folder]\n       math fmt < file.math\n       math lsp\nbuild flags: --release for the profile `release`, -O0 to -O3, -Os, -g, -g0, -flto, -fno-lto, and any other flag of cc"
    );
    ExitCode::from(2)
}

/// Where `math run` starts the program and the arguments it passes on,
/// from the words behind the file: a function or none, then `--` and the
/// arguments or nothing. None for any other words.
fn run_words(words: &[String]) -> Option<(Start<'_>, &[String])> {
    let (start, rest) = match words {
        [function, rest @ ..] if function != ARGUMENTS => (Start::Function(function), rest),
        rest => (Start::Main, rest),
    };
    match rest {
        [] => Some((start, &[])),
        [word, passed @ ..] if word == ARGUMENTS => Some((start, passed)),
        _ => None,
    }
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
        // A list of names, like `export.math`, reads as no code.
        Err(Refused::Unparsed(error)) => match export::format(&source) {
            Some(text) => text,
            None => return Err(error.describe(STDIN)),
        },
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
/// `start` says where it starts, and `passed` are its arguments. A function
/// that gives a value prints it.
/// When the program has ended, 1 line says how long the build took and how
/// long the program ran. It goes to stderr, so what the program printed
/// stays as it is.
fn run(
    source: &Path,
    start: Start,
    passed: &[String],
    wanted: &Wanted,
    times: bool,
) -> Result<ExitCode, Failed> {
    let started = Instant::now();
    let (place, fresh) = match build(source, start, wanted)? {
        Made::Program { place, fresh } => (place, fresh),
        Made::Library => {
            let problem = "this project has no `main`, so it is a library and cannot run";
            return Err(Error::new(problem).into());
        }
    };
    let built = started.elapsed();
    let (status, ran) = with_program(place, |path| {
        let mut command = Command::new(path);
        #[cfg(unix)]
        if !times || script::is_script(source) {
            command.arg0(source);
        }
        started_program(command, passed)
    })?;
    if times {
        tell_times(fresh, built, ran);
    }
    // A program that a signal ended has no code.
    let code = status.code().and_then(|code| u8::try_from(code).ok());
    Ok(code.map_or(ExitCode::FAILURE, ExitCode::from))
}

/// Says on stderr how long the build took and how long the program ran.
/// `fresh` says nothing changed since the last build.
fn tell_times(fresh: bool, built: Duration, ran: Duration) {
    if fresh {
        eprintln!("no change since the last build, ran in {}", span(ran));
    } else {
        eprintln!("built in {}, ran in {}", span(built), span(ran));
    }
}

/// Does `job` with the path of a built program. A program in `target` is
/// held while the job runs, so no build writes over it.
fn with_program<T>(
    place: Place,
    job: impl FnOnce(&Path) -> Result<T, Failed>,
) -> Result<T, Failed> {
    match place {
        Place::Target(program) => {
            let held = program
                .hold()
                .map_err(|error| Error::new(format!("cannot hold the program: {error}")))?;
            let done = job(&program.path)?;
            if let Err(error) = held.unlock() {
                eprintln!("math: the program was not given back to the next build: {error}");
            }
            Ok(done)
        }
        Place::Loose { path, folder } => {
            #[cfg(unix)]
            let held = kept_program(&path);
            #[cfg(unix)]
            let path = held.as_ref().map_or(path, |held| held.program.clone());
            let done = job(&path)?;
            #[cfg(unix)]
            if let Some(held) = held
                && let Err(error) = held.free()
            {
                eprintln!("math: the kept program file was not given back: {error}");
            }
            drop(folder);
            Ok(done)
        }
    }
}

fn started_program(
    mut command: Command,
    passed: &[String],
) -> Result<(ExitStatus, Duration), Failed> {
    let started = Instant::now();
    let status = command
        .args(passed)
        .status()
        .map_err(|error| Error::new(format!("cannot start the program: {error}")))?;
    Ok((status, started.elapsed()))
}

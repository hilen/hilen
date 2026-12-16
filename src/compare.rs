//! `hl compare`: a program as hilen writes its C, next to variants with C
//! files changed by hand. Each one is built like the program, with the
//! same flags, the same standard library and the same link, then run and
//! taken apart. So a change of the C that hilen writes is weighed before it
//! goes into the compiler.
//!
//! A variant is a C file named like `main.fast.c`. It takes the place of
//! `main.c`, and `fast` is its label. Files with the same label make 1
//! variant.

use std::{
    fs::{copy, create_dir_all, read_to_string, write},
    path::{Path, PathBuf},
    process::{Command, Stdio},
    time::{Duration, Instant},
};

use tempfile::tempdir;

use crate::{
    build::{Failed, Made, Place, Start, Swap, build, build_swapped},
    error::Error,
    options::Wanted,
};

/// The label of the program as hilen writes it.
const HILEN: &str = "hilen";
/// How many times each program runs for its time when the command does
/// not say.
pub const RUNS: usize = 5;

/// What `hl compare` is asked.
pub struct Asked<'a> {
    pub path: &'a Path,
    pub wanted: Wanted,
    pub variants: Vec<PathBuf>,
    pub runs: usize,
    /// The folder the disassembly of each program goes into.
    pub asm: Option<PathBuf>,
}

/// A variant: its label and the C files it swaps, each by the name of the
/// file it takes the place of.
struct Variant {
    label: String,
    files: Vec<(String, String)>,
}

/// What a program printed and how it ended, for the check that each
/// variant does what the program does.
#[derive(PartialEq, Eq)]
struct Outcome {
    stdout: Vec<u8>,
    code: Option<i32>,
}

/// A built program in the folder of the comparison.
struct Compared {
    label: String,
    path: PathBuf,
    outcome: Outcome,
    best: Duration,
}

/// The instructions of a program: of its function `main`, where the link
/// inlines the static functions, and of all its code.
struct Counted {
    main: usize,
    all: usize,
}

/// Builds the program and each variant with the profile `release`, which
/// the flags of `asked` change, runs them, and prints 1 line for each.
/// Gives false when a variant prints another output or ends another way.
pub fn compare(asked: &Asked) -> Result<bool, Failed> {
    let variants = variants(&asked.variants)?;
    let mut wanted = asked.wanted.clone();
    wanted.release = true;
    let folder = tempdir().map_err(Error::backend)?;
    let made = build(asked.path, Start::Main, &wanted)?;
    let mut built = vec![(HILEN.to_string(), kept(made, folder.path(), HILEN)?)];
    for variant in &variants {
        let swap = Swap {
            label: &variant.label,
            files: &variant.files,
        };
        let made = build_swapped(asked.path, &wanted, &swap)?;
        built.push((
            variant.label.clone(),
            kept(made, folder.path(), &variant.label)?,
        ));
    }
    let mut compared = Vec::with_capacity(built.len());
    for (label, path) in built {
        let outcome = outcome(&path)?;
        compared.push(Compared {
            label,
            path,
            outcome,
            best: Duration::MAX,
        });
    }
    // The runs go in turns, so a slower moment of the machine hits every
    // program alike.
    for _ in 0..asked.runs {
        for program in &mut compared {
            program.best = program.best.min(timed(&program.path)?);
        }
    }
    if let Some(asm) = &asked.asm {
        create_dir_all(asm)
            .map_err(|error| Error::new(format!("cannot make {}: {error}", asm.display())))?;
    }
    let mut rows = vec![[
        "variant".to_string(),
        "output".to_string(),
        "main".to_string(),
        "all".to_string(),
        "bytes".to_string(),
        format!("best of {}", asked.runs),
    ]];
    let mut same = true;
    for program in &compared {
        let text = disassembly(&program.path)?;
        let counted = counted(&text);
        if let Some(asm) = &asked.asm {
            let path = asm.join(format!("{}.s", program.label));
            write(&path, plain(&text))
                .map_err(|error| Error::new(format!("cannot write {}: {error}", path.display())))?;
        }
        let output = if program.label == HILEN {
            "-"
        } else if program.outcome == compared[0].outcome {
            "same"
        } else {
            same = false;
            "differs"
        };
        let bytes = program
            .path
            .metadata()
            .map_err(|error| Error::new(format!("cannot read the program file: {error}")))?
            .len();
        rows.push([
            program.label.clone(),
            output.to_string(),
            counted.main.to_string(),
            counted.all.to_string(),
            bytes.to_string(),
            format!("{:.1} ms", program.best.as_secs_f64() * 1000.0),
        ]);
    }
    print!("{}", table(&rows));
    Ok(same)
}

/// The variants of the C files `paths`, in the order their labels come.
fn variants(paths: &[PathBuf]) -> Result<Vec<Variant>, Error> {
    let mut variants: Vec<Variant> = Vec::new();
    for path in paths {
        let name = path.file_name().unwrap_or_default().to_string_lossy();
        let Some((file, label)) = name
            .strip_suffix(".c")
            .and_then(|stem| stem.rsplit_once('.'))
            .filter(|(file, label)| !file.is_empty() && !label.is_empty())
        else {
            return Err(Error::new(format!(
                "a variant is a C file named like `main.fast.c`, which takes the place of `main.c`, but this is `{name}`"
            )));
        };
        if label == HILEN {
            return Err(Error::new(format!(
                "`{HILEN}` is the label of the program as hilen writes it, so `{name}` needs another one"
            )));
        }
        let text = read_to_string(path)
            .map_err(|error| Error::new(format!("cannot read {}: {error}", path.display())))?;
        let swapped = (format!("{file}.c"), text);
        match variants.iter_mut().find(|variant| variant.label == label) {
            Some(variant) => variant.files.push(swapped),
            None => variants.push(Variant {
                label: label.to_string(),
                files: vec![swapped],
            }),
        }
    }
    Ok(variants)
}

/// Copies the program a build made into `folder`, under its label.
fn kept(made: Made, folder: &Path, label: &str) -> Result<PathBuf, Failed> {
    let Made::Program { place, .. } = made else {
        return Err(Error::new(
            "this project has no `main`, so it is a library and has no program",
        )
        .into());
    };
    let built = match &place {
        Place::Target(program) => &program.path,
        Place::Loose { path, .. } => path,
    };
    let path = folder.join(label);
    copy(built, &path).map_err(|error| Error::new(format!("cannot copy the program: {error}")))?;
    Ok(path)
}

/// Runs the program at `path` and keeps what it printed and how it ended.
/// This first start is not timed: macOS checks a new program file then.
fn outcome(path: &Path) -> Result<Outcome, Error> {
    let output = Command::new(path)
        .stdin(Stdio::null())
        .stderr(Stdio::null())
        .output()
        .map_err(|error| Error::new(format!("cannot start {}: {error}", path.display())))?;
    Ok(Outcome {
        stdout: output.stdout,
        code: output.status.code(),
    })
}

/// How long the program at `path` runs, from its start to its end.
fn timed(path: &Path) -> Result<Duration, Error> {
    let started = Instant::now();
    Command::new(path)
        .stdin(Stdio::null())
        .stdout(Stdio::null())
        .stderr(Stdio::null())
        .status()
        .map_err(|error| Error::new(format!("cannot start {}: {error}", path.display())))?;
    Ok(started.elapsed())
}

/// The text `objdump -d` prints for the program at `path`. On a Mac it
/// reads the program as Mach-O, which names each function of the system a
/// call goes to, like `_malloc`.
fn disassembly(path: &Path) -> Result<String, Error> {
    let mut command = Command::new("objdump");
    if cfg!(target_os = "macos") {
        command.arg("--macho");
    }
    let output = command
        .args(["-d", "--no-show-raw-insn"])
        .arg(path)
        .output()
        .map_err(|error| {
            Error::new(format!(
                "cannot run `objdump`, which counts the instructions: {error}"
            ))
        })?;
    if !output.status.success() {
        return Err(Error::new(format!(
            "`objdump` could not take {} apart:\n{}",
            path.display(),
            String::from_utf8_lossy(&output.stderr)
        )));
    }
    Ok(String::from_utf8_lossy(&output.stdout).into_owned())
}

/// The instructions in the text of `objdump -d`.
fn counted(text: &str) -> Counted {
    let mut counted = Counted { main: 0, all: 0 };
    let mut in_main = false;
    for line in text.lines() {
        if let Some(name) = function(line) {
            // A Mac names the function `_main`.
            in_main = name == "main" || name == "_main";
        } else if instruction(line).is_some() {
            counted.all += 1;
            if in_main {
                counted.main += 1;
            }
        }
    }
    counted
}

/// The text of `objdump -d` with no address, so a diff of 2 programs shows
/// only the instructions that differ: each function as `<name>:`, each
/// instruction behind a tab.
fn plain(text: &str) -> String {
    let mut plain = String::new();
    for line in text.lines() {
        if let Some(name) = function(line) {
            plain.push_str("\n<");
            plain.push_str(name);
            plain.push_str(">:\n");
        } else if let Some(instruction) = instruction(line) {
            plain.push('\t');
            plain.push_str(&without_address(instruction));
            plain.push('\n');
        }
    }
    plain
}

/// The name of the function a line of `objdump -d` starts, like `main` of
/// `0000000000001139 <main>:`, or `_main` of `_main:` with `--macho`.
fn function(line: &str) -> Option<&str> {
    let head = line.trim_end().strip_suffix(':')?;
    if let Some((address, name)) = head
        .strip_suffix('>')
        .and_then(|head| head.split_once(" <"))
    {
        return is_hex(address).then_some(name);
    }
    // The first line names the program file by its path.
    let named = !head.is_empty()
        && !is_hex(head)
        && !head.contains(|letter: char| letter.is_whitespace() || letter == '/');
    named.then_some(head)
}

/// The instruction of a line of `objdump -d`, like `ret` of
/// `100000460: \tret`. The first line names the program file by its full
/// path, which is no number.
fn instruction(line: &str) -> Option<&str> {
    let (address, rest) = line.trim_start().split_once(':')?;
    let rest = rest.trim();
    (is_hex(address) && !rest.is_empty()).then_some(rest)
}

/// The instruction with the address in front of the name it jumps to or
/// reads taken out, like `bl <_free>` of `bl 0x100000ad4 <_free>` or of
/// `bl 0x100000ad4 ; symbol stub for: _free`.
fn without_address(instruction: &str) -> String {
    let (head, name) = if let Some(split) = instruction.split_once(" ; symbol stub for: ") {
        split
    } else if let Some((head, name)) = instruction.rsplit_once(" <") {
        (head, name.strip_suffix('>').unwrap_or(name))
    } else {
        return instruction.to_string();
    };
    let kept = head.trim_end_matches(|letter: char| letter.is_ascii_hexdigit() || letter == 'x');
    if kept.len() == head.len() || !kept.ends_with([' ', '\t', ',']) {
        return instruction.to_string();
    }
    format!("{} <{name}>", kept.trim_end())
}

fn is_hex(text: &str) -> bool {
    !text.is_empty() && text.chars().all(|letter| letter.is_ascii_hexdigit())
}

/// The rows as columns, the first one the head, each column as wide as its
/// widest cell.
fn table<const N: usize>(rows: &[[String; N]]) -> String {
    let mut widths = [0; N];
    for row in rows {
        for (width, cell) in widths.iter_mut().zip(row) {
            *width = (*width).max(cell.len());
        }
    }
    let mut text = String::new();
    for row in rows {
        let cells: Vec<String> = row
            .iter()
            .zip(widths)
            .map(|(cell, width)| format!("{cell:<width$}"))
            .collect();
        text.push_str(cells.join("  ").trim_end());
        text.push('\n');
    }
    text
}

#[cfg(test)]
mod tests {
    use super::*;

    const MAC: &str = "/tmp/x/hilen:
(__TEXT,__text) section
_helper:
100000460:\tret
_main:
100000464:\tsub\tsp, sp, #0x30
100000468:\tbl\t0x10000045c ; symbol stub for: _malloc
10000046c:\tbl\t_helper
100000470:\tret
";

    const LINUX: &str = "/tmp/x/hl:     file format elf64-x86-64

Disassembly of section .text:

0000000000001139 <main>:
    1139:\tpush   %rbp
    113a:\tcall   1020 <malloc@plt>
    113f:\tret
";

    #[test]
    fn the_instructions_of_main_and_of_all_are_counted() {
        let mac = counted(MAC);
        assert_eq!((mac.main, mac.all), (4, 5));
        let linux = counted(LINUX);
        assert_eq!((linux.main, linux.all), (3, 3));
    }

    #[test]
    fn the_plain_text_has_no_address() {
        assert_eq!(
            plain(MAC),
            "\n<_helper>:\n\tret\n\n<_main>:\n\tsub\tsp, sp, #0x30\n\tbl <_malloc>\n\tbl\t_helper\n\tret\n"
        );
        assert_eq!(
            plain(LINUX),
            "\n<main>:\n\tpush   %rbp\n\tcall <malloc@plt>\n\tret\n"
        );
    }

    #[test]
    fn a_variant_names_the_file_it_swaps_and_its_label() {
        let error = |name: &str| {
            variants(&[PathBuf::from(name)])
                .err()
                .map(|error| error.message().to_string())
        };
        assert_eq!(
            error("main.c").as_deref(),
            Some(
                "a variant is a C file named like `main.fast.c`, which takes the place of `main.c`, but this is `main.c`"
            )
        );
        assert_eq!(
            error("main.hilen.c").as_deref(),
            Some(
                "`hilen` is the label of the program as hilen writes it, so `main.hilen.c` needs another one"
            )
        );
    }
}

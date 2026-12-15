//! The C files of a build and their object files. Each Math file is 1 C
//! file, see `c_mode`, and `cc` compiles the C files at the same time. An
//! object is kept under a name made from its C and the flags, so a build
//! compiles only the C files that changed.

use std::{
    collections::BTreeSet,
    fs::{create_dir_all, read_to_string, rename, write},
    path::{Path, PathBuf},
    process::{Child, Command, Stdio, id},
    thread::available_parallelism,
};

use super::COMPILER;
use crate::{
    c_mode::{self, Part, StdHeaders},
    cache::{name_of, trim},
    error::{Error, Origin},
    library::HEADERS,
    link::CLinks,
    options::Options,
    typed::Program,
};

/// The ending of an object file.
const OBJECT: &str = "o";

/// The C of 1 Math file, with the name of its C file.
pub(super) struct CFile {
    pub(super) name: String,
    pub(super) text: String,
}

/// The C files of a build.
pub(super) struct CFiles {
    pub(super) files: Vec<CFile>,
    /// What their link needs for their C functions.
    pub(super) links: CLinks,
    /// The symbols of their functions that another unit links.
    pub(super) linked: Vec<String>,
}

/// The C files of the Math files `parts`, each an origin with the name of
/// its file. The first one holds the `main` of a build of the tests.
/// `args` tells that a library the program links calls `args`. `others`
/// are the symbols the library files of the link give, and `std` what the
/// headers of the standard library declare.
pub(super) fn c_files(
    program: &Program,
    parts: &[(Origin, String)],
    args: bool,
    others: &[String],
    std: &StdHeaders,
) -> Result<CFiles, Error> {
    let (across, args) = if parts.len() > 1 {
        let (across, called) = first_round(program, parts, std)?;
        (across, args || called)
    } else {
        (BTreeSet::new(), args)
    };
    let linked = c_mode::linked_symbols(program, &across, others)?;
    let mut files = Vec::with_capacity(parts.len());
    let mut links = CLinks::default();
    for (at, (origin, file)) in parts.iter().enumerate() {
        let part = Part {
            origin: *origin,
            across: &across,
            entry: at == 0,
            args,
            std,
        };
        let made = c_mode::write(program, part)?;
        links.add(&made.links);
        files.push(CFile {
            name: c_name(file),
            text: made.text,
        });
    }
    Ok(CFiles {
        files,
        links,
        linked,
    })
}

/// What a first round of C finds in the Math files of `parts`: the
/// functions that one of them calls from another one, which have the same
/// name in both C files, and whether one of them calls `args`.
pub(super) fn first_round(
    program: &Program,
    parts: &[(Origin, String)],
    std: &StdHeaders,
) -> Result<(BTreeSet<usize>, bool), Error> {
    let none = BTreeSet::new();
    let mut across = BTreeSet::new();
    let mut args = false;
    for (at, (origin, _)) in parts.iter().enumerate() {
        let part = Part {
            origin: *origin,
            across: &none,
            entry: at == 0,
            args: false,
            std,
        };
        let made = c_mode::write(program, part)?;
        across.extend(made.across);
        args |= made.links.args;
    }
    Ok((across, args))
}

/// The name of the C file of the Math file `file`, like `main.c` for
/// `main.math`. A file in a folder of the project gets the folder in its
/// name.
fn c_name(file: &str) -> String {
    let stem = file.strip_suffix(".math").unwrap_or(file);
    format!("{}.c", stem.replace(['/', '\\'], "_"))
}

/// The object files of the C files, in their order, in `folder`. The C
/// files stay there next to them, so a debugger finds the code of debug
/// info. `most` is how many objects the folder keeps, and `std` holds the
/// headers of the Math files of the standard library.
pub(super) fn objects(
    files: &[CFile],
    folder: &Path,
    options: &Options,
    most: usize,
    std: &StdHeaders,
) -> Result<Vec<PathBuf>, Error> {
    let flags = options.compile_flags();
    let named = flags.join(" ");
    let cannot = |path: &Path, error: std::io::Error| {
        Error::new(format!("cannot write {}: {error}", path.display()))
    };
    create_dir_all(folder).map_err(|error| cannot(folder, error))?;
    let headers = HEADERS
        .iter()
        .map(|header| (header.name, header.text))
        .chain(
            std.files
                .iter()
                .map(|(name, text)| (name.as_str(), text.as_str())),
        );
    for (name, text) in headers.clone() {
        let path = folder.join(name);
        write_new(&path, text).map_err(|error| cannot(&path, error))?;
    }
    let mut paths = Vec::with_capacity(files.len());
    let mut jobs = Vec::new();
    for file in files {
        let mut parts = vec![COMPILER.as_bytes()];
        parts.extend(headers.clone().map(|(_, text)| text.as_bytes()));
        parts.extend([file.text.as_bytes(), named.as_bytes()]);
        let name = name_of(&parts);
        let object = folder.join(format!("{name}.{OBJECT}"));
        let source = folder.join(&file.name);
        write_new(&source, &file.text).map_err(|error| cannot(&source, error))?;
        // 2 files with the same C, like 2 with no code, have 1 object.
        let asked = jobs.iter().any(|(_, queued)| *queued == object);
        if !object.is_file() && !asked {
            jobs.push((source, object.clone()));
        }
        paths.push(object);
    }
    compile_all(&jobs, folder, &flags)?;
    if !jobs.is_empty()
        && let Err(error) = trim(folder, OBJECT, most)
    {
        eprintln!("math: {} was not trimmed: {error}", folder.display());
    }
    Ok(paths)
}

/// Writes `text` to `path` when the file has another text. Another build
/// can read the file at the same time, so the text goes into a file of this
/// build first, and a rename puts it in place whole.
fn write_new(path: &Path, text: &str) -> std::io::Result<()> {
    if read_to_string(path).is_ok_and(|there| there == text) {
        return Ok(());
    }
    let own = partial(path);
    write(&own, text)?;
    rename(&own, path)
}

/// A file next to `path` that only this build writes.
fn partial(path: &Path) -> PathBuf {
    let mut name = path.file_name().unwrap_or_default().to_os_string();
    name.push(format!(".{}.part", id()));
    path.with_file_name(name)
}

/// Compiles each C file of `jobs` into its object, as many at the same
/// time as the machine has cores. An object is written under a name of
/// this build first, so a build that stops leaves no half of one, and 2
/// builds that make the same object do not meet.
fn compile_all(jobs: &[(PathBuf, PathBuf)], folder: &Path, flags: &[String]) -> Result<(), Error> {
    let cores = available_parallelism().map_or(1, usize::from);
    for wave in jobs.chunks(cores) {
        let mut running: Vec<(Child, &Path, PathBuf, &Path)> = Vec::with_capacity(wave.len());
        for (source, object) in wave {
            let partial = partial(object);
            let child = Command::new("cc")
                .args(flags)
                .arg("-iquote")
                .arg(folder)
                .arg("-c")
                .arg(source)
                .arg("-o")
                .arg(&partial)
                .stdin(Stdio::null())
                .stdout(Stdio::null())
                .stderr(Stdio::piped())
                .spawn()
                .map_err(|error| Error::new(format!("cannot run `cc`: {error}")))?;
            running.push((child, source, partial, object));
        }
        for (child, source, partial, object) in running {
            let done = child
                .wait_with_output()
                .map_err(|error| Error::new(format!("cannot run `cc`: {error}")))?;
            if !done.status.success() {
                return Err(Error::new(format!(
                    "`cc` could not compile {}:\n{}",
                    source.display(),
                    String::from_utf8_lossy(&done.stderr)
                )));
            }
            rename(&partial, object).map_err(|error| {
                Error::new(format!("cannot write {}: {error}", object.display()))
            })?;
        }
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_math_file_names_its_c_file() {
        assert_eq!(c_name("main.math"), "main.c");
        assert_eq!(c_name("shapes/round.math"), "shapes_round.c");
    }
}

//! The C files of a build and their object files. Each Hilen file is 1 C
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
    c_mode::{self, OwnHeaders, Part, StdHeaders, own_headers},
    cache::{name_of, trim},
    error::{Error, Origin},
    library::{HEADERS, STD_FOLDER},
    link::CLinks,
    options::Options,
    typed::Program,
};

/// The ending of an object file.
const OBJECT: &str = "o";

/// The C of 1 Hilen file, with the name of its C file.
pub(super) struct CFile {
    pub(super) name: String,
    pub(super) text: String,
    /// The C holds a function, see `CCode::code`.
    pub(super) code: bool,
}

/// The C files of a build.
pub(super) struct CFiles {
    pub(super) files: Vec<CFile>,
    /// What their link needs for their C functions.
    pub(super) links: CLinks,
    /// The symbols of their functions that another unit links.
    pub(super) linked: Vec<String>,
}

/// The C files of the Hilen files `parts`, each an origin with the name of
/// its file. The first one holds the `main` of a build of the tests.
/// `args` tells that a library the program links calls `args`. `others`
/// are the symbols the library files of the link give, and `std` what the
/// headers of the standard library declare. `names` are the name of the
/// project and of each library it uses, for their headers, see
/// `own_headers`. The standard library has none.
pub(super) fn c_files(
    program: &Program,
    parts: &[(Origin, String)],
    args: bool,
    others: &[String],
    (std, names): (&StdHeaders, Option<(&str, &[String])>),
) -> Result<CFiles, Error> {
    let (across, args) = if parts.len() > 1 {
        let (across, called) = first_round(program, parts, std)?;
        (across, args || called)
    } else {
        (BTreeSet::new(), args)
    };
    let linked = c_mode::linked_symbols(program, &across, others)?;
    let own = match names {
        Some(names) if parts.len() > 1 || !names.1.is_empty() => {
            own_headers(program, parts, &across, std, names)?
        }
        _ => OwnHeaders::default(),
    };
    let mut files = Vec::with_capacity(parts.len() + own.files.len());
    let mut links = CLinks::default();
    for (at, (origin, file)) in parts.iter().enumerate() {
        let part = Part {
            origin: *origin,
            across: &across,
            entry: at == 0,
            args,
            std,
            own: &own,
        };
        let made = c_mode::write(program, part)?;
        links.add(&made.links);
        files.push(CFile {
            name: c_name(file),
            text: made.text,
            code: made.code,
        });
    }
    files.extend(own.files.into_iter().map(|(name, text)| CFile {
        name,
        text,
        code: false,
    }));
    Ok(CFiles {
        files,
        links,
        linked,
    })
}

/// What a first round of C finds in the Hilen files of `parts`: the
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
            own: &OwnHeaders::default(),
        };
        let made = c_mode::write(program, part)?;
        across.extend(made.across);
        args |= made.links.args;
    }
    Ok((across, args))
}

/// The name of the C file of the Hilen file `file`, like `main.c` for
/// `main.hl`. A file in a folder of the project gets the folder in its
/// name.
fn c_name(file: &str) -> String {
    let stem = file.strip_suffix(".hl").unwrap_or(file);
    format!("{}.c", stem.replace(['/', '\\'], "_"))
}

/// The object files of the C files that hold code, in their order, in
/// `folder`. The C files stay there next to them, so a debugger finds the
/// code of debug info. `most` is how many objects the folder keeps, and
/// `std` holds the headers of the Hilen files of the standard library. They
/// go into the folder `std` of `folder` with `apart`, else next to the C
/// files, where the C of the standard library includes them.
pub(super) fn objects(
    files: &[CFile],
    folder: &Path,
    options: &Options,
    most: usize,
    (std, apart): (&StdHeaders, bool),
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
    let std_folder = if apart {
        folder.join(STD_FOLDER)
    } else {
        folder.to_path_buf()
    };
    create_dir_all(&std_folder).map_err(|error| cannot(&std_folder, error))?;
    for (name, text) in headers.clone() {
        let path = std_folder.join(name);
        write_new(&path, text).map_err(|error| cannot(&path, error))?;
    }
    let mut paths = Vec::with_capacity(files.len());
    let mut jobs = Vec::new();
    // A header of the project or of a library is a file with no code, and
    // the object of each C file changes with it too.
    let no_code: Vec<&[u8]> = files
        .iter()
        .filter(|file| !file.code)
        .map(|file| file.text.as_bytes())
        .collect();
    for file in files {
        let mut parts = vec![COMPILER.as_bytes()];
        parts.extend(headers.clone().map(|(_, text)| text.as_bytes()));
        parts.extend(no_code.iter().copied());
        parts.extend([file.text.as_bytes(), named.as_bytes()]);
        let name = name_of(&parts);
        let object = folder.join(format!("{name}.{OBJECT}"));
        let source = folder.join(&file.name);
        if let Some(parent) = source.parent() {
            create_dir_all(parent).map_err(|error| cannot(parent, error))?;
        }
        write_new(&source, &file.text).map_err(|error| cannot(&source, error))?;
        if !file.code {
            continue;
        }
        // 2 files with the same C, like 2 with no code, have 1 object.
        let asked = jobs.iter().any(|(_, queued)| *queued == object);
        if !object.is_file() && !asked {
            jobs.push((source, object.clone()));
        }
        paths.push(object);
    }
    compile_all(&jobs, folder, &std_folder, &flags)?;
    if !jobs.is_empty()
        && let Err(error) = trim(folder, OBJECT, most)
    {
        eprintln!("hl: {} was not trimmed: {error}", folder.display());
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
fn compile_all(
    jobs: &[(PathBuf, PathBuf)],
    folder: &Path,
    std_folder: &Path,
    flags: &[String],
) -> Result<(), Error> {
    let cores = available_parallelism().map_or(1, usize::from);
    for wave in jobs.chunks(cores) {
        let mut running: Vec<(Child, &Path, PathBuf, &Path)> = Vec::with_capacity(wave.len());
        for (source, object) in wave {
            let partial = partial(object);
            let child = Command::new("cc")
                .args(flags)
                .arg("-idirafter")
                .arg(std_folder)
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
    fn a_hilen_file_names_its_c_file() {
        assert_eq!(c_name("main.hl"), "main.c");
        assert_eq!(c_name("shapes/round.hl"), "shapes_round.c");
    }
}

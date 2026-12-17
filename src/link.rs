//! Links a program. The first link asks `cc`, which knows how this system
//! links, and keeps the line of the linker that `cc` prints. Every later
//! link starts the linker itself with that line.

mod line;
#[cfg(any(test, not(bootstrap)))]
mod list;

use std::{
    fs::{create_dir_all, write},
    path::{Path, PathBuf},
    process::Command,
};

use serde::{Deserialize, Serialize};
use tempfile::tempdir;

use self::line::{Learned, learn};
use crate::{
    cache::{keep, name_of, root},
    error::Error,
    library::{CFile, HEADERS, MEMORY_HEADER, SOURCES},
    options::{C_STANDARD, Options},
};

/// How `cc` compiles the standard library in a build with no LTO, also in
/// a build that does not optimize the program.
const STD_LEVEL: &str = "-O2";
/// The folder the C of the standard library is compiled in, and kept in.
const STD: &str = "std";
/// The C compiler, which also knows how this system links a program.
const CC: &str = "cc";
/// The folder the line of the linker and the small list of C functions
/// are kept in.
const LINKER: &str = "linker";
/// The file of the kept line.
const LINE: &str = "line.json";

/// What a link needs for the C functions a build calls.
#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct CLinks {
    pub libraries: Vec<String>,
    /// A C function of the system that the standard library does not name.
    pub unlisted: bool,
    /// The code calls `args`, so the `main` of the program keeps the
    /// arguments of the C `main`.
    pub args: bool,
}

impl CLinks {
    pub fn add(&mut self, other: &Self) {
        for library in &other.libraries {
            if !self.libraries.contains(library) {
                self.libraries.push(library.clone());
            }
        }
        self.unlisted |= other.unlisted;
        self.args |= other.args;
    }

    pub fn flags(&self) -> Vec<String> {
        self.libraries
            .iter()
            .map(|library| format!("-l{library}"))
            .collect()
    }
}

/// Links a program from the object files of its code, of the standard
/// library and of the libraries it uses, with the options of the build.
pub fn link(
    objects: &[PathBuf],
    c: &CLinks,
    options: &Options,
    output: &Path,
) -> Result<(), Error> {
    let mut flags = c.flags();
    if cfg!(target_os = "linux") {
        flags.push("-lpthread".to_string());
        flags.push("-latomic".to_string());
    }
    let dir = tempdir().map_err(Error::backend)?;
    let kept = root();
    let std_kept = kept.as_ref().map(|root| root.join(STD));
    let mut objects = objects.to_vec();
    objects.extend(std_objects(std_kept.as_deref(), dir.path(), options)?);
    // With LTO the optimizer runs while `cc` links, and another flag of
    // `cc` can change the link too, so such a link goes through `cc`.
    let link_flags = options.link_flags();
    if !link_flags.is_empty() {
        flags.extend(link_flags);
        return through_cc(&objects, &flags, output, false).map(drop);
    }
    let Some(folder) = kept.map(|root| root.join(LINKER)) else {
        // With no folder to keep the line in, every link goes through `cc`.
        return through_cc(&objects, &flags, output, false).map(drop);
    };
    let state = folder.join(LINE);
    let known = Learned::read(&state);
    if let Some(known) = &known {
        if !known.works {
            return through_cc(&objects, &flags, output, false).map(drop);
        }
        #[cfg(not(bootstrap))]
        let list = known.small.as_ref()
            .filter(|_| c.libraries.is_empty() && !c.unlisted)
            .and_then(|small| list::small_list(&folder, &small.target, &objects));
        // The seed compiler links before the Hilen object reader exists.
        #[cfg(bootstrap)]
        let list: Option<PathBuf> = None;
        if known.link(&objects, &flags, output, list.as_deref()) {
            return Ok(());
        }
    }
    // The first link with this folder, or a kept line that stopped
    // working, like after an update of the tools. `cc` links, and what it
    // prints says how.
    let Ok(said) = through_cc(&objects, &flags, output, true) else {
        // A mistake is told by a `cc` that prints nothing else.
        return through_cc(&objects, &flags, output, false).map(drop);
    };
    let learned = match (read_line(&said, &objects, &flags, output), known) {
        // `cc` links with the very line that failed here.
        (Some(new), Some(old)) if new.same_line(&old) => {
            eprintln!(
                "hl: the linker fails with the line `cc` starts it with, every link goes through `cc` now, delete {} to try again",
                state.display()
            );
            Learned {
                works: false,
                ..new
            }
        }
        (Some(new), _) => new,
        (None, _) => Learned::none(),
    };
    if let Err(error) = learned.keep(&state) {
        eprintln!("hl: the line of the linker was not kept for the next build: {error}");
    }
    Ok(())
}

/// The line of the linker in what `cc -v` printed for this link. `flags`
/// are the ones of the C libraries of this program, which the line leaves
/// out.
fn read_line(said: &str, objects: &[PathBuf], flags: &[String], output: &Path) -> Option<Learned> {
    let text = |path: &Path| path.to_string_lossy().into_owned();
    let objects: Vec<String> = objects.iter().map(|path| text(path)).collect();
    let mac = cfg!(target_os = "macos");
    // The line of a mac names its linker. On other systems it names a
    // helper of `cc`, so `cc` is asked for the linker.
    let linker = if mac { None } else { linker_of_cc() };
    learn(said, &objects, flags, &text(output), mac, linker)
}

/// The linker `cc` starts, as `cc` names it.
fn linker_of_cc() -> Option<String> {
    let result = Command::new(CC).arg("-print-prog-name=ld").output().ok()?;
    let name = String::from_utf8(result.stdout).ok()?;
    let name = name.trim();
    (result.status.success() && !name.is_empty()).then(|| name.to_string())
}

/// Links through `cc`. With `verbose` it also prints the line it starts
/// the linker with. Gives what `cc` printed.
fn through_cc(
    objects: &[PathBuf],
    flags: &[String],
    output: &Path,
    verbose: bool,
) -> Result<String, Error> {
    let mut command = Command::new(CC);
    if verbose {
        command.arg("-v");
    }
    command.args(objects).args(flags);
    // On Linux `pow` and the functions the standard library names, like
    // `sqrt`, are in the math library of C, which `cc` links only when it
    // is asked to. It stands behind the object files that need it.
    command.arg("-lm").arg("-o").arg(output);
    cc(command, "link the program")
}

/// Runs `cc` and gives what it printed. When it fails, that is the error.
/// `job` says what it was run for, like `link the program`.
fn cc(mut command: Command, job: &str) -> Result<String, Error> {
    let result = command
        .output()
        .map_err(|error| Error::new(format!("cannot run `cc`: {error}")))?;
    let said = String::from_utf8_lossy(&result.stderr).into_owned();
    if result.status.success() {
        Ok(said)
    } else {
        Err(Error::new(format!("`cc` could not {job}:\n{said}")))
    }
}

/// The flags `cc` compiles the standard library with for a build with
/// `options`.
fn std_flags(options: &Options) -> Vec<String> {
    if options.lto {
        return options.compile_flags();
    }
    let mut flags = vec![C_STANDARD.to_string(), STD_LEVEL.to_string()];
    if options.debug {
        flags.push("-g".to_string());
    }
    flags.extend(options.flags.iter().cloned());
    flags
}

/// The object files of the C of the standard library. `cc` compiles them 1
/// time for each set of flags, then they are taken from the folder `kept`,
/// so a build only links them. With no such folder, or one that cannot be
/// written, they are compiled into `scratch` for this build alone.
fn std_objects(
    kept: Option<&Path>,
    scratch: &Path,
    options: &Options,
) -> Result<Vec<PathBuf>, Error> {
    let flags = std_flags(options);
    let named = flags.join(" ");
    let files: Vec<&CFile> = SOURCES
        .iter()
        .chain(&HEADERS)
        .chain([&MEMORY_HEADER])
        .collect();
    let mut parts: Vec<&[u8]> = files.iter().map(|file| file.text.as_bytes()).collect();
    parts.push(named.as_bytes());
    let kept = kept.map(|folder| folder.join(name_of(&parts)));
    let objects: Vec<String> = SOURCES
        .iter()
        .map(|file| file.name.replace(".c", ".o"))
        .collect();
    if let Some(kept) = &kept
        && objects.iter().all(|object| kept.join(object).is_file())
    {
        return Ok(objects.iter().map(|object| kept.join(object)).collect());
    }
    let folder = scratch.join(STD);
    create_dir_all(&folder).map_err(Error::backend)?;
    for file in &files {
        write(folder.join(file.name), file.text).map_err(Error::backend)?;
    }
    let mut command = Command::new(CC);
    command
        .current_dir(&folder)
        .args(&flags)
        .arg("-c")
        .args(SOURCES.iter().map(|file| file.name));
    cc(command, "compile the standard library")?;
    let made: Vec<PathBuf> = objects.iter().map(|object| folder.join(object)).collect();
    let Some(kept) = kept else {
        return Ok(made);
    };
    let mut found = Vec::with_capacity(made.len());
    for (object, path) in objects.iter().zip(&made) {
        let target = kept.join(object);
        if let Err(error) = keep(path, &target) {
            eprintln!("hl: the standard library was not kept for the next build: {error}");
            return Ok(made);
        }
        found.push(target);
    }
    Ok(found)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_standard_library_is_compiled_once_and_then_taken_from_the_kept_folder() {
        let kept = tempdir().unwrap();
        let first = tempdir().unwrap();
        let made = std_objects(Some(kept.path()), first.path(), &Options::debug()).unwrap();
        assert_eq!(made.len(), SOURCES.len());
        assert!(
            made.iter()
                .all(|object| object.starts_with(kept.path()) && object.is_file()),
            "{made:?}"
        );
        // The second build finds them there and writes no source to compile.
        let second = tempdir().unwrap();
        let found = std_objects(Some(kept.path()), second.path(), &Options::debug()).unwrap();
        assert_eq!(found, made);
        assert!(!second.path().join(STD).exists());
    }

    #[test]
    fn with_no_kept_folder_the_standard_library_is_compiled_for_the_build_alone() {
        let scratch = tempdir().unwrap();
        let made = std_objects(None, scratch.path(), &Options::debug()).unwrap();
        assert_eq!(made.len(), SOURCES.len());
        assert!(
            made.iter()
                .all(|object| object.starts_with(scratch.path()) && object.is_file())
        );
    }
}

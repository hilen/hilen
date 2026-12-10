//! Links a program. The first link asks `cc`, which knows how this system
//! links, and keeps the line of the linker that `cc` prints. Every later
//! link starts the linker itself with that line.

mod line;
mod list;

use std::{
    fs::write,
    path::{Path, PathBuf},
    process::Command,
};

use tempfile::tempdir;

use self::{
    line::{Learned, learn},
    list::small_list,
};
use crate::{
    cache::{keep, name_of, root},
    codegen::CLinks,
    error::Error,
};

const RUNTIME: &str = include_str!("runtime.c");
/// How `cc` compiles the runtime. It is a part of the name the object file
/// of the runtime is kept under.
const RUNTIME_FLAGS: &str = "-O2";
/// The C compiler, which also knows how this system links a program.
const CC: &str = "cc";
/// The folder the line of the linker and the small list of C functions
/// are kept in.
const LINKER: &str = "linker";
/// The file of the kept line.
const LINE: &str = "line.json";

/// Links a program. `object` is the object file of its own code, and
/// `libraries` are the object files of the libraries it uses.
pub fn link(object: &[u8], libraries: &[PathBuf], c: &CLinks, output: &Path) -> Result<(), Error> {
    let flags = c.flags();
    let dir = tempdir().map_err(Error::backend)?;
    let object_path = dir.path().join("program.o");
    write(&object_path, object).map_err(Error::backend)?;
    let kept = root();
    let runtimes = kept.as_ref().map(|root| root.join("runtime"));
    let runtime = runtime_object(runtimes.as_deref(), dir.path())?;
    let mut objects = vec![object_path];
    objects.extend(libraries.iter().cloned());
    objects.push(runtime.clone());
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
        // The small list has only the C functions of the system that the
        // standard library names.
        let listed = c.libraries.is_empty() && !c.unlisted;
        let small = known.small.as_ref().filter(|_| listed);
        let list = small.and_then(|small| small_list(&folder, &small.target, &runtime));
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
                "math: the linker fails with the line `cc` starts it with, every link goes through `cc` now, delete {} to try again",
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
        eprintln!("math: the line of the linker was not kept for the next build: {error}");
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

/// The object file of the C runtime. `cc` compiles it 1 time, then it is
/// taken from the folder `kept`, so a build only links it. With no such
/// folder, or one that cannot be written, it is compiled into `scratch`
/// for this build alone.
fn runtime_object(kept: Option<&Path>, scratch: &Path) -> Result<PathBuf, Error> {
    let name = name_of(&[RUNTIME.as_bytes(), RUNTIME_FLAGS.as_bytes()]);
    let kept = kept.map(|folder| folder.join(name).join("runtime.o"));
    if let Some(kept) = &kept
        && kept.is_file()
    {
        return Ok(kept.clone());
    }
    let source = scratch.join("runtime.c");
    let made = scratch.join("runtime.o");
    write(&source, RUNTIME).map_err(Error::backend)?;
    let mut command = Command::new(CC);
    command
        .arg(RUNTIME_FLAGS)
        .arg("-c")
        .arg(&source)
        .arg("-o")
        .arg(&made);
    cc(command, "compile the runtime")?;
    let Some(kept) = kept else {
        return Ok(made);
    };
    match keep(&made, &kept) {
        Ok(()) => Ok(kept),
        Err(error) => {
            eprintln!("math: the runtime was not kept for the next build: {error}");
            Ok(made)
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_runtime_is_compiled_once_and_then_taken_from_the_kept_folder() {
        let kept = tempdir().unwrap();
        let first = tempdir().unwrap();
        let made = runtime_object(Some(kept.path()), first.path()).unwrap();
        assert!(made.starts_with(kept.path()), "{}", made.display());
        assert!(made.is_file());
        // The second build finds it there and writes no source to compile.
        let second = tempdir().unwrap();
        let found = runtime_object(Some(kept.path()), second.path()).unwrap();
        assert_eq!(found, made);
        assert!(!second.path().join("runtime.c").exists());
    }

    #[test]
    fn with_no_kept_folder_the_runtime_is_compiled_for_the_build_alone() {
        let scratch = tempdir().unwrap();
        let made = runtime_object(None, scratch.path()).unwrap();
        assert_eq!(made, scratch.path().join("runtime.o"));
        assert!(made.is_file());
    }
}

//! The `target` folder of a project, like the one of Cargo: the programs
//! the project was built into, each with the name of what it was built
//! from, and the machine code of its functions. A run whose sources did
//! not change starts the program that is there and builds nothing.

use std::{
    fs::{File, OpenOptions, TryLockError, create_dir_all, read, read_to_string},
    io::{self, Write},
    path::{Path, PathBuf},
};

use crate::cache::store;

/// The name of the folder, next to the project file, or next to a file
/// that stands alone.
pub const TARGET: &str = "target";
/// The folder of the machine code of the functions, inside `target`. A
/// program there has the name of its file or its project, and no project
/// name starts with a dot, so `functions.math` builds too.
const FUNCTIONS: &str = ".functions";

/// A program in a `target` folder.
pub struct Program {
    /// The program file. A new build writes over it, the file stays the
    /// same one: macOS checks every new program file at its first start,
    /// which takes much longer than the build.
    pub path: PathBuf,
    /// The name of what the program was built from.
    key: PathBuf,
    /// A run holds it shared while the program runs, a build holds it alone
    /// while it writes the program.
    lock: PathBuf,
}

/// The `target` folder in `folder`, made when it is not there.
pub fn target_in(folder: &Path) -> io::Result<PathBuf> {
    let target = folder.join(TARGET);
    create_dir_all(&target)?;
    Ok(target)
}

/// The folder of the machine code of the functions of a `target`.
pub fn functions(target: &Path) -> PathBuf {
    target.join(FUNCTIONS)
}

impl Program {
    /// The program `name` in `target`, the one that starts in `start` when
    /// it is not `main`. No name of a function has a `-`.
    pub fn new(target: &Path, name: &str, start: Option<&str>) -> Self {
        let file = match start {
            Some(start) => format!("{name}-{start}"),
            None => name.to_string(),
        };
        Self {
            path: target.join(&file),
            key: target.join(format!("{file}.key")),
            lock: target.join(format!("{file}.lock")),
        }
    }

    /// The program is there and was built from what `key` names.
    pub fn fresh(&self, key: &str) -> bool {
        self.path.is_file() && read_to_string(&self.key).is_ok_and(|kept| kept == key)
    }

    /// Writes the program at `built` over the program file, with `key` as
    /// the name of what it was built from. False when a run holds the
    /// program: it is not written then.
    pub fn put(&self, built: &Path, key: &str) -> io::Result<bool> {
        let lock = self.lock_file()?;
        match lock.try_lock() {
            Ok(()) => {}
            Err(TryLockError::WouldBlock) => return Ok(false),
            Err(TryLockError::Error(error)) => return Err(error),
        }
        let mut options = OpenOptions::new();
        options.write(true).create(true).truncate(true);
        #[cfg(unix)]
        {
            use std::os::unix::fs::OpenOptionsExt;
            options.mode(0o755);
        }
        options.open(&self.path)?.write_all(&read(built)?)?;
        // The name comes last: a program that is half written has the name
        // of the one before, so no run takes it as fresh.
        store(key.as_bytes(), &self.key)?;
        lock.unlock()?;
        Ok(true)
    }

    /// Holds the program while it runs, so no build writes over it. A build
    /// that writes it now is waited for.
    pub fn hold(&self) -> io::Result<File> {
        let lock = self.lock_file()?;
        lock.lock_shared()?;
        Ok(lock)
    }

    fn lock_file(&self) -> io::Result<File> {
        OpenOptions::new()
            .write(true)
            .create(true)
            .truncate(false)
            .open(&self.lock)
    }
}

#[cfg(test)]
mod tests {
    use std::fs::write;

    use tempfile::tempdir;

    use super::*;

    #[test]
    fn a_program_is_fresh_for_the_key_it_was_built_from() {
        let dir = tempdir().unwrap();
        let target = target_in(dir.path()).unwrap();
        let program = Program::new(&target, "app", None);
        assert_eq!(program.path, target.join("app"));
        assert!(!program.fresh("one"));
        let built = dir.path().join("built");
        write(&built, "first").unwrap();
        assert!(program.put(&built, "one").unwrap());
        assert!(program.fresh("one"));
        assert!(!program.fresh("two"));
        // Another start function is another program.
        let other = Program::new(&target, "app", Some("hello"));
        assert_eq!(other.path, target.join("app-hello"));
        assert!(!other.fresh("one"));
    }

    #[cfg(unix)]
    #[test]
    fn a_new_build_writes_over_the_same_file_unless_a_run_holds_it() {
        use std::os::unix::fs::{MetadataExt, PermissionsExt};

        let dir = tempdir().unwrap();
        let target = target_in(dir.path()).unwrap();
        let program = Program::new(&target, "app", None);
        let built = dir.path().join("built");
        write(&built, "first").unwrap();
        assert!(program.put(&built, "one").unwrap());
        let about = program.path.metadata().unwrap();
        assert_eq!(about.permissions().mode() & 0o111, 0o111);
        let file = about.ino();
        write(&built, "second, longer").unwrap();
        assert!(program.put(&built, "two").unwrap());
        assert_eq!(read_to_string(&program.path).unwrap(), "second, longer");
        assert_eq!(program.path.metadata().unwrap().ino(), file);
        // While a run holds it, a build leaves it as it is.
        let held = program.hold().unwrap();
        write(&built, "third").unwrap();
        assert!(!program.put(&built, "three").unwrap());
        assert!(program.fresh("two"));
        held.unlock().unwrap();
        assert!(program.put(&built, "three").unwrap());
        assert!(program.fresh("three"));
    }
}

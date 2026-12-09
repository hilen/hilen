//! The kept program files of `math run`. macOS checks every new program
//! file at its first start, which takes much longer than the build. A
//! program written over a file that was started before is not checked
//! again. So `math run` keeps a few program files and writes each new
//! program over one of them.

use std::{
    fs::{File, OpenOptions, TryLockError, create_dir_all, read},
    io::{self, Write},
    os::unix::fs::OpenOptionsExt,
    path::{Path, PathBuf},
};

/// How many programs run from a kept file at the same time. One more
/// starts from a fresh file.
const SLOTS: usize = 4;
/// The name of a kept program file in its folder. A running program
/// shows under this name.
const PROGRAM: &str = "program";
const LOCK: &str = "lock";

/// A kept program file that this run holds.
pub struct Held {
    pub program: PathBuf,
    lock: File,
}

impl Held {
    /// Gives the file back, so the next run can write over it.
    pub fn free(self) -> io::Result<()> {
        self.lock.unlock()
    }
}

/// Writes the program at `built` over a kept file in `folder` that no
/// other run holds. None when every kept file is held.
pub fn take(folder: &Path, built: &Path) -> io::Result<Option<Held>> {
    for number in 0..SLOTS {
        let slot = folder.join(number.to_string());
        create_dir_all(&slot)?;
        let lock = OpenOptions::new()
            .write(true)
            .create(true)
            .truncate(false)
            .open(slot.join(LOCK))?;
        match lock.try_lock() {
            Ok(()) => {}
            Err(TryLockError::WouldBlock) => continue,
            Err(TryLockError::Error(error)) => return Err(error),
        }
        let program = slot.join(PROGRAM);
        // The new bytes go into the file that is there. A new file in its
        // place would be checked like any new program.
        let mut file = OpenOptions::new()
            .write(true)
            .create(true)
            .truncate(true)
            .mode(0o755)
            .open(&program)?;
        file.write_all(&read(built)?)?;
        return Ok(Some(Held { program, lock }));
    }
    Ok(None)
}

#[cfg(test)]
mod tests {
    use std::{
        fs::{metadata, read_to_string, write},
        os::unix::fs::{MetadataExt, PermissionsExt},
    };

    use tempfile::tempdir;

    use super::*;

    #[test]
    fn a_new_program_goes_into_the_same_file() {
        let dir = tempdir().unwrap();
        let built = dir.path().join("built");
        let folder = dir.path().join("run");
        write(&built, "one").unwrap();
        let held = take(&folder, &built).unwrap().unwrap();
        assert_eq!(held.program, folder.join("0").join(PROGRAM));
        assert_eq!(read_to_string(&held.program).unwrap(), "one");
        let about = metadata(&held.program).unwrap();
        assert_eq!(about.permissions().mode() & 0o111, 0o111);
        let file = about.ino();
        held.free().unwrap();
        // The next program is written over it, the file stays the same one.
        write(&built, "another, longer").unwrap();
        let held = take(&folder, &built).unwrap().unwrap();
        assert_eq!(read_to_string(&held.program).unwrap(), "another, longer");
        assert_eq!(metadata(&held.program).unwrap().ino(), file);
        held.free().unwrap();
    }

    #[test]
    fn a_held_file_is_left_alone_and_the_next_one_is_taken() {
        let dir = tempdir().unwrap();
        let built = dir.path().join("built");
        let folder = dir.path().join("run");
        write(&built, "one").unwrap();
        let first = take(&folder, &built).unwrap().unwrap();
        write(&built, "two").unwrap();
        let second = take(&folder, &built).unwrap().unwrap();
        assert_eq!(second.program, folder.join("1").join(PROGRAM));
        assert_eq!(read_to_string(&first.program).unwrap(), "one");
        // With every file held there is none to give.
        let rest: Vec<Held> = (2..SLOTS)
            .map(|_| take(&folder, &built).unwrap().unwrap())
            .collect();
        assert!(take(&folder, &built).unwrap().is_none());
        first.free().unwrap();
        let again = take(&folder, &built).unwrap().unwrap();
        assert_eq!(again.program, folder.join("0").join(PROGRAM));
        for held in rest.into_iter().chain([second, again]) {
            held.free().unwrap();
        }
    }
}

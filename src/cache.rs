//! The folder the compiler keeps what it made once and needs again, like the
//! object file of the C of the standard library. It is `hilen` in the cache
//! folder of the user.

use std::{
    env::var_os,
    fs::{copy, create_dir_all, read_dir, remove_dir_all, remove_file, rename, write},
    hash::{DefaultHasher, Hash, Hasher},
    io,
    path::{Path, PathBuf},
    process::id,
};

/// The folder itself. None when no home folder is known.
pub fn root() -> Option<PathBuf> {
    let cache = match var_os("XDG_CACHE_HOME") {
        Some(cache) if !cache.is_empty() => PathBuf::from(cache),
        _ => PathBuf::from(var_os("HOME")?).join(".cache"),
    };
    Some(cache.join("hilen"))
}

/// A name for some texts, 16 hex digits: other texts get another name. A
/// file that is kept under such a name never has to change.
pub fn name_of(parts: &[&[u8]]) -> String {
    let mut hasher = DefaultHasher::new();
    for part in parts {
        part.hash(&mut hasher);
    }
    format!("{:016x}", hasher.finish())
}

/// Puts a copy of the file `made` at `kept`. The copy gets its name by a
/// rename, so another build that looks there at the same time finds the
/// whole file or none.
pub fn keep(made: &Path, kept: &Path) -> io::Result<()> {
    let partial = partial(kept)?;
    copy(made, &partial)?;
    rename(&partial, kept)
}

/// Writes `bytes` as the file `kept`, whole or not at all, like `keep`.
pub fn store(bytes: &[u8], kept: &Path) -> io::Result<()> {
    let partial = partial(kept)?;
    write(&partial, bytes)?;
    rename(&partial, kept)
}

/// Removes the oldest files of a folder with the ending `ending` until
/// `most` are left. A file that is kept under the name of what it was made
/// from is never changed, so without this a folder grows with every change
/// of a library. A file another build is still writing has another ending
/// and stays.
pub fn trim(folder: &Path, ending: &str, most: usize) -> io::Result<()> {
    let mut files = Vec::new();
    for entry in read_dir(folder)? {
        let entry = entry?;
        let path = entry.path();
        // Another build can remove a file while this one looks.
        let Ok(about) = entry.metadata() else {
            continue;
        };
        if about.is_file() && path.extension().is_some_and(|found| found == ending) {
            files.push((about.modified()?, path));
        }
    }
    files.sort();
    let extra = files.len().saturating_sub(most);
    for (_, path) in files.into_iter().take(extra) {
        match remove_file(path) {
            Ok(()) => {}
            // Another build removed it first.
            Err(error) if error.kind() == io::ErrorKind::NotFound => {}
            Err(error) => return Err(error),
        }
    }
    Ok(())
}

/// Removes the oldest folders in `folder` until at most `most` are left.
pub fn trim_folders(folder: &Path, most: usize) -> io::Result<()> {
    let mut folders = Vec::new();
    for entry in read_dir(folder)? {
        let entry = entry?;
        // Another build can remove a folder while this one looks.
        let Ok(about) = entry.metadata() else {
            continue;
        };
        if about.is_dir() {
            folders.push((about.modified()?, entry.path()));
        }
    }
    folders.sort();
    let extra = folders.len().saturating_sub(most);
    for (_, path) in folders.into_iter().take(extra) {
        match remove_dir_all(path) {
            Ok(()) => {}
            // Another build removed it first.
            Err(error) if error.kind() == io::ErrorKind::NotFound => {}
            Err(error) => return Err(error),
        }
    }
    Ok(())
}

/// Removes every folder in `folder` but `kept`.
pub fn keep_only(folder: &Path, kept: &Path) -> io::Result<()> {
    for entry in read_dir(folder)? {
        let path = entry?.path();
        if path == kept || !path.is_dir() {
            continue;
        }
        match remove_dir_all(path) {
            Ok(()) => {}
            // Another server removed it first.
            Err(error) if error.kind() == io::ErrorKind::NotFound => {}
            Err(error) => return Err(error),
        }
    }
    Ok(())
}

/// The name a kept file has while it is written, in its folder, which is
/// made when it is not there. Each process has a name of its own.
fn partial(kept: &Path) -> io::Result<PathBuf> {
    let folder = kept
        .parent()
        .ok_or_else(|| io::Error::other("the kept file has no folder"))?;
    create_dir_all(folder)?;
    let name = kept
        .file_name()
        .ok_or_else(|| io::Error::other("the kept file has no name"))?;
    let mut partial = name.to_os_string();
    partial.push(format!(".{}", id()));
    Ok(folder.join(partial))
}

#[cfg(test)]
mod tests {
    use std::{
        fs::{read_to_string, write},
        thread::sleep,
        time::Duration,
    };

    use tempfile::tempdir;

    use super::*;

    #[test]
    fn other_texts_get_another_name() {
        assert_eq!(name_of(&[b"a", b"b"]), name_of(&[b"a", b"b"]));
        assert_ne!(name_of(&[b"a", b"b"]), name_of(&[b"a", b"c"]));
        // Where 1 text ends and the next starts is a part of the name.
        assert_ne!(name_of(&[b"ab", b"c"]), name_of(&[b"a", b"bc"]));
        assert_eq!(name_of(&[b"a"]).len(), 16);
    }

    #[test]
    fn a_kept_file_is_a_whole_copy_in_a_new_folder() {
        let dir = tempdir().unwrap();
        let made = dir.path().join("made.o");
        write(&made, "code").unwrap();
        let kept = dir.path().join("deep").join("er").join("kept.o");
        keep(&made, &kept).unwrap();
        assert_eq!(read_to_string(&kept).unwrap(), "code");
        // Only the kept file is in its folder, no half made one.
        let names: Vec<_> = kept.parent().unwrap().read_dir().unwrap().collect();
        assert_eq!(names.len(), 1);
        let stored = dir.path().join("other").join("stored.o");
        store(b"bytes", &stored).unwrap();
        assert_eq!(read_to_string(&stored).unwrap(), "bytes");
    }

    #[test]
    fn a_trimmed_folder_keeps_its_newest_files() {
        let dir = tempdir().unwrap();
        // The first file is one a build is still writing.
        for name in ["a.o.123", "a.o", "b.o", "c.o"] {
            write(dir.path().join(name), name).unwrap();
            // The time of a file has to differ from the one before it.
            sleep(Duration::from_millis(20));
        }
        trim(dir.path(), "o", 2).unwrap();
        let mut left: Vec<_> = dir
            .path()
            .read_dir()
            .unwrap()
            .map(|entry| entry.unwrap().file_name())
            .collect();
        left.sort();
        assert_eq!(left, ["a.o.123", "b.o", "c.o"]);
        trim(dir.path(), "o", 5).unwrap();
        assert_eq!(dir.path().read_dir().unwrap().count(), 3);
    }

    #[test]
    fn a_trimmed_folder_keeps_its_newest_folders() {
        let dir = tempdir().unwrap();
        for name in ["old", "middle", "new"] {
            let folder = dir.path().join(name);
            create_dir_all(&folder).unwrap();
            write(folder.join("a.o"), name).unwrap();
            sleep(Duration::from_millis(20));
        }
        trim_folders(dir.path(), 2).unwrap();
        assert!(!dir.path().join("old").exists());
        assert!(dir.path().join("middle/a.o").is_file());
        assert!(dir.path().join("new/a.o").is_file());
    }

    #[test]
    fn keep_only_leaves_1_folder_and_the_files() {
        let dir = tempdir().unwrap();
        for name in ["old", "new"] {
            create_dir_all(dir.path().join(name).join("of")).unwrap();
        }
        write(dir.path().join("note"), "").unwrap();
        keep_only(dir.path(), &dir.path().join("new")).unwrap();
        assert!(!dir.path().join("old").exists());
        assert!(dir.path().join("new/of").is_dir());
        assert!(dir.path().join("note").is_file());
    }
}

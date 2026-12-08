//! The standard library as an editor sees it: each of its files with its
//! index, and a copy of each on the disk, so an editor can open the file a
//! name of the library is defined in.

use std::{
    env::var_os,
    fs::{create_dir_all, metadata, read_to_string, remove_file, set_permissions, write},
    hash::{DefaultHasher, Hash, Hasher},
    io::{self, ErrorKind},
    path::PathBuf,
    str::FromStr,
    sync::LazyLock,
};

use lsp_types::Uri;
use url::Url;

use super::index::Index;
use crate::{error::Origin, lexer::scan, library::FILES};

/// A file of the standard library.
pub struct Book {
    pub text: &'static str,
    pub index: Index,
}

static BOOKS: LazyLock<Vec<Book>> = LazyLock::new(|| {
    // A file can name what another one defines, so each is read 2 times:
    // alone, then with all of the first round around it.
    let alone = read(&[]);
    read(&alone)
});

/// The files of the standard library, in the order the compiler reads them.
pub fn books() -> &'static [Book] {
    &BOOKS
}

fn read(library: &[Book]) -> Vec<Book> {
    FILES
        .iter()
        .enumerate()
        .map(|(at, file)| {
            let scan = scan(file.text, Origin::Library(at));
            Book {
                text: file.text,
                index: Index::new(&scan.tokens, &scan.comments, library),
            }
        })
        .collect()
}

/// The file of the library a text is, when it is the copy of one. An
/// editor that opened a copy sends its text like the text of any file.
pub fn book_of(text: &str) -> Option<usize> {
    FILES.iter().position(|file| file.text == text)
}

/// The folder of the copies: `math/std` in the cache folder of the user,
/// then a folder named by the text of the library. A program that keeps
/// its own copy of a file an editor opens, like far, takes a file at 1
/// path for one that never changes. So another text gets another path.
fn folder() -> Option<PathBuf> {
    let cache = match var_os("XDG_CACHE_HOME") {
        Some(cache) if !cache.is_empty() => PathBuf::from(cache),
        _ => PathBuf::from(var_os("HOME")?).join(".cache"),
    };
    let mut hasher = DefaultHasher::new();
    for file in &FILES {
        file.name.hash(&mut hasher);
        file.text.hash(&mut hasher);
    }
    let text = format!("{:016x}", hasher.finish());
    Some(cache.join("math").join("std").join(text))
}

/// Writes the copy of every file that is not on the disk as this binary
/// has it.
pub fn write_copies() -> io::Result<()> {
    let folder = folder().ok_or_else(|| io::Error::other("no home folder is known"))?;
    create_dir_all(&folder)?;
    for file in &FILES {
        let path = folder.join(file.name);
        if read_to_string(&path).is_ok_and(|old| old == file.text) {
            continue;
        }
        // A copy has no write permission, so one with another text is
        // removed and not written over.
        match remove_file(&path) {
            Ok(()) => {}
            Err(error) if error.kind() == ErrorKind::NotFound => {}
            Err(error) => return Err(error),
        }
        write(&path, file.text)?;
        // The copy is only for reading: a change of it would change
        // nothing in the library. An editor shows a file with no write
        // permission as one that cannot change.
        let mut permissions = metadata(&path)?.permissions();
        permissions.set_readonly(true);
        set_permissions(&path, permissions)?;
    }
    Ok(())
}

/// The address of the copy of a file of the library.
pub fn uri(at: usize) -> Option<Uri> {
    let path = folder()?.join(FILES.get(at)?.name);
    let url = Url::from_file_path(path).ok()?;
    Uri::from_str(url.as_str()).ok()
}

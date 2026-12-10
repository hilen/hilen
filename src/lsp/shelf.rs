//! The standard library as an editor sees it: each of its files with its
//! index, and a copy of each on the disk, so an editor can open the file a
//! name of the library is defined in.

use std::{
    borrow::Cow,
    fs::{create_dir_all, metadata, read_to_string, remove_file, set_permissions, write},
    io::{self, ErrorKind},
    path::{Path, PathBuf},
    str::FromStr,
    sync::LazyLock,
};

use lsp_types::Uri;
use url::Url;

use super::{index::Index, walk::typed};
use crate::{
    cache::{name_of, root},
    error::Origin,
    lexer::scan,
    library::FILES,
};

/// Whose text a book is.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Part {
    /// A file of the standard library.
    Standard,
    /// A source file of the project.
    Source,
    /// The header of a library, by the name of the library.
    Header(String),
}

/// A text a file can name things of: a file of the standard library,
/// another source file of its project, or the header of a library.
#[derive(Clone)]
pub struct Book {
    pub text: Cow<'static, str>,
    pub index: Index,
    /// Where an editor opens the text. None for a text with no file.
    pub uri: Option<Uri>,
    pub part: Part,
}

/// The types reflection gives, as an editor sees them. The compiler knows
/// them by itself, so only the editor reads this text.
const REFLECTION: &str = include_str!("reflection.math");
/// The name of the copy of `REFLECTION` on the disk.
const REFLECTION_NAME: &str = "reflection.math";

/// The name and the text of each book of the standard library: its files,
/// then the types of reflection.
fn texts() -> impl Iterator<Item = (&'static str, &'static str)> {
    FILES
        .iter()
        .map(|file| (file.name, file.text))
        .chain([(REFLECTION_NAME, REFLECTION)])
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
    texts()
        .enumerate()
        .map(|(at, (_, text))| {
            let scan = scan(text, Origin::Library(at));
            Book {
                text: Cow::Borrowed(text),
                index: Index::new(&scan.tokens, &scan.comments, library),
                uri: uri(at),
                part: Part::Standard,
            }
        })
        .collect()
}

/// A text of a project as a book. `library` is what the text can name.
pub fn book(text: String, uri: Option<Uri>, part: Part, library: &[Book]) -> Book {
    let scan = scan(&text, Origin::Program);
    let index = Index::new(&scan.tokens, &scan.comments, library);
    Book {
        text: Cow::Owned(text),
        index,
        uri,
        part,
    }
}

/// The source files of a project as books, each with its address.
/// `around` is what all of them can name: the standard library and the
/// headers of the libraries. What a function gives is read from its body,
/// and that body can call a function of another file. So the files are
/// read in rounds, each with the books of the round before around it,
/// until a round finds no new type.
pub fn sources(files: Vec<(String, Option<Uri>)>, around: &[Book]) -> Vec<Book> {
    let read = |known: &[Book]| -> Vec<Book> {
        let one = |(text, uri): &(String, Option<Uri>)| {
            book(text.clone(), uri.clone(), Part::Source, known)
        };
        files.iter().map(one).collect()
    };
    let found = |books: &[Book]| -> usize { books.iter().map(|book| typed(&book.index)).sum() };
    let mut books = read(around);
    // Each round but the last finds the type of 1 function or constant at
    // least, so there are no more rounds than those.
    let items = |book: &Book| book.index.functions.len() + book.index.constants.len();
    let most: usize = books.iter().map(items).sum();
    for _ in 0..=most {
        // A file finds its own names in itself first, so its own book of
        // the round before changes nothing for it.
        let mut known = books.clone();
        known.extend_from_slice(around);
        let next = read(&known);
        let done = found(&next) == found(&books);
        books = next;
        if done {
            break;
        }
    }
    books
}

/// The file of the library a text is, when it is the copy of one. An
/// editor that opened a copy sends its text like the text of any file.
pub fn book_of(text: &str) -> Option<usize> {
    texts().position(|(_, known)| known == text)
}

/// The folder of the copies: `std` in the cache folder of the compiler,
/// then a folder named by the text of the library. A program that keeps
/// its own copy of a file an editor opens, like far, takes a file at 1
/// path for one that never changes. So another text gets another path.
fn folder() -> Option<PathBuf> {
    let mut parts = Vec::with_capacity(2 * FILES.len() + 2);
    for (name, text) in texts() {
        parts.push(name.as_bytes());
        parts.push(text.as_bytes());
    }
    Some(root()?.join("std").join(name_of(&parts)))
}

/// Writes the copy of every file that is not on the disk as this binary
/// has it.
pub fn write_copies() -> io::Result<()> {
    let folder = folder().ok_or_else(|| io::Error::other("no home folder is known"))?;
    for (name, text) in texts() {
        write_copy(&folder.join(name), text)?;
    }
    Ok(())
}

/// Writes a text an editor can open but not change, when the file is not
/// there with that text already.
fn write_copy(path: &Path, text: &str) -> io::Result<()> {
    if read_to_string(path).is_ok_and(|old| old == text) {
        return Ok(());
    }
    if let Some(folder) = path.parent() {
        create_dir_all(folder)?;
    }
    // A copy has no write permission, so one with another text is removed
    // and not written over.
    match remove_file(path) {
        Ok(()) => {}
        Err(error) if error.kind() == ErrorKind::NotFound => {}
        Err(error) => return Err(error),
    }
    write(path, text)?;
    // The copy is only for reading: a change of it would change nothing in
    // the library. An editor shows a file with no write permission as one
    // that cannot change.
    let mut permissions = metadata(path)?.permissions();
    permissions.set_readonly(true);
    set_permissions(path, permissions)
}

/// The address of a copy of the header of a library, written when it is
/// not on the disk yet. Another header gets another path, like the copies
/// of the standard library. None when the copy cannot be written.
pub fn header_copy(name: &str, header: &str) -> Option<Uri> {
    let folder = root()?.join("headers").join(name_of(&[header.as_bytes()]));
    let path = folder.join(format!("{name}.math"));
    if let Err(error) = write_copy(&path, header) {
        eprintln!("math lsp: the header of `{name}` was not written: {error}");
        return None;
    }
    file_uri(&path)
}

/// The address of a file.
pub fn file_uri(path: &Path) -> Option<Uri> {
    let url = Url::from_file_path(path).ok()?;
    Uri::from_str(url.as_str()).ok()
}

/// The address of the copy of a file of the library.
fn uri(at: usize) -> Option<Uri> {
    let (name, _) = texts().nth(at)?;
    file_uri(&folder()?.join(name))
}

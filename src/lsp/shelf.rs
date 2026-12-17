//! The standard library as an editor sees it: each of its files with its
//! index and its address, so an editor can open the file a name of the
//! library is defined in.

use std::{borrow::Cow, path::Path, str::FromStr, sync::LazyLock};

use lsp_types::Uri;
use url::Url;

use super::{content::std_uri, index::Index, walk::typed};
use crate::{error::Origin, lexer::scan, library::FILES};

/// Whose text a book is.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Part {
    /// A file of the standard library.
    Standard,
    /// A source file of the project.
    Source,
    /// The export of a library, by the name of the library.
    Export(String),
}

/// A text a file can name things of: a file of the standard library,
/// another source file of its project, or the export of a library.
#[derive(Clone)]
pub struct Book {
    pub text: Cow<'static, str>,
    pub index: Index,
    /// Where an editor opens the text. None for a text with no address.
    pub uri: Option<Uri>,
    pub part: Part,
}

/// The types reflection gives, as an editor sees them. The compiler knows
/// them by itself, so only the editor reads this text.
const REFLECTION: &str = include_str!("../../std/reflection.hl");
/// The name of `REFLECTION` among the files of the library.
pub(super) const REFLECTION_NAME: &str = "reflection.hl";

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
        .map(|(at, (name, text))| {
            let scan = scan(text, Origin::Library(at));
            Book {
                text: Cow::Borrowed(text),
                index: Index::new(&scan.tokens, &scan.comments, library),
                uri: std_uri(name),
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
/// exports of the libraries. What a function gives is read from its body,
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

/// The names of the files of the standard library, in their order.
pub fn std_names() -> impl Iterator<Item = &'static str> {
    texts().map(|(name, _)| name)
}

/// The text of the file `name` of the standard library.
pub fn std_text(name: &str) -> Option<&'static str> {
    texts()
        .find(|(known, _)| *known == name)
        .map(|(_, text)| text)
}

/// The address of a file.
pub fn file_uri(path: &Path) -> Option<Uri> {
    let url = Url::from_file_path(path).ok()?;
    Uri::from_str(url.as_str()).ok()
}

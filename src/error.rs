use std::{fmt::Display, ops::Range, path::PathBuf};

use crate::library::FILES;

/// The text a place is in.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum Origin {
    /// The text of a program that is 1 file, and the text an editor shows.
    Program,
    /// A file of the standard library, by its place in the list of them.
    Library(usize),
    /// A source file of the project that is built, by its place in the
    /// list of them.
    File(usize),
    /// The header of a library the project uses, by the place of the
    /// library in the list of them.
    Header(usize),
}

/// Whose code a thing is.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum Unit {
    /// The program or the library that is built.
    Own,
    /// The standard library.
    Std,
    /// A library the project uses, by its place in the list of them.
    Library(usize),
}

impl Origin {
    /// Whose code the text is.
    pub fn unit(self) -> Unit {
        match self {
            Self::Program | Self::File(_) => Unit::Own,
            Self::Library(_) => Unit::Std,
            Self::Header(library) => Unit::Library(library),
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub struct Pos {
    pub origin: Origin,
    pub line: usize,
    pub column: usize,
}

/// The texts of a build that has more than 1, as a message names them.
#[derive(Default)]
pub struct Texts {
    /// The source files of the project, like `orbit.math`.
    pub files: Vec<String>,
    /// The libraries the project uses, by their names.
    pub libraries: Vec<String>,
}

/// A place in a project file: the bytes of what a mistake is about.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Place {
    pub file: PathBuf,
    pub bytes: Range<usize>,
}

#[derive(Debug)]
pub struct Error {
    pos: Option<Pos>,
    /// Where in a project file the mistake is, for an editor. The line
    /// for a person names only the file. Few mistakes have one, so it is
    /// kept apart and the error stays small.
    place: Option<Box<Place>>,
    message: String,
}

impl Error {
    pub fn at(pos: Pos, message: impl Into<String>) -> Self {
        Self {
            pos: Some(pos),
            place: None,
            message: message.into(),
        }
    }

    pub fn new(message: impl Into<String>) -> Self {
        Self {
            pos: None,
            place: None,
            message: message.into(),
        }
    }

    pub fn backend(error: impl Display) -> Self {
        Self::new(error.to_string())
    }

    /// The same mistake with its place in a project file. One that has a
    /// place already, in a source or in a project file, keeps it.
    pub fn placed(mut self, place: Place) -> Self {
        if self.pos.is_none() && self.place.is_none() {
            self.place = Some(Box::new(place));
        }
        self
    }

    pub fn pos(&self) -> Option<Pos> {
        self.pos
    }

    pub fn place(&self) -> Option<&Place> {
        self.place.as_deref()
    }

    pub fn message(&self) -> &str {
        &self.message
    }

    /// The error as a line for a person. `file` is the file of the program,
    /// a place in the standard library names its own file.
    pub fn describe(&self, file: &str) -> String {
        self.describe_in(file, &Texts::default())
    }

    /// The error as a line for a person, in a build of the texts `texts`.
    /// `file` is what the build as a whole is named by, like the folder of
    /// a project: a mistake with no place is told with it.
    pub fn describe_in(&self, file: &str, texts: &Texts) -> String {
        let Some(Pos {
            origin,
            line,
            column,
        }) = self.pos
        else {
            return format!("{file}: {}", self.message);
        };
        let place = match origin {
            Origin::Program => file.to_string(),
            Origin::Library(index) => {
                format!("std/{}", FILES.get(index).map_or("?", |file| file.name))
            }
            Origin::File(index) => name(&texts.files, index).to_string(),
            Origin::Header(index) => {
                format!("the header of `{}`", name(&texts.libraries, index))
            }
        };
        format!("{place}:{line}:{column}: {}", self.message)
    }
}

/// The name at a place of a list, `?` for a place the list does not have.
fn name(names: &[String], at: usize) -> &str {
    names.get(at).map_or("?", String::as_str)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_text_is_the_code_of_its_unit() {
        assert_eq!(Origin::Program.unit(), Unit::Own);
        assert_eq!(Origin::File(2).unit(), Unit::Own);
        assert_eq!(Origin::Library(0).unit(), Unit::Std);
        assert_eq!(Origin::Header(1).unit(), Unit::Library(1));
    }

    #[test]
    fn a_mistake_names_the_text_it_is_in() {
        let at = |origin| {
            Error::at(
                Pos {
                    origin,
                    line: 2,
                    column: 5,
                },
                "wrong",
            )
        };
        let texts = Texts {
            files: vec!["a.math".to_string(), "b.math".to_string()],
            libraries: vec!["geo".to_string()],
        };
        let told = |origin| at(origin).describe_in("orbit", &texts);
        assert_eq!(told(Origin::Program), "orbit:2:5: wrong");
        assert_eq!(told(Origin::File(1)), "b.math:2:5: wrong");
        assert_eq!(told(Origin::Header(0)), "the header of `geo`:2:5: wrong");
        assert_eq!(told(Origin::Library(0)), "std/consts.math:2:5: wrong");
        assert_eq!(
            Error::new("none").describe_in("orbit", &texts),
            "orbit: none"
        );
    }
}

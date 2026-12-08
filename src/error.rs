use std::fmt::Display;

use crate::library::FILES;

/// The text a place is in.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Origin {
    /// The file of the program.
    Program,
    /// A file of the standard library, by its place in the list of them.
    Library(usize),
}

#[derive(Clone, Copy, Debug)]
pub struct Pos {
    pub origin: Origin,
    pub line: usize,
    pub column: usize,
}

#[derive(Debug)]
pub struct Error {
    pos: Option<Pos>,
    message: String,
}

impl Error {
    pub fn at(pos: Pos, message: impl Into<String>) -> Self {
        Self {
            pos: Some(pos),
            message: message.into(),
        }
    }

    pub fn new(message: impl Into<String>) -> Self {
        Self {
            pos: None,
            message: message.into(),
        }
    }

    pub fn backend(error: impl Display) -> Self {
        Self::new(error.to_string())
    }

    pub fn pos(&self) -> Option<Pos> {
        self.pos
    }

    pub fn message(&self) -> &str {
        &self.message
    }

    /// The error as a line for a person. `file` is the file of the program,
    /// a place in the standard library names its own file.
    pub fn describe(&self, file: &str) -> String {
        let Some(Pos {
            origin,
            line,
            column,
        }) = self.pos
        else {
            return format!("{file}: {}", self.message);
        };
        match origin {
            Origin::Program => format!("{file}:{line}:{column}: {}", self.message),
            Origin::Library(index) => {
                let name = FILES.get(index).map_or("?", |file| file.name);
                format!("std/{name}:{line}:{column}: {}", self.message)
            }
        }
    }
}

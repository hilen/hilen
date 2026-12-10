//! The built in functions that are no methods: the ones of time, of files
//! and of the system.

use crate::{number::Whole, typed::Type};

/// A built in function of time.
#[derive(Clone, Copy, PartialEq, Eq)]
pub enum TimeOp {
    /// `clock`: the seconds of a clock that only goes on, as an `R`. It
    /// is good for the time between 2 points alone.
    Clock,
    /// `sleep(seconds)`: waits.
    Sleep,
    /// `now`: the `Time` of now, on the clock of this place.
    Now,
    /// `time(year, month, day, hour, minute, second)`: the `Time` of a
    /// date, on the clock of this place.
    Local,
}

impl TimeOp {
    pub const ALL: [Self; 4] = [Self::Clock, Self::Sleep, Self::Now, Self::Local];

    /// The function a name means, None for any other name.
    pub fn named(name: &str) -> Option<Self> {
        Self::ALL.into_iter().find(|op| op.name() == name)
    }

    /// The name a program calls it by.
    pub fn name(self) -> &'static str {
        match self {
            Self::Clock => "clock",
            Self::Sleep => "sleep",
            Self::Now => "now",
            Self::Local => "time",
        }
    }

    /// The names of the values it takes. One that takes none is called
    /// with no `()`.
    pub fn params(self) -> &'static [&'static str] {
        match self {
            Self::Clock | Self::Now => &[],
            Self::Sleep => &["seconds"],
            Self::Local => &["year", "month", "day", "hour", "minute", "second"],
        }
    }

    /// The type of each value it takes.
    pub fn takes(self) -> Type {
        match self {
            Self::Sleep => Type::Real,
            Self::Clock | Self::Now | Self::Local => Type::Whole(Whole::Z),
        }
    }
}

/// A file function of the standard library. Its values are texts: paths,
/// and the text that goes into a file.
#[derive(Clone, Copy, PartialEq, Eq)]
pub enum FileOp {
    Read,
    Write,
    Append,
    Exists,
    Remove,
    ReadFolder,
    MakeFolder,
    RemoveFolder,
    FolderExists,
    Rename,
    Copy,
}

/// What a file function gives.
#[derive(Clone, Copy, PartialEq, Eq)]
pub enum Gives {
    Bool,
    /// A bare `Result`, whose `Ok` holds no value.
    Done,
    /// A `Result<Text>`.
    Text,
    /// A `Result<[Text]>`.
    Texts,
}

impl FileOp {
    pub const ALL: [Self; 11] = [
        Self::Read,
        Self::Write,
        Self::Append,
        Self::Exists,
        Self::Remove,
        Self::ReadFolder,
        Self::MakeFolder,
        Self::RemoveFolder,
        Self::FolderExists,
        Self::Rename,
        Self::Copy,
    ];

    /// The function a name means, None for any other name.
    pub fn named(name: &str) -> Option<Self> {
        Self::ALL.into_iter().find(|op| op.name() == name)
    }

    /// The name a program calls it by.
    pub fn name(self) -> &'static str {
        match self {
            Self::Read => "read_file",
            Self::Write => "write_file",
            Self::Append => "append_file",
            Self::Exists => "file_exists",
            Self::Remove => "remove_file",
            Self::ReadFolder => "read_folder",
            Self::MakeFolder => "make_folder",
            Self::RemoveFolder => "remove_folder",
            Self::FolderExists => "folder_exists",
            Self::Rename => "rename",
            Self::Copy => "copy_file",
        }
    }

    /// The names of the values it takes, each a `Text`.
    pub fn params(self) -> &'static [&'static str] {
        match self {
            Self::Write | Self::Append => &["path", "text"],
            Self::Rename | Self::Copy => &["from", "to"],
            Self::Read
            | Self::Exists
            | Self::Remove
            | Self::ReadFolder
            | Self::MakeFolder
            | Self::RemoveFolder
            | Self::FolderExists => &["path"],
        }
    }

    pub fn gives(self) -> Gives {
        match self {
            Self::Exists | Self::FolderExists => Gives::Bool,
            Self::Read => Gives::Text,
            Self::ReadFolder => Gives::Texts,
            Self::Write
            | Self::Append
            | Self::Remove
            | Self::MakeFolder
            | Self::RemoveFolder
            | Self::Rename
            | Self::Copy => Gives::Done,
        }
    }
}

/// A built in function of the system the program runs on.
#[derive(Clone, Copy, PartialEq, Eq)]
pub enum SystemOp {
    /// `env(name)`: the value of an environment variable, `None` when it
    /// is not set.
    Env,
    /// `read_line`: the next line of stdin without its line end, `None`
    /// at the end of the input.
    ReadLine,
    /// `read_input`: every byte of stdin that is left, as 1 text.
    ReadInput,
    /// `args`: the arguments of the program, without its own path.
    Args,
    /// `exit(code)`: ends the program at once with this exit code.
    Exit,
}

/// What a function of the system gives.
#[derive(Clone, Copy, PartialEq, Eq)]
pub enum SystemGives {
    Nothing,
    Text,
    /// A `Text?`.
    MaybeText,
    /// A `[Text]`.
    Texts,
}

impl SystemOp {
    pub const ALL: [Self; 5] = [
        Self::Env,
        Self::ReadLine,
        Self::ReadInput,
        Self::Args,
        Self::Exit,
    ];

    /// The function a name means, None for any other name.
    pub fn named(name: &str) -> Option<Self> {
        Self::ALL.into_iter().find(|op| op.name() == name)
    }

    /// The name a program calls it by.
    pub fn name(self) -> &'static str {
        match self {
            Self::Env => "env",
            Self::ReadLine => "read_line",
            Self::ReadInput => "read_input",
            Self::Args => "args",
            Self::Exit => "exit",
        }
    }

    /// The names of the values it takes. One that takes none is called
    /// with no `()`.
    pub fn params(self) -> &'static [&'static str] {
        match self {
            Self::Env => &["name"],
            Self::Exit => &["code"],
            Self::ReadLine | Self::ReadInput | Self::Args => &[],
        }
    }

    /// The type of each value it takes. The system keeps an exit code of
    /// 8 bits.
    pub fn takes(self) -> Type {
        match self {
            Self::Exit => Type::Whole(Whole {
                bits: 8,
                signed: false,
            }),
            Self::Env | Self::ReadLine | Self::ReadInput | Self::Args => Type::Text,
        }
    }

    pub fn gives(self) -> SystemGives {
        match self {
            Self::Env | Self::ReadLine => SystemGives::MaybeText,
            Self::ReadInput => SystemGives::Text,
            Self::Args => SystemGives::Texts,
            Self::Exit => SystemGives::Nothing,
        }
    }
}

//! A library file: the export of a library and its machine code in 1 file,
//! so a program uses the library with no source of it. The machine code is
//! 1 object file for each Math file of the library. The export comes first
//! in the file, a build that only needs to know what the library holds
//! reads no machine code.

use std::{
    fs::{read, write},
    path::Path,
};

use serde::{Deserialize, Serialize};

use crate::{error::Error, link::CLinks};

/// The ending of a library file.
pub const ENDING: &str = "mathlib";
/// The first bytes of every library file. The digit is the form of the
/// file, a compiler reads only the form it writes.
const MAGIC: &[u8; 8] = b"MATHLIB4";
/// Each part of the file has its length in front of it, in this many bytes.
const LENGTH: usize = 8;

/// A library that another one uses, as it was when that one was built.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct Needs {
    pub name: String,
    /// The name of the export it had.
    pub export: String,
}

/// What a library file says about itself.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct About {
    pub name: String,
    /// The compiler that made the file. Another compiler builds the
    /// library again.
    pub compiler: String,
    /// A name for everything the library was built from: its sources, its
    /// project file and the exports of the libraries it uses.
    pub built_from: String,
    /// A name for the export. What uses the library is built again only
    /// when this name changes, not when only code behind it does.
    pub export: String,
    /// The libraries it uses.
    pub uses: Vec<Needs>,
    /// What a program that links it needs for its C functions.
    pub links: CLinks,
    /// The symbols of its functions that a program links, so a build
    /// finds 2 functions that get 1 C name.
    pub linked: Vec<String>,
}

pub struct Library {
    pub about: About,
    /// The export, as Math code.
    pub export: String,
    /// The machine code, the object file of each Math file.
    pub objects: Vec<Vec<u8>>,
}

impl Library {
    pub fn to_bytes(&self) -> Result<Vec<u8>, Error> {
        let about = serde_json::to_vec(&self.about).map_err(Error::backend)?;
        let count = u64::try_from(self.objects.len()).map_err(Error::backend)?;
        let count = count.to_le_bytes();
        let mut parts = vec![about.as_slice(), self.export.as_bytes(), &count];
        parts.extend(self.objects.iter().map(Vec::as_slice));
        let mut bytes = MAGIC.to_vec();
        for part in parts {
            let length = u64::try_from(part.len()).map_err(Error::backend)?;
            bytes.extend(length.to_le_bytes());
            bytes.extend(part);
        }
        Ok(bytes)
    }

    /// Reads a library file. `path` names it in a message.
    pub fn from_bytes(bytes: &[u8], path: &Path) -> Result<Self, Error> {
        let told = |problem: &str| Error::new(format!("{}: {problem}", path.display()));
        let other = || told("this is no library file of this compiler, build the library again");
        let mut rest = bytes.strip_prefix(MAGIC).ok_or_else(other)?;
        let mut part = || {
            let (length, behind) = rest.split_at_checked(LENGTH)?;
            let length = usize::try_from(u64::from_le_bytes(length.try_into().ok()?)).ok()?;
            let (part, behind) = behind.split_at_checked(length)?;
            rest = behind;
            Some(part)
        };
        let cut = || told("the library file is cut off");
        let about = part().ok_or_else(cut)?;
        let export = part().ok_or_else(cut)?;
        let count = part()
            .and_then(|count| count.try_into().ok())
            .map(u64::from_le_bytes)
            .ok_or_else(cut)?;
        let mut objects = Vec::new();
        for _ in 0..count {
            objects.push(part().ok_or_else(cut)?.to_vec());
        }
        Ok(Self {
            about: serde_json::from_slice(about).map_err(|_| other())?,
            export: String::from_utf8(export.to_vec()).map_err(|_| other())?,
            objects,
        })
    }

    pub fn read(path: &Path) -> Result<Self, Error> {
        let bytes =
            read(path).map_err(|error| Error::new(format!("{}: {error}", path.display())))?;
        Self::from_bytes(&bytes, path)
    }

    pub fn write(&self, path: &Path) -> Result<(), Error> {
        write(path, self.to_bytes()?)
            .map_err(|error| Error::new(format!("{}: {error}", path.display())))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn library() -> Library {
        Library {
            about: About {
                name: "geo".to_string(),
                compiler: "0.1.0".to_string(),
                built_from: "0123".to_string(),
                export: "4567".to_string(),
                uses: vec![Needs {
                    name: "base".to_string(),
                    export: "89ab".to_string(),
                }],
                links: CLinks {
                    libraries: vec!["sqlite3".to_string()],
                    unlisted: true,
                    args: true,
                },
                linked: vec!["math_fn_geo.area".to_string()],
            },
            export: "area(width: R, height: R) -> R { .. }\n".to_string(),
            objects: vec![vec![0, 1, 2, 255], vec![7]],
        }
    }

    #[test]
    fn a_library_file_reads_back_as_it_was_written() {
        let made = library();
        let bytes = made.to_bytes().unwrap();
        let read = Library::from_bytes(&bytes, Path::new("geo.mathlib")).unwrap();
        assert_eq!(read.about, made.about);
        assert_eq!(read.export, made.export);
        assert_eq!(read.objects, made.objects);
    }

    #[test]
    fn a_file_that_is_no_library_says_so() {
        let path = Path::new("geo.mathlib");
        let told = |bytes: &[u8]| Library::from_bytes(bytes, path).err().unwrap().describe("");
        let other =
            "geo.mathlib: this is no library file of this compiler, build the library again";
        assert!(told(b"some text").ends_with(other));
        assert!(told(b"MATHLIB0\0\0").ends_with(other));
        let bytes = library().to_bytes().unwrap();
        let cut = &bytes[..bytes.len() - 2];
        assert!(told(cut).ends_with("geo.mathlib: the library file is cut off"));
    }
}

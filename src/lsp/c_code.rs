//! The C of an open file, see `c_mode`. An editor asks for it with the
//! request `math/c` and shows it next to the file. The server writes it as
//! a file below the C of the standard library on its machine, so a server
//! of C like clangd reads both. The `compile_commands.json` of that folder
//! gives clangd the flags, also for each C below it that it does not list.
//! The server keeps the last C of each file that built, which an editor
//! shows while the file has a problem.

use std::{
    fs::{canonicalize, read_to_string},
    path::{Path, PathBuf},
    str::FromStr,
};

use lsp_types::{Uri, request::Request as RequestKind};
use serde::Serialize;
use url::Url;

use super::{
    Server,
    explicit::{ExplicitParams, ExplicitResult, Problem},
    file_of,
};
use crate::{
    build::{Failed, c_of_project, c_of_text},
    c_mode::CCode,
    cache::{name_of, root, store, trim_folders},
    error::Origin,
    library::{CFile, HEADERS, MEMORY_HEADER, SOURCES},
    options::C_STANDARD,
};

/// The folder of the cache with the C of each version of the standard
/// library.
const C: &str = "c";
/// The folder below the C of the standard library with the C of each file.
const OF: &str = "of";
const COMMANDS: &str = "compile_commands.json";
const STD_FOLDERS: usize = 8;
const OF_FOLDERS: usize = 256;
/// The C compiler clangd asks for the folders of the headers of C.
const CC: &str = "cc";

/// The editor asks for the C of the file at an address.
pub enum CRequest {}

impl RequestKind for CRequest {
    type Params = ExplicitParams;
    type Result = ExplicitResult;
    const METHOD: &'static str = "math/c";
}

/// The C the server keeps of a file.
#[derive(Default)]
pub(super) struct KeptC {
    text: String,
    starts: Vec<(u32, u32)>,
}

/// How 1 file of C compiles, an entry of `compile_commands.json`.
#[derive(Serialize)]
struct Command {
    directory: String,
    file: String,
    arguments: Vec<String>,
}

/// The pairs of lines of the C in the numbers of the protocol. `source`
/// is the text of the file.
fn starts_of(made: &CCode, source: &str) -> Vec<(u32, u32)> {
    let number = |line: usize| u32::try_from(line).unwrap_or(u32::MAX);
    made.starts(source)
        .iter()
        .map(|&(source, line)| (number(source), number(line)))
        .collect()
}

fn written(path: &Path, bytes: &[u8]) -> Result<(), String> {
    store(bytes, path).map_err(|error| format!("cannot write {}: {error}", path.display()))
}

/// The folder of the C of the standard library, written when it is not
/// there yet. A C server names a file by its real path, so this is one too.
fn std_folder() -> Result<PathBuf, String> {
    let files: Vec<&CFile> = SOURCES
        .iter()
        .chain(&HEADERS)
        .chain([&MEMORY_HEADER])
        .collect();
    let mut parts: Vec<&[u8]> = vec![C_STANDARD.as_bytes()];
    for file in &files {
        parts.push(file.name.as_bytes());
        parts.push(file.text.as_bytes());
    }
    let all = root()
        .ok_or("no home folder is known to write the C in")?
        .join(C);
    let folder = all.join(name_of(&parts));
    // The list is written last, so with it the folder is whole.
    if !folder.join(COMMANDS).is_file() {
        for file in &files {
            written(&folder.join(file.name), file.text.as_bytes())?;
        }
        let real = real(&folder)?;
        let commands: Vec<Command> = SOURCES
            .iter()
            .map(|file| {
                let path = real.join(file.name).to_string_lossy().into_owned();
                Command {
                    directory: real.to_string_lossy().into_owned(),
                    arguments: vec![
                        CC.to_string(),
                        C_STANDARD.to_string(),
                        format!("-I{}", real.display()),
                        "-c".to_string(),
                        path.clone(),
                    ],
                    file: path,
                }
            })
            .collect();
        let json = serde_json::to_vec_pretty(&commands).map_err(|error| error.to_string())?;
        written(&folder.join(COMMANDS), &json)?;
        if let Err(error) = trim_folders(&all, STD_FOLDERS) {
            eprintln!("math: {} was not trimmed: {error}", all.display());
        }
    }
    real(&folder)
}

fn real(folder: &Path) -> Result<PathBuf, String> {
    canonicalize(folder).map_err(|error| format!("cannot find {}: {error}", folder.display()))
}

/// The file of the C of the file at `uri`: in a folder of its own below
/// `std`, named like the file with `.c` in place of `.math`.
fn c_path(uri: &Uri, std: &Path) -> PathBuf {
    let stem = file_of(uri)
        .and_then(|path| Some(path.file_stem()?.to_string_lossy().into_owned()))
        .unwrap_or_else(|| "main".to_string());
    std.join(OF)
        .join(name_of(&[uri.as_str().as_bytes()]))
        .join(format!("{stem}.c"))
}

fn file_uri(path: &Path) -> Result<Uri, String> {
    let url =
        Url::from_file_path(path).map_err(|()| format!("{} has no address", path.display()))?;
    Uri::from_str(url.as_str()).map_err(|error| error.to_string())
}

impl Server {
    /// The C of the file at `uri`, made from the texts the editor has open
    /// and written to its file. A file with a problem gives the last C
    /// that built.
    pub(super) fn c_code(&self, uri: &Uri) -> Result<ExplicitResult, String> {
        let std = std_folder()?;
        let path = c_path(uri, &std);
        let new = !path.exists();
        let made = match self.around(uri) {
            Some(around) => {
                let source = around.project.files[around.own].text.clone();
                c_of_project(&around.project, around.own).map(|made| (made, source))
            }
            None => {
                let text = match self.docs.get(uri) {
                    Some(text) => text.clone(),
                    None => {
                        let path = file_of(uri)
                            .ok_or_else(|| format!("math makes no C of {}", uri.as_str()))?;
                        read_to_string(&path)
                            .map_err(|error| format!("cannot read {}: {error}", path.display()))?
                    }
                };
                let name = file_of(uri)
                    .and_then(|path| Some(path.file_name()?.to_string_lossy().into_owned()))
                    .unwrap_or_else(|| "main.math".to_string());
                c_of_text(&text, &name).map(|made| (made, text))
            }
        };
        let mut kept = self.c.borrow_mut();
        let entry = kept.entry(uri.clone()).or_default();
        let problem = match made {
            Ok((made, source)) => {
                entry.starts = starts_of(&made, &source);
                entry.text = made.text;
                None
            }
            Err(failed) => Some(problem_of(&failed)),
        };
        written(&path, entry.text.as_bytes())?;
        if new
            && let Some(of) = path.parent().and_then(Path::parent)
            && let Err(error) = trim_folders(of, OF_FOLDERS)
        {
            eprintln!("math: {} was not trimmed: {error}", of.display());
        }
        Ok(ExplicitResult {
            uri: file_uri(&path)?,
            text: entry.text.clone(),
            starts: entry.starts.clone(),
            problem,
        })
    }
}

/// Where the problem of a failed build of C is: the line of the file, or
/// its first line when the mistake has no place in it.
fn problem_of(failed: &Failed) -> Problem {
    let line = failed
        .error
        .pos()
        .filter(|pos| matches!(pos.origin, Origin::Program | Origin::File(_)))
        .map_or(0, |pos| pos.line.saturating_sub(1));
    Problem {
        file: None,
        line: u32::try_from(line).unwrap_or(u32::MAX),
    }
}

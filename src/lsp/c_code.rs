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
    sync::atomic::{AtomicBool, Ordering},
};

use lsp_types::{Uri, request::Request as RequestKind};
use serde::Serialize;
use url::Url;

use super::{
    Server,
    content::{Named, named},
    explicit::{ExplicitParams, ExplicitResult, Problem},
    exports::export_c_starts,
    file_of,
    shelf::std_text,
};
use crate::{
    build::{
        Failed,
        c_view::{c_of_export, c_of_project, c_of_std, c_of_text, c_of_used_export},
        standard_c,
    },
    c_mode::CCode,
    cache::{keep_only, name_of, root, store, trim_folders},
    error::Origin,
    library::{CFile, HEADERS, MEMORY_HEADER, SOURCES, STD_FOLDER},
    options::C_STANDARD,
};

/// The folder of the cache with the C of the standard library, in a folder
/// named by its version. clangd indexes every folder it finds there, and
/// they all define the same names, so only the folder of this version
/// stays.
const C: &str = "c";
/// The folder below the C of the standard library with the C of each file.
const OF: &str = "of";
const COMMANDS: &str = "compile_commands.json";
/// The settings of clangd for the folder. A C of Math includes only `std.h`,
/// which includes the other headers, so clangd would call it unused.
const CLANGD: &str = ".clangd";
const CLANGD_SETTINGS: &str = "Diagnostics:\n  UnusedIncludes: None\n";
const OF_FOLDERS: usize = 256;
/// The C compiler clangd asks for the folders of the headers of C.
const CC: &str = "cc";

/// Whether this server removed the folders of the other versions.
static TRIMMED: AtomicBool = AtomicBool::new(false);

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
    let std = standard_c().map_err(|failed| failed.error.message().to_string())?;
    let files: Vec<(&str, &str)> = SOURCES
        .iter()
        .chain(&HEADERS)
        .chain([&MEMORY_HEADER])
        .map(|file: &CFile| (file.name, file.text))
        .chain(
            std.headers
                .files
                .iter()
                .map(|(name, text)| (name.as_str(), text.as_str())),
        )
        .collect();
    let mut parts: Vec<&[u8]> = vec![C_STANDARD.as_bytes(), CLANGD_SETTINGS.as_bytes()];
    for (name, text) in &files {
        parts.push(name.as_bytes());
        parts.push(text.as_bytes());
    }
    let all = root()
        .ok_or("no home folder is known to write the C in")?
        .join(C);
    let folder = all.join(name_of(&parts));
    // The list is written last, so with it the folder is whole.
    let missing = !folder.join(COMMANDS).is_file();
    if missing {
        for (name, text) in &files {
            written(&folder.join(STD_FOLDER).join(name), text.as_bytes())?;
        }
        written(&folder.join(CLANGD), CLANGD_SETTINGS.as_bytes())?;
        let real = real(&folder)?;
        let commands: Vec<Command> = SOURCES
            .iter()
            .map(|file| {
                let path = real
                    .join(STD_FOLDER)
                    .join(file.name)
                    .to_string_lossy()
                    .into_owned();
                // The C of a program includes `std/std.h`, the C of a Math
                // file of the standard library `std.h`.
                Command {
                    directory: real.to_string_lossy().into_owned(),
                    arguments: vec![
                        CC.to_string(),
                        C_STANDARD.to_string(),
                        format!("-I{}", real.display()),
                        format!("-I{}", real.join(STD_FOLDER).display()),
                        "-c".to_string(),
                        path.clone(),
                    ],
                    file: path,
                }
            })
            .collect();
        let json = serde_json::to_vec_pretty(&commands).map_err(|error| error.to_string())?;
        written(&folder.join(COMMANDS), &json)?;
    }
    if (!TRIMMED.swap(true, Ordering::Relaxed) || missing)
        && let Err(error) = keep_only(&all, &folder)
    {
        eprintln!("math: {} was not trimmed: {error}", all.display());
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
        let opened = self.docs.get(uri).cloned();
        if let Some(project) = self.export_of(uri) {
            let source = project.export.clone().unwrap_or_default();
            let made = c_of_export(&project).map(|(made, export)| {
                let starts = export_c_starts(&made, &source, &export);
                (made, starts)
            });
            return self.c_answer(uri, &path, new, made);
        }
        let made = match (named(uri), self.around(uri)) {
            (Some(Named::Std(name)), _) => {
                let source = match opened {
                    Some(text) => text,
                    None => std_text(&name)
                        .ok_or_else(|| format!("the standard library has no file `{name}`"))?
                        .to_string(),
                };
                c_of_std(&name).map(|made| (made, source))
            }
            (Some(Named::Export { folder, name }), _) => {
                let source = match opened {
                    Some(text) => text,
                    None => self.content(uri)?.text,
                };
                c_of_used_export(&folder, &name).map(|made| (made, source))
            }
            (None, Some(around)) => {
                let source = around.project.files[around.own].text.clone();
                c_of_project(&around.project, around.own).map(|made| (made, source))
            }
            (None, None) => {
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
        let made = made.map(|(made, source)| {
            let starts = starts_of(&made, &source);
            (made, starts)
        });
        self.c_answer(uri, &path, new, made)
    }

    /// The answer with the C of the file at `uri`, written to `path`, and
    /// its starts: the C `made` builds, or the last one that built.
    fn c_answer(
        &self,
        uri: &Uri,
        path: &Path,
        new: bool,
        made: Result<(CCode, Vec<(u32, u32)>), Failed>,
    ) -> Result<ExplicitResult, String> {
        let mut kept = self.c.borrow_mut();
        let entry = kept.entry(uri.clone()).or_default();
        let problem = match made {
            Ok((made, starts)) => {
                entry.starts = starts;
                entry.text = made.text;
                // The C includes the headers of its project from its own
                // folder.
                let folder = path.parent().unwrap_or(Path::new("."));
                for (name, text) in &made.headers {
                    written(&folder.join(name), text.as_bytes())?;
                }
                None
            }
            Err(failed) => Some(problem_of(&failed)),
        };
        written(path, entry.text.as_bytes())?;
        if new
            && let Some(of) = path.parent().and_then(Path::parent)
            && let Err(error) = trim_folders(of, OF_FOLDERS)
        {
            eprintln!("math: {} was not trimmed: {error}", of.display());
        }
        Ok(ExplicitResult {
            uri: file_uri(path)?,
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

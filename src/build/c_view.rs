//! The C of 1 Math file as an editor shows it next to the file: a file that
//! stands alone, a file of a project, a file of the standard library and
//! the export of a library a project uses.

use std::{collections::BTreeSet, fs::read_to_string, path::Path};

use super::{Code, Failed, Session, Start, objects::first_round, parts_of, standard_c, std_parts};
use crate::{
    c_mode::{self, CCode, OwnHeaders, Part, own_headers},
    check::Tests,
    error::{Error, Origin},
    library::FILES,
    project::{Project, Source},
};

/// The C of a source file, see `c_mode`: of a file that stands alone, of
/// a file of a project with its project, or of a library by its folder.
pub fn c_of(path: &Path) -> Result<CCode, Failed> {
    let Some(project) = Project::find(path)? else {
        let text = read_to_string(path)
            .map_err(|error| Error::new(format!("cannot read the file: {error}")))?;
        let file = path.file_name().unwrap_or_default().to_string_lossy();
        return c_of_text(&text, &file);
    };
    let name = path.file_name().unwrap_or_default().to_string_lossy();
    let at = project
        .files
        .iter()
        .position(|file| file.name == name)
        .unwrap_or(0);
    c_of_project(&project, at)
}

/// The C of the text of a source file that stands alone, named `file`, the
/// one a build compiles.
pub fn c_of_text(text: &str, file: &str) -> Result<CCode, Failed> {
    let session = Session::checking()?;
    let code = Code::Single { text, file };
    let front = session.front(&code, None, &[], Start::Main, Tests::Left)?;
    let part = Part {
        origin: Origin::Program,
        across: &BTreeSet::new(),
        entry: false,
        args: false,
        std: &standard_c()?.headers,
        own: &OwnHeaders::default(),
    };
    Ok(c_mode::write(&front.checked, part)?)
}

/// The C of the source file at `at` of a project, the one a build
/// compiles.
pub fn c_of_project(project: &Project, at: usize) -> Result<CCode, Failed> {
    let mut session = Session::checking()?;
    let uses = session.load_all(project, &mut Vec::new())?;
    let code = Code::Project(project);
    let front = session.front(&code, Some(&project.name), &uses, Start::Main, Tests::Left)?;
    let parts = parts_of(project);
    let fail = |error| session.failed(error, project);
    let std = &standard_c()?.headers;
    let (across, args) = first_round(&front.checked, &parts, std).map_err(fail)?;
    let libraries: Vec<String> = session
        .libraries
        .iter()
        .map(|loaded| loaded.about.name.clone())
        .collect();
    let own = own_headers(
        &front.checked,
        &parts,
        &across,
        std,
        (&project.name, &libraries),
    )
    .map_err(fail)?;
    let part = Part {
        origin: Origin::File(at),
        across: &across,
        entry: false,
        args: args || session.library_links().args,
        std,
        own: &own,
    };
    let mut made = c_mode::write(&front.checked, part).map_err(fail)?;
    made.headers = own.files;
    Ok(made)
}

/// The C of the file `name` of the standard library, the one the build of
/// the standard library compiles.
pub fn c_of_std(name: &str) -> Result<CCode, Failed> {
    let at = FILES
        .iter()
        .position(|file| file.name == name)
        .ok_or_else(|| Error::new(format!("the standard library has no file `{name}`")))?;
    let session = Session::checking()?;
    let front = session.front(&Code::Standard, None, &[], Start::Main, Tests::Left)?;
    let (across, _) = first_round(&front.checked, &std_parts(), &standard_c()?.headers)?;
    let part = Part {
        origin: Origin::Library(at),
        across: &across,
        entry: false,
        args: false,
        std: &standard_c()?.headers,
        own: &OwnHeaders::default(),
    };
    Ok(c_mode::write(&front.checked, part)?)
}

/// The C of the export of the library `name` that the project in `folder`
/// uses: the export built as the code of that library. A function whose
/// body the export hides has its code in the library file only.
pub fn c_of_used_export(folder: &Path, name: &str) -> Result<CCode, Failed> {
    let project = Project::find(folder)?
        .ok_or_else(|| Error::new(format!("{} holds no project", folder.display())))?;
    let mut session = Session::checking()?;
    session.load_all(&project, &mut Vec::new())?;
    let at = session
        .libraries
        .iter()
        .position(|loaded| loaded.about.name == name)
        .ok_or_else(|| {
            Error::new(format!(
                "the project in {} uses no library `{name}`",
                folder.display()
            ))
        })?;
    let uses = session.libraries[at].uses.clone();
    let code = Code::Export {
        project: &project,
        at,
    };
    let front = session.front(&code, Some(name), &uses, Start::Main, Tests::Left)?;
    let part = Part {
        origin: Origin::Export(at),
        across: &BTreeSet::new(),
        entry: false,
        args: false,
        std: &standard_c()?.headers,
        own: &OwnHeaders::default(),
    };
    c_mode::write(&front.checked, part).map_err(|error| session.failed(error, &project))
}

/// The C of what the library of `project` exports, the export built as the
/// code of the library, as `c_of_used_export` builds one. Gives the text of the
/// export too.
pub fn c_of_export(project: &Project) -> Result<(CCode, String), Failed> {
    let mut session = Session::checking()?;
    let source = Source::Folder(project.folder.clone());
    let at = session.load(&project.name, &source, &[], &mut Vec::new())?;
    let uses = session.libraries[at].uses.clone();
    let code = Code::Export { project, at };
    let front = session.front(&code, Some(&project.name), &uses, Start::Main, Tests::Left)?;
    let part = Part {
        origin: Origin::Export(at),
        across: &BTreeSet::new(),
        entry: false,
        args: false,
        std: &standard_c()?.headers,
        own: &OwnHeaders::default(),
    };
    let made =
        c_mode::write(&front.checked, part).map_err(|error| session.failed(error, project))?;
    Ok((made, session.libraries[at].export.clone()))
}

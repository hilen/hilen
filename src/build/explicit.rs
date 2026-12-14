//! The explicit code of the files of a project and the export of a
//! library, for an editor and for `math explicit` and `math export`.

use std::{fs::read_to_string, path::Path};

use super::{Code, Failed, Loaded, Session, Start};
use crate::{
    check::{Tests, left_out},
    error::{Error, Origin},
    explicit,
    libfile::{ENDING, Library},
    project::Project,
};

/// The explicit code of each file of the own code, in their order.
struct Written {
    texts: Vec<String>,
}

/// The export of a library: of a library file, or of a project by its
/// folder or by a source file in it.
pub fn export_of(path: &Path) -> Result<String, Failed> {
    if path.extension().is_some_and(|ending| ending == ENDING) {
        return Ok(Library::read(path)?.export);
    }
    let Some(project) = Project::find(path)? else {
        return Err(Error::new(format!(
            "{} is no library, a library is a project or a `.{ENDING}` file",
            path.display()
        ))
        .into());
    };
    let mut session = Session::checking()?;
    let uses = session.load_all(&project, &mut Vec::new())?;
    let code = Code::Project(&project);
    let front = session.front(&code, Some(&project.name), &uses, Start::Main, Tests::Left)?;
    session.export(&project, &uses, &front)
}

/// The explicit text of a source file: of a file that stands alone, or of
/// a file of a project, read with its project.
pub fn explicit_of(path: &Path) -> Result<String, Failed> {
    let mut session = Session::checking()?;
    let Some(project) = Project::find(path)? else {
        let text = read_to_string(path)
            .map_err(|error| Error::new(format!("cannot read the file: {error}")))?;
        let file = path.file_name().unwrap_or_default().to_string_lossy();
        let code = Code::Single {
            text: &text,
            file: &file,
        };
        let mut written = session.explicit_front(&code, None, &[], Start::Main, Tests::Checked)?;
        return Ok(written.texts.swap_remove(0));
    };
    let name = path.file_name().unwrap_or_default().to_string_lossy();
    let Some(at) = project.files.iter().position(|file| file.name == name) else {
        return Err(Error::new(format!(
            "{} is no source file of the project, name 1 of its `.math` files",
            path.display()
        ))
        .into());
    };
    let uses = session.load_all(&project, &mut Vec::new())?;
    let code = Code::Project(&project);
    let mut written = session.explicit_front(
        &code,
        Some(&project.name),
        &uses,
        Start::Main,
        Tests::Checked,
    )?;
    Ok(written.texts.swap_remove(at))
}

/// The explicit code of the text of a source file that stands alone,
/// named `file`, with the lines of the source each part of it stands for.
#[cfg(test)]
pub fn explicit_of_text(text: &str, file: &str) -> Result<explicit::Explicit, Failed> {
    let session = Session::checking()?;
    let code = Code::Single { text, file };
    let front = session.front(&code, None, &[], Start::Main, Tests::Checked)?;
    Ok(explicit::write(
        text,
        Origin::Program,
        &front.source,
        &front.checked.facts,
    ))
}

/// What an editor needs of a project.
pub struct Looked {
    /// The first mistake of the project and of the libraries it uses.
    pub failed: Option<Failed>,
    /// The libraries of the project that could be loaded, each with its
    /// name and its export.
    pub exports: Vec<(String, String)>,
    /// The explicit code of each source file, in the order of the files,
    /// and of the export of each library the project reaches, by its
    /// name. None when the project has a mistake.
    pub explicit: Option<ExplicitTexts>,
}

/// The explicit code of the texts of a project.
pub struct ExplicitTexts {
    pub files: Vec<explicit::Explicit>,
    pub exports: Vec<(String, explicit::Explicit)>,
    /// What a library exports, as the compiler writes it. None for a
    /// program.
    pub export: Option<String>,
}

/// Looks at a project the way a build does, and makes no program.
pub fn look(project: &Project) -> Looked {
    let mut exports = Vec::new();
    match looked(project, &mut exports) {
        Ok(explicit) => Looked {
            failed: None,
            exports,
            explicit: Some(explicit),
        },
        Err(failed) => Looked {
            failed: Some(failed),
            exports,
            explicit: None,
        },
    }
}

fn looked(project: &Project, exports: &mut Vec<(String, String)>) -> Result<ExplicitTexts, Failed> {
    let mut session = Session::checking()?;
    let uses = session.load_all(project, &mut Vec::new());
    // The libraries that did load have their exports, also when another
    // one did not.
    let export = |loaded: &Loaded| (loaded.about.name.clone(), loaded.export.clone());
    *exports = session.libraries.iter().map(export).collect();
    // An editor shows the mistakes of the tests too.
    let code = Code::Project(project);
    let uses = uses?;
    let front = session.front(
        &code,
        Some(&project.name),
        &uses,
        Start::Main,
        Tests::Checked,
    )?;
    let write =
        |text: &str, origin| explicit::write(text, origin, &front.source, &front.checked.facts);
    let files = project.files.iter().enumerate();
    let files = files
        .map(|(at, file)| write(&file.text, Origin::File(at)))
        .collect();
    let used = session
        .reached(&uses)
        .into_iter()
        .map(|at| {
            let loaded = &session.libraries[at];
            (
                loaded.about.name.clone(),
                write(&loaded.export, Origin::Export(at)),
            )
        })
        .collect();
    // An editor shows the mistakes of `export.math` too.
    let export = if front.program {
        None
    } else {
        Some(session.export(project, &uses, &front)?)
    };
    Ok(ExplicitTexts {
        files,
        exports: used,
        export,
    })
}

impl Session {
    /// The explicit code of the own code, each text checked as explicit
    /// code. A mistake of the own code is told in its own text. A mistake
    /// of the explicit code is a fault of the compiler.
    fn explicit_front(
        &self,
        code: &Code,
        name: Option<&str>,
        uses: &[usize],
        start: Start,
        tests: Tests,
    ) -> Result<Written, Failed> {
        let front = self.front(code, name, uses, start, tests)?;
        let write = |text: &str, origin| {
            explicit::write(text, origin, &front.source, &front.checked.facts).text
        };
        let fault = |failed: Failed| -> Failed {
            let told = failed.error.describe_in("the explicit code", &failed.texts);
            Error::new(format!(
                "a fault of the compiler, the explicit code of this program does not build: {told}"
            ))
            .into()
        };
        let (made, texts) = match code {
            Code::Single { text, file } => {
                let written = write(text, Origin::Program);
                let code = Code::Single {
                    text: &written,
                    file,
                };
                (
                    self.front(&code, name, uses, start, tests).map_err(fault)?,
                    vec![written],
                )
            }
            Code::Project(project) => {
                let mut written = (*project).clone();
                for (at, file) in written.files.iter_mut().enumerate() {
                    file.text = write(&project.files[at].text, Origin::File(at));
                }
                let code = Code::Project(&written);
                let made = self.front(&code, name, uses, start, tests).map_err(fault)?;
                (
                    made,
                    written.files.into_iter().map(|file| file.text).collect(),
                )
            }
            Code::Standard | Code::Export { .. } => (front, Vec::new()),
        };
        if let Some(error) = left_out(&made.source, &made.checked.facts) {
            return Err(fault(error.into()));
        }
        Ok(Written { texts })
    }
}

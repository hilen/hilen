//! Builds what a path names: a program of 1 file, or a project with the
//! libraries it uses. Each Math file becomes 1 C file, which `cc` compiles.
//! A library is built 1 time for each set of options and kept as a library
//! file, and the standard library the same way as object files, so a build
//! of a program makes only the code of the program. A program goes into the
//! `target` folder, and a build whose sources did not change builds
//! nothing.

mod objects;

use std::{
    collections::BTreeSet,
    env::current_exe,
    fs::{read, read_to_string},
    path::{Path, PathBuf},
    sync::LazyLock,
    time::UNIX_EPOCH,
};

use tempfile::{TempDir, tempdir};

use self::objects::{across_of, c_files, objects};
use crate::{
    ast,
    c_mode::{self, CCode, Part},
    cache::{name_of, root, store, trim, trim_folders},
    check::{Tests, Used, World, check, left_out},
    error::{Error, Origin, Texts, Unit},
    explicit, header,
    lexer::lex,
    libfile::{About, ENDING, Library, Needs},
    library::{FILES, standard},
    link::link,
    options::{Options, Wanted},
    parser::parse,
    project::{File, Project, SOURCE, Source},
    target::{Program, TARGET, target_in},
    typed,
};

/// How many object files the folder of the standard library for 1
/// compiler and 1 set of options keeps.
const STANDARD_KEPT: usize = 256;
/// How many such folders the compiler keeps: the ones of the last
/// compilers and sets of options.
const STANDARD_FOLDERS: usize = 8;
/// How many object files of libraries the compiler keeps for the linker.
const OBJECTS_KEPT: usize = 256;
/// How many object files of its own code a `target` folder keeps.
const PROGRAM_KEPT: usize = 4096;
/// The folder of the C files and their objects in a `target` folder.
const C_FOLDER: &str = ".c";
/// The ending of an object file.
const OBJECT: &str = "o";

/// The name of the function a program starts in. A project with one is a
/// program, a project with none is a library.
const MAIN: &str = "main";
/// The word of a build of the tests in the name of its program file, like
/// `orbit--tests`. No name of a function has a `-`.
const TESTS: &str = "-tests";

/// Where a program starts.
#[derive(Clone, Copy)]
pub enum Start<'a> {
    /// In `main`.
    Main,
    /// In a function that takes no value, which `math run` names.
    Function(&'a str),
    /// In the test that its first argument names, for `math test`.
    Tests,
}

impl<'a> Start<'a> {
    /// The word the program file has behind the name of what it is built
    /// from. None for `main`.
    fn word(self) -> Option<&'a str> {
        match self {
            Self::Main => None,
            Self::Function(name) => Some(name),
            Self::Tests => Some(TESTS),
        }
    }

    /// What the build does with the tests.
    fn tests(self) -> Tests {
        match self {
            Self::Main | Self::Function(_) => Tests::Left,
            Self::Tests => Tests::Run,
        }
    }
}

/// The compiler, as a part of the name of everything it keeps. A compiler
/// that was built again keeps nothing of the one before it: its code can
/// differ in ways no source of a library shows.
pub static COMPILER: LazyLock<String> = LazyLock::new(|| {
    let version = env!("CARGO_PKG_VERSION");
    let Some(file) = current_exe().ok().and_then(|path| path.metadata().ok()) else {
        return version.to_string();
    };
    let age = file
        .modified()
        .ok()
        .and_then(|at| at.duration_since(UNIX_EPOCH).ok());
    let nanos = age.map_or(0, |age| age.as_nanos());
    format!("{version}-{}-{nanos}", file.len())
});

/// A build that failed, with the texts of the build to name the place.
pub struct Failed {
    pub error: Error,
    pub texts: Texts,
}

impl From<Error> for Failed {
    fn from(error: Error) -> Self {
        Self {
            error,
            texts: Texts::default(),
        }
    }
}

/// What a build made.
pub enum Made {
    /// A program. `fresh` says that nothing changed since the last build,
    /// so the program in `target` was not built again.
    Program {
        place: Place,
        fresh: bool,
    },
    Library,
}

/// Where a program is.
pub enum Place {
    /// In the `target` folder.
    Target(Program),
    /// In a folder of its own, which goes with it: a run held the program
    /// in `target`, so the new one could not be written over it.
    Loose { path: PathBuf, folder: TempDir },
}

/// A library of the build.
struct Loaded {
    about: About,
    header: String,
    /// The object files of its machine code, for the linker.
    objects: Vec<PathBuf>,
    /// The libraries it uses itself, by their places in the list.
    uses: Vec<usize>,
}

/// The code a build checks.
enum Code<'a> {
    /// A program of 1 file: its text and the name of the file.
    Single { text: &'a str, file: &'a str },
    /// The source files of a project.
    Project(&'a Project),
    /// The standard library itself.
    Standard,
}

/// The explicit code of each file of the own code, in their order.
struct Written {
    texts: Vec<String>,
}

/// The code of a build after the checker.
struct Front {
    source: ast::Program,
    checked: typed::Program,
    used: Vec<Used>,
    /// The code has a `main`.
    program: bool,
}

struct Session {
    /// A folder for what cannot be kept, gone with the build.
    scratch: TempDir,
    /// Every library of the build. A place in a `Unit::Library` is a place
    /// in this list.
    libraries: Vec<Loaded>,
    /// How `cc` builds the code.
    options: Options,
    /// The object files of the standard library, none in a session that
    /// only checks.
    std: Vec<PathBuf>,
}

/// Builds the program or the library at `path`: a source file, or a
/// project by its folder or by a source file in it. A program goes into
/// the `target` folder next to the project file, or next to a file that
/// stands alone. A library goes into the folder of its project. `start`
/// says where the program starts. With a function or the tests the code
/// is a program, also a project that has no `main`.
pub fn build(path: &Path, start: Start, wanted: &Wanted) -> Result<Made, Failed> {
    let project = Project::find(path)?;
    let profiles = project.as_ref().map(|project| project.profiles.clone());
    let options = wanted
        .options(&profiles.unwrap_or_default())
        .map_err(Error::new)?;
    let mut session = Session::building(options)?;
    let Some(project) = project else {
        if path.extension().is_none_or(|ending| ending != SOURCE) {
            return Err(Error::new("a source file must end in `.math`").into());
        }
        let text = read_to_string(path)
            .map_err(|error| Error::new(format!("cannot read the file: {error}")))?;
        let folder = path.parent().unwrap_or(Path::new(""));
        let name = path.file_stem().unwrap_or_default().to_string_lossy();
        let file = path.file_name().unwrap_or_default().to_string_lossy();
        let target = target_of(folder)?;
        let program = Program::new(&target, &name, start.word());
        // A failed `expect` names the file, so the name is a part of the key.
        let named = session.options.name();
        let key = name_of(&[
            COMPILER.as_bytes(),
            text.as_bytes(),
            file.as_bytes(),
            start.word().unwrap_or(MAIN).as_bytes(),
            named.as_bytes(),
        ]);
        if program.fresh(&key) {
            let place = Place::Target(program);
            return Ok(Made::Program { place, fresh: true });
        }
        let code = Code::Single {
            text: &text,
            file: &file,
        };
        let front = session.front(&code, None, &[], start, start.tests())?;
        let parts = [(Origin::Program, file.to_string())];
        let place = session.put(program, &front.checked, &parts, &target, &key)?;
        return Ok(Made::Program {
            place,
            fresh: false,
        });
    };
    let uses = session.load_all(&project, &mut Vec::new())?;
    let target = target_of(&project.folder)?;
    let program = Program::new(&target, &project.name, start.word());
    let key = session.program_key(&project, &uses, start);
    if program.fresh(&key) {
        let place = Place::Target(program);
        return Ok(Made::Program { place, fresh: true });
    }
    let code = Code::Project(&project);
    let front = session.front(&code, Some(&project.name), &uses, start, start.tests())?;
    if front.program {
        let place = session
            .put(program, &front.checked, &parts_of(&project), &target, &key)
            .map_err(|failed| session.failed(failed.error, &project))?;
        return Ok(Made::Program {
            place,
            fresh: false,
        });
    }
    let library = session.library(&project, &uses, &front)?;
    let name = format!("{}.{ENDING}", project.name);
    library.write(&project.folder.join(name))?;
    Ok(Made::Library)
}

/// The Math files of a project, each with its origin.
fn parts_of(project: &Project) -> Vec<(Origin, String)> {
    let parts = project.files.iter().enumerate();
    parts
        .map(|(at, file)| (Origin::File(at), file.name.clone()))
        .collect()
}

/// The `target` folder in `folder`, made when it is not there.
fn target_of(folder: &Path) -> Result<PathBuf, Failed> {
    target_in(folder).map_err(|error| {
        let folder = folder.join(TARGET);
        Error::new(format!("cannot make {}: {error}", folder.display())).into()
    })
}

/// The header of a library: of a library file, or of a project by its
/// folder or by a source file in it.
pub fn header_of(path: &Path) -> Result<String, Failed> {
    if path.extension().is_some_and(|ending| ending == ENDING) {
        return Ok(Library::read(path)?.header);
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
    session.header(&project, &uses, &front)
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
    let across = across_of(&front.checked, &parts).map_err(fail)?;
    let part = Part {
        origin: Origin::File(at),
        across: &across,
        entry: false,
    };
    c_mode::write(&front.checked, part).map_err(fail)
}

/// Trims a folder of kept files. A folder that cannot be trimmed only
/// grows, so the build goes on and says so.
fn tidy(folder: &Path, most: usize) {
    tidy_of(folder, OBJECT, most);
}

fn tidy_of(folder: &Path, ending: &str, most: usize) {
    if let Err(error) = trim(folder, ending, most) {
        eprintln!("math: {} was not trimmed: {error}", folder.display());
    }
}

/// What an editor needs of a project.
pub struct Looked {
    /// The first mistake of the project and of the libraries it uses.
    pub failed: Option<Failed>,
    /// The libraries of the project that could be loaded, each with its
    /// name and its header.
    pub headers: Vec<(String, String)>,
    /// The explicit code of each source file, in the order of the files,
    /// and of the header of each library the project reaches, by its
    /// name. None when the project has a mistake.
    pub explicit: Option<ExplicitTexts>,
}

/// The explicit code of the texts of a project.
pub struct ExplicitTexts {
    pub files: Vec<explicit::Explicit>,
    pub headers: Vec<(String, explicit::Explicit)>,
}

/// Looks at a project the way a build does, and makes no program.
pub fn look(project: &Project) -> Looked {
    let mut headers = Vec::new();
    match looked(project, &mut headers) {
        Ok(explicit) => Looked {
            failed: None,
            headers,
            explicit: Some(explicit),
        },
        Err(failed) => Looked {
            failed: Some(failed),
            headers,
            explicit: None,
        },
    }
}

fn looked(project: &Project, headers: &mut Vec<(String, String)>) -> Result<ExplicitTexts, Failed> {
    let mut session = Session::checking()?;
    let uses = session.load_all(project, &mut Vec::new());
    // The libraries that did load have their headers, also when another
    // one did not.
    let header = |loaded: &Loaded| (loaded.about.name.clone(), loaded.header.clone());
    *headers = session.libraries.iter().map(header).collect();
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
    let headers = session
        .reached(&uses)
        .into_iter()
        .map(|at| {
            let loaded = &session.libraries[at];
            (
                loaded.about.name.clone(),
                write(&loaded.header, Origin::Header(at)),
            )
        })
        .collect();
    Ok(ExplicitTexts { files, headers })
}

impl Session {
    /// A session that only checks code. The functions of the standard
    /// library are ready in it, as in a build.
    fn checking() -> Result<Self, Failed> {
        Ok(Self {
            scratch: tempdir().map_err(Error::backend)?,
            libraries: Vec::new(),
            options: Options::debug(),
            std: Vec::new(),
        })
    }

    /// A session that builds with `options`.
    fn building(options: Options) -> Result<Self, Failed> {
        let mut session = Self {
            scratch: tempdir().map_err(Error::backend)?,
            libraries: Vec::new(),
            options,
            std: Vec::new(),
        };
        session.std = session.standard()?;
        Ok(session)
    }

    /// The object files of the standard library for the options of the
    /// session, built when the compiler has not kept them yet. With no
    /// folder to keep them in, each build makes them.
    fn standard(&self) -> Result<Vec<PathBuf>, Failed> {
        let named = self.options.name();
        let mut parts = vec![COMPILER.as_bytes(), named.as_bytes()];
        for file in &FILES {
            parts.push(file.name.as_bytes());
            parts.push(file.text.as_bytes());
        }
        let kept = root().map(|root| root.join("standard"));
        let folder = match &kept {
            Some(kept) => kept.join(name_of(&parts)),
            None => self.scratch.path().join("standard"),
        };
        let new = !folder.is_dir();
        let front = self.front(&Code::Standard, None, &[], Start::Main, Tests::Left)?;
        let parts: Vec<(Origin, String)> = FILES
            .iter()
            .enumerate()
            .map(|(at, file)| (Origin::Library(at), file.name.to_string()))
            .collect();
        let (files, _) = c_files(&front.checked, &parts)?;
        let objects = objects(&files, &folder, &self.options, STANDARD_KEPT)?;
        if new
            && let Some(kept) = &kept
            && let Err(error) = trim_folders(kept, STANDARD_FOLDERS)
        {
            eprintln!("math: {} was not trimmed: {error}", kept.display());
        }
        Ok(objects)
    }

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
            Code::Standard => (front, Vec::new()),
        };
        if let Some(error) = left_out(&made.source, &made.checked.facts) {
            return Err(fault(error.into()));
        }
        Ok(Written { texts })
    }

    /// Reads and checks the code of a build. `name` is the name of the
    /// project, `uses` are the libraries its code uses, by their places in
    /// the list, `start` says where a program starts, and `tests` what the
    /// build does with the tests.
    fn front(
        &self,
        code: &Code,
        name: Option<&str>,
        uses: &[usize],
        start: Start,
        tests: Tests,
    ) -> Result<Front, Failed> {
        let fail = |error: Error| match code {
            Code::Project(project) => self.failed(error, project),
            Code::Single { .. } | Code::Standard => Failed::from(error),
        };
        let mut source = ast::Program::default();
        standard(&mut source).map_err(fail)?;
        // Only the headers the code can reach, so 2 libraries that do not
        // know of each other never meet.
        for at in self.reached(uses) {
            let header = &self.libraries[at].header;
            let tokens = lex(header, Origin::Header(at)).map_err(fail)?;
            parse(header, tokens, &mut source).map_err(fail)?;
        }
        match code {
            Code::Single { text, .. } => {
                let tokens = lex(text, Origin::Program).map_err(fail)?;
                parse(text, tokens, &mut source).map_err(fail)?;
            }
            Code::Project(project) => {
                for (at, file) in project.files.iter().enumerate() {
                    let tokens = lex(&file.text, Origin::File(at)).map_err(fail)?;
                    parse(&file.text, tokens, &mut source).map_err(fail)?;
                }
            }
            Code::Standard => {}
        }
        let own = match code {
            Code::Single { .. } | Code::Project(_) => Unit::Own,
            Code::Standard => Unit::Std,
        };
        let has_main = source
            .functions
            .iter()
            .any(|function| function.name == MAIN && function.pos.origin.unit() == Unit::Own);
        // A file that stands alone is a program, and says so when it has
        // no `main`. So is a project with a function named to start in,
        // and one whose tests run.
        let program = has_main || matches!(code, Code::Single { .. }) || start.word().is_some();
        let files: Vec<String> = match code {
            Code::Single { file, .. } => vec![(*file).to_string()],
            Code::Project(project) => project.files.iter().map(|file| file.name.clone()).collect(),
            Code::Standard => Vec::new(),
        };
        // `math run` starts a test by its name too, for the run button of
        // an editor, so the tests are read then.
        let tests = match start {
            Start::Function(name) if source.tests.iter().any(|test| test.name == name) => {
                Tests::Checked
            }
            Start::Main | Start::Function(_) | Start::Tests => tests,
        };
        let used = self.used();
        let world = World {
            own,
            name: name.filter(|_| !program),
            libraries: &used,
            uses,
            program,
            start: match start {
                Start::Function(name) => name,
                Start::Main | Start::Tests => MAIN,
            },
            ready_std: own != Unit::Std,
            tests,
            files: &files,
        };
        let checked = check(&source, &world).map_err(fail)?;
        Ok(Front {
            source,
            checked,
            used,
            program,
        })
    }

    /// The libraries of the build as the checker sees them.
    fn used(&self) -> Vec<Used> {
        let used = |loaded: &Loaded| Used {
            name: loaded.about.name.clone(),
            uses: loaded.uses.clone(),
        };
        self.libraries.iter().map(used).collect()
    }

    /// The libraries some code reaches: the ones it uses, the ones those
    /// use, and so on, in the order of the list.
    fn reached(&self, uses: &[usize]) -> Vec<usize> {
        let mut reached = vec![false; self.libraries.len()];
        let mut open = uses.to_vec();
        while let Some(at) = open.pop() {
            if !reached[at] {
                reached[at] = true;
                open.extend(&self.libraries[at].uses);
            }
        }
        (0..reached.len()).filter(|at| reached[*at]).collect()
    }

    /// The error of a build of a project, with the names of its texts.
    fn failed(&self, error: Error, project: &Project) -> Failed {
        let path = |file: &File| project.folder.join(&file.name).display().to_string();
        Failed {
            error,
            texts: Texts {
                files: project.files.iter().map(path).collect(),
                libraries: self
                    .libraries
                    .iter()
                    .map(|loaded| loaded.about.name.clone())
                    .collect(),
            },
        }
    }

    /// Builds a program from its checked code, 1 C file for each of the
    /// Math files `parts`, in `target`. It links the objects and writes the
    /// program over the one in `target`, with `key` as the name of what it
    /// was built from. A run holds the one in `target`: the new program
    /// stays in a folder of its own then.
    fn put(
        &self,
        program: Program,
        checked: &typed::Program,
        parts: &[(Origin, String)],
        target: &Path,
        key: &str,
    ) -> Result<Place, Failed> {
        let name = program.path.file_name().unwrap_or_default();
        let (files, mut links) = c_files(checked, parts)?;
        let c_folder = target.join(C_FOLDER).join(name);
        let mut objects = objects(&files, &c_folder, &self.options, PROGRAM_KEPT)?;
        for loaded in &self.libraries {
            links.add(&loaded.about.links);
            objects.extend(loaded.objects.iter().cloned());
        }
        objects.extend(self.std.iter().cloned());
        let folder = tempdir().map_err(Error::backend)?;
        let path = folder.path().join(name);
        link(&objects, &links, &self.options, &path)?;
        let written = program.put(&path, key).map_err(|error| {
            Error::new(format!("cannot write {}: {error}", program.path.display()))
        })?;
        Ok(if written {
            Place::Target(program)
        } else {
            Place::Loose { path, folder }
        })
    }

    /// A name for everything a program of a project is built from: what
    /// its library would be built from, the function it starts in, and
    /// what each library it links was built from. A change behind the
    /// header of a library changes the program, which links its code.
    fn program_key(&self, project: &Project, uses: &[usize], start: Start) -> String {
        let built_from = self.built_from(project, uses);
        let named = self.options.name();
        let mut parts = vec![
            built_from.as_bytes(),
            start.word().unwrap_or(MAIN).as_bytes(),
            named.as_bytes(),
        ];
        for at in self.reached(uses) {
            parts.push(self.libraries[at].about.built_from.as_bytes());
        }
        name_of(&parts)
    }

    /// Loads every library a project uses. Gives their places in the list,
    /// in the order of the project file. `chain` are the folders of the
    /// projects whose libraries are being loaded around this one.
    fn load_all(
        &mut self,
        project: &Project,
        chain: &mut Vec<PathBuf>,
    ) -> Result<Vec<usize>, Failed> {
        let mut uses = Vec::with_capacity(project.dependencies.len());
        for (at, (name, source)) in project.dependencies.iter().enumerate() {
            let loaded = self.load(name, source, &project.dependencies, chain);
            // A mistake with no place of its own is about this library, so
            // an editor shows it where the project file names it.
            let placed = |failed: Failed| match project.place_of(at) {
                Some(place) => Failed {
                    error: failed.error.placed(place),
                    texts: failed.texts,
                },
                None => failed,
            };
            uses.push(loaded.map_err(placed)?);
        }
        Ok(uses)
    }

    /// Loads a library and the ones it uses. `siblings` are the libraries
    /// the same project file names: a library file finds the ones it uses
    /// among them.
    fn load(
        &mut self,
        name: &str,
        source: &Source,
        siblings: &[(String, Source)],
        chain: &mut Vec<PathBuf>,
    ) -> Result<usize, Failed> {
        match source {
            Source::File(path) => {
                let library = Library::read(path)?;
                let told = |problem: String| Error::new(format!("{}: {problem}", path.display()));
                if library.about.name != name {
                    return Err(told(format!(
                        "this is the library `{}`, the project file calls it `{name}`",
                        library.about.name
                    ))
                    .into());
                }
                if library.about.compiler != *COMPILER {
                    return Err(told(
                        "another compiler made this library file, build the library again"
                            .to_string(),
                    )
                    .into());
                }
                let mut uses = Vec::with_capacity(library.about.uses.len());
                for needs in &library.about.uses {
                    let found = siblings.iter().find(|(sibling, _)| *sibling == needs.name);
                    let Some((_, source)) = found else {
                        return Err(told(format!(
                            "`{name}` uses the library `{}`, name it in the project file too",
                            needs.name
                        ))
                        .into());
                    };
                    let at = self.load(&needs.name, source, siblings, chain)?;
                    if self.libraries[at].about.header != needs.header {
                        return Err(told(format!(
                            "`{name}` was built with another `{}`, build `{name}` again",
                            needs.name
                        ))
                        .into());
                    }
                    uses.push(at);
                }
                self.add(library, uses)
            }
            Source::Folder(folder) => {
                let project = Project::read(folder)?;
                let told = |problem: String| Error::new(format!("{}: {problem}", folder.display()));
                if project.name != name {
                    return Err(told(format!(
                        "this is the project `{}`, the project file calls it `{name}`",
                        project.name
                    ))
                    .into());
                }
                let place = folder
                    .canonicalize()
                    .map_err(|error| told(error.to_string()))?;
                if chain.contains(&place) {
                    return Err(told(format!(
                        "`{name}` uses itself through the libraries it uses"
                    ))
                    .into());
                }
                chain.push(place.clone());
                let uses = self.load_all(&project, chain)?;
                chain.pop();
                let built_from = self.built_from(&project, &uses);
                let loaded = |known: &Loaded| known.about.built_from == built_from;
                if let Some(at) = self.libraries.iter().position(loaded) {
                    return Ok(at);
                }
                let file = format!("{name}.{ENDING}");
                // A library is kept once for each set of options.
                let named = self.options.name();
                let folder_name = name_of(&[place.to_string_lossy().as_bytes(), named.as_bytes()]);
                let kept = root().map(|root| root.join("libs").join(folder_name).join(file));
                let ready = match &kept {
                    Some(kept) if kept.is_file() => match Library::read(kept) {
                        Ok(library) => {
                            Some(library).filter(|library| library.about.built_from == built_from)
                        }
                        Err(error) => {
                            eprintln!("math: {}, it is built again", error.message());
                            None
                        }
                    },
                    _ => None,
                };
                let library = match ready {
                    Some(library) => library,
                    None => {
                        let code = Code::Project(&project);
                        let named = Some(project.name.as_str());
                        let front = self.front(&code, named, &uses, Start::Main, Tests::Left)?;
                        if front.program {
                            return Err(told(format!(
                                "`{name}` has a `main`, so it is a program and no library"
                            ))
                            .into());
                        }
                        let library = self.library(&project, &uses, &front)?;
                        if let Some(kept) = &kept
                            && let Err(error) = store(&library.to_bytes()?, kept)
                        {
                            eprintln!("math: `{name}` was not kept for the next build: {error}");
                        }
                        library
                    }
                };
                self.add(library, uses)
            }
        }
    }

    /// Takes a library into the list and puts its object files where the
    /// linker finds them. Gives its place in the list.
    fn add(&mut self, library: Library, uses: Vec<usize>) -> Result<usize, Failed> {
        let Library {
            about,
            header,
            objects,
        } = library;
        let same = |known: &Loaded| known.about.name == about.name;
        if let Some(at) = self.libraries.iter().position(same) {
            if self.libraries[at].about.built_from == about.built_from {
                return Ok(at);
            }
            return Err(Error::new(format!(
                "2 different libraries of this build have the name `{}`",
                about.name
            ))
            .into());
        }
        let kept = root().map(|root| root.join("objects"));
        let folder = kept
            .clone()
            .unwrap_or_else(|| self.scratch.path().to_path_buf());
        let mut paths = Vec::with_capacity(objects.len());
        let mut stored = false;
        for (at, object) in objects.iter().enumerate() {
            let path = folder.join(format!("{}-{}-{at}.{OBJECT}", about.name, about.built_from));
            if !path.is_file() {
                store(object, &path).map_err(|error| {
                    Error::new(format!("cannot write {}: {error}", path.display()))
                })?;
                stored = true;
            }
            paths.push(path);
        }
        if stored && let Some(kept) = &kept {
            tidy(kept, OBJECTS_KEPT);
        }
        self.libraries.push(Loaded {
            about,
            header,
            objects: paths,
            uses,
        });
        Ok(self.libraries.len() - 1)
    }

    /// A name for everything a library is built from: the compiler, the
    /// project file, the sources and the headers of the libraries it uses.
    /// A change behind the header of a library it uses does not change the
    /// name, so the library is not built again for it.
    fn built_from(&self, project: &Project, uses: &[usize]) -> String {
        let named = self.options.name();
        let mut parts = vec![
            COMPILER.as_bytes(),
            named.as_bytes(),
            project.manifest.as_bytes(),
        ];
        for file in &project.files {
            parts.push(file.name.as_bytes());
            parts.push(file.text.as_bytes());
        }
        for at in uses {
            let about = &self.libraries[*at].about;
            parts.push(about.name.as_bytes());
            parts.push(about.header.as_bytes());
        }
        name_of(&parts)
    }

    /// Makes the library of a project from its checked code, with the
    /// object file of each of its Math files.
    fn library(&self, project: &Project, uses: &[usize], front: &Front) -> Result<Library, Failed> {
        let header = self.header(project, uses, front)?;
        let fail = |error: Error| self.failed(error, project);
        let (files, links) = c_files(&front.checked, &parts_of(project)).map_err(fail)?;
        // The objects of a library are kept in its own `target`. A library
        // that cannot have one, like one in a folder that cannot change,
        // compiles each C file each time.
        let folder = match target_in(&project.folder) {
            Ok(target) => target.join(C_FOLDER).join(&project.name),
            Err(error) => {
                eprintln!(
                    "math: the objects of `{}` are not kept, {}: {error}",
                    project.name,
                    project.folder.display()
                );
                self.scratch.path().join(&project.name)
            }
        };
        let paths = objects(&files, &folder, &self.options, PROGRAM_KEPT).map_err(fail)?;
        let mut objects = Vec::with_capacity(paths.len());
        for path in &paths {
            let bytes = read(path)
                .map_err(|error| Error::new(format!("cannot read {}: {error}", path.display())))?;
            objects.push(bytes);
        }
        let needs = |at: &usize| {
            let about = &self.libraries[*at].about;
            Needs {
                name: about.name.clone(),
                header: about.header.clone(),
            }
        };
        Ok(Library {
            about: About {
                name: project.name.clone(),
                compiler: COMPILER.clone(),
                built_from: self.built_from(project, uses),
                header: name_of(&[header.as_bytes()]),
                uses: uses.iter().map(needs).collect(),
                links,
            },
            header,
            objects,
        })
    }

    /// The header of the library of a project, from its checked code.
    fn header(&self, project: &Project, uses: &[usize], front: &Front) -> Result<String, Failed> {
        let fail = |error: Error| self.failed(error, project);
        if front.program {
            return Err(Error::new(format!(
                "`{}` has a `main`, so it is a program and no library",
                project.name
            ))
            .into());
        }
        let world = World {
            own: Unit::Own,
            name: Some(&project.name),
            libraries: &front.used,
            uses,
            program: false,
            start: MAIN,
            ready_std: true,
            tests: Tests::Left,
            files: &[],
        };
        header::write(
            &project.name,
            &front.source,
            &front.checked,
            &world,
            &project.files,
        )
        .map_err(fail)
    }
}

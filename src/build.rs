//! Builds what a path names: a program of 1 file, or a project with the
//! libraries it uses. Each Hilen file becomes 1 C file, which `cc` compiles.
//! A library is built 1 time for each set of options and kept as a library
//! file, and the standard library the same way as object files, so a build
//! of a program makes only the code of the program. A program goes into the
//! `target` folder, and a build whose sources did not change builds
//! nothing.

pub mod c_view;
pub mod explicit;
mod libraries;
mod objects;

use std::{
    env::current_exe,
    fs::{create_dir_all, read_to_string},
    path::{Path, PathBuf},
    sync::LazyLock,
    time::UNIX_EPOCH,
};

use tempfile::{TempDir, tempdir};

use self::objects::{CFile, CFiles, c_files, first_round, objects};
use crate::{
    ast,
    c_mode::{StdHeaders, std_headers},
    cache::{name_of, root, trim, trim_folders},
    check::{Tests, Used, World, check},
    embed::Inputs,
    error::{self, Error, Origin, Pos, Texts, Unit},
    export,
    lexer::lex,
    libfile::{About, ENDING},
    library::{FILES, standard},
    link::{CLinks, link},
    options::{Options, Wanted},
    parser::parse,
    project::{File, Project, SOURCE},
    script,
    target::{Program, TARGET, target_in},
    typed,
};

/// The C of the Hilen files of the standard library and their headers.
pub(super) struct Standard {
    pub(super) headers: StdHeaders,
    files: CFiles,
}

/// The C of the standard library, made 1 time in a run of `hilen`, or why
/// it has none.
static STANDARD: LazyLock<Result<Standard, String>> =
    LazyLock::new(|| made_standard().map_err(|failed| failed.error.message().to_string()));

fn made_standard() -> Result<Standard, Failed> {
    let session = Session::checking()?;
    let front = session.front(&Code::Standard, None, &[], Start::Main, Tests::Left)?;
    let parts = std_parts();
    let (across, _) = first_round(&front.checked, &parts, &StdHeaders::default())?;
    let headers = std_headers(&front.checked, &parts, &across)?;
    let files = c_files(&front.checked, &parts, false, &[], (&headers, None))?;
    Ok(Standard { headers, files })
}

/// The C of the standard library.
pub(super) fn standard_c() -> Result<&'static Standard, Failed> {
    STANDARD
        .as_ref()
        .map_err(|message| Failed::from(Error::new(message.clone())))
}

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
/// The folder in a `target` folder that holds a build with swapped C in a
/// folder named by its label, see `build_swapped`.
const COMPARED: &str = "compare";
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
    /// In a function that takes no value, which `hl run` names.
    Function(&'a str),
    /// In the test that its first argument names, for `hl test`.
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

/// C files that take the place of the ones hilen writes for a program.
pub struct Swap<'a> {
    /// The name of the folder of the build in `target/compare`.
    pub label: &'a str,
    /// The name of a C file of the program, like `main.c`, with its C.
    pub files: &'a [(String, String)],
}

/// A library of the build.
struct Loaded {
    about: About,
    export: String,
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
    /// The export of the library at `at` of the ones `project` loaded, as
    /// the code of that library.
    Export { project: &'a Project, at: usize },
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
    inputs: Inputs,
    single: PathBuf,
    script: bool,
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
    built(path, start, wanted, None)
}

/// Builds the program at `path` from its `main` like `build`, with the C
/// files of `swap` in place of the ones hilen writes. It goes into the
/// folder of the label of `swap` in `target/compare`, so the program in
/// `target` stays as it is.
pub fn build_swapped(path: &Path, wanted: &Wanted, swap: &Swap) -> Result<Made, Failed> {
    built(path, Start::Main, wanted, Some(swap))
}

fn built(path: &Path, start: Start, wanted: &Wanted, swap: Option<&Swap>) -> Result<Made, Failed> {
    let project = Project::find(path)?;
    let swaps = swap.map_or(&[][..], |swap| swap.files);
    let profiles = project.as_ref().map(|project| project.profiles.clone());
    let options = wanted
        .options(&profiles.unwrap_or_default())
        .map_err(Error::new)?;
    let mut session = Session::building(options)?;
    let Some(project) = project else {
        if path.extension().is_none_or(|ending| ending != SOURCE) && !script::is_script(path) {
            return Err(Error::new("a source file must end in `.hl`").into());
        }
        let text = read_to_string(path)
            .map_err(|error| Error::new(format!("cannot read the file: {error}")))?;
        let cached = script::source(&text)
            .then(|| script::cache(path))
            .transpose()?;
        let folder = path.parent().unwrap_or(Path::new(""));
        let name = path.file_stem().unwrap_or_default().to_string_lossy();
        let file = path.file_name().unwrap_or_default().to_string_lossy();
        let folder = cached.as_deref().unwrap_or(folder);
        let name = if cached.is_some() { "script" } else { &name };
        let target = swapped_target(target_of(folder)?, swap)?;
        let program = Program::new(&target, name, start.word());
        // A failed `expect` names the file, so the name is a part of the key.
        let named = session.options.name();
        session.single = path.to_path_buf();
        let key = name_of(&[
            COMPILER.as_bytes(),
            text.as_bytes(),
            session.inputs.key(path, &text).as_bytes(),
            file.as_bytes(),
            start.word().unwrap_or(MAIN).as_bytes(),
            named.as_bytes(),
        ]);
        let key = swapped_key(key, swaps);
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
        let place = session.put(program, &front.checked, &parts, &target, (&key, swaps))?;
        return Ok(Made::Program {
            place,
            fresh: false,
        });
    };
    session.script = project.script_index().is_some();
    let cached = session.script.then(|| script::cache(path)).transpose()?;
    let uses = session.load_all(&project, &mut Vec::new())?;
    let folder = cached.as_deref().unwrap_or(&project.folder);
    let target = swapped_target(target_of(folder)?, swap)?;
    let program = Program::new(&target, &project.name, start.word());
    let key = swapped_key(session.program_key(&project, &uses, start), swaps);
    if program.fresh(&key) {
        let place = Place::Target(program);
        return Ok(Made::Program { place, fresh: true });
    }
    let code = Code::Project(&project);
    let front = session.front(&code, Some(&project.name), &uses, start, start.tests())?;
    if front.program {
        let place = session
            .put(
                program,
                &front.checked,
                &parts_of(&project),
                &target,
                (&key, swaps),
            )
            .map_err(|failed| session.failed(failed.error, &project))?;
        return Ok(Made::Program {
            place,
            fresh: false,
        });
    }
    if swap.is_some() {
        return Err(Error::new(
            "this project has no `main`, so it is a library and has no program",
        )
        .into());
    }
    let library = session.library(&project, &uses, &front)?;
    let name = format!("{}.{ENDING}", project.name);
    library.write(&project.folder.join(name))?;
    Ok(Made::Library)
}

/// The folder a build with `swap` goes into in `target`, made when it is
/// not there. `target` itself for a build with no swap.
fn swapped_target(target: PathBuf, swap: Option<&Swap>) -> Result<PathBuf, Failed> {
    let Some(swap) = swap else {
        return Ok(target);
    };
    let folder = target.join(COMPARED).join(swap.label);
    create_dir_all(&folder)
        .map_err(|error| Error::new(format!("cannot make {}: {error}", folder.display())))?;
    Ok(folder)
}

/// The key of a build with the C files `swaps` in place of the ones hilen
/// writes.
fn swapped_key(key: String, swaps: &[(String, String)]) -> String {
    if swaps.is_empty() {
        return key;
    }
    let mut parts = vec![key.as_bytes()];
    for (name, text) in swaps {
        parts.extend([name.as_bytes(), text.as_bytes()]);
    }
    name_of(&parts)
}

/// Puts the C of each of `swaps` in place of the C file of its name.
fn swapped(files: &mut [CFile], swaps: &[(String, String)]) -> Result<(), Error> {
    for (name, text) in swaps {
        let Some(file) = files.iter_mut().find(|file| file.name == *name) else {
            let names: Vec<&str> = files.iter().map(|file| file.name.as_str()).collect();
            return Err(Error::new(format!(
                "the program has no C file `{name}`, its C files are {}",
                names.join(", ")
            )));
        };
        file.text.clone_from(text);
    }
    Ok(())
}

/// The Hilen files of a project, each with its origin.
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

/// The Hilen files of the standard library, each as a part of its build.
fn std_parts() -> Vec<(Origin, String)> {
    FILES
        .iter()
        .enumerate()
        .map(|(at, file)| (Origin::Library(at), file.name.to_string()))
        .collect()
}

/// Trims a folder of kept files. A folder that cannot be trimmed only
/// grows, so the build goes on and says so.
fn tidy(folder: &Path, most: usize) {
    tidy_of(folder, OBJECT, most);
}

fn tidy_of(folder: &Path, ending: &str, most: usize) {
    if let Err(error) = trim(folder, ending, most) {
        eprintln!("hl: {} was not trimmed: {error}", folder.display());
    }
}

impl Session {
    /// A session that only checks code. The functions of the standard
    /// library are ready in it, as in a build.
    fn checking() -> Result<Self, Failed> {
        Ok(Self {
            inputs: Default::default(),
            single: PathBuf::new(),
            script: false,
            scratch: tempdir().map_err(Error::backend)?,
            libraries: Vec::new(),
            options: Options::debug(),
            std: Vec::new(),
        })
    }

    /// A session that builds with `options`.
    fn building(options: Options) -> Result<Self, Failed> {
        let mut session = Self {
            inputs: Default::default(),
            single: PathBuf::new(),
            script: false,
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
        let std = standard_c()?;
        let objects = objects(
            &std.files.files,
            &folder,
            &self.options,
            STANDARD_KEPT,
            (&std.headers, false),
        )?;
        if new
            && let Some(kept) = &kept
            && let Err(error) = trim_folders(kept, STANDARD_FOLDERS)
        {
            eprintln!("hl: {} was not trimmed: {error}", kept.display());
        }
        Ok(objects)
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
            Code::Project(project) | Code::Export { project, .. } => self.failed(error, project),
            Code::Single { .. } | Code::Standard => Failed::from(error),
        };
        let mut source = ast::Program::default();
        standard(&mut source).map_err(fail)?;
        // Only the exports the code can reach, so 2 libraries that do not
        // know of each other never meet.
        for at in self.reached(uses) {
            let export = &self.libraries[at].export;
            let tokens = lex(export, Origin::Export(at)).map_err(fail)?;
            parse(export, tokens, &mut source).map_err(fail)?;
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
                    if script::source(&file.text)
                        && !source.functions.iter().any(|function| {
                            function.name == MAIN && function.pos.origin == Origin::File(at)
                        })
                    {
                        let pos = Pos {
                            origin: Origin::File(at),
                            line: 1,
                            column: 1,
                        };
                        return Err(fail(Error::at(pos, "a script needs a `main` block")));
                    }
                }
            }
            Code::Export { at, .. } => {
                let export = &self.libraries[*at].export;
                let tokens = lex(export, Origin::Export(*at)).map_err(fail)?;
                parse(export, tokens, &mut source).map_err(fail)?;
            }
            Code::Standard => {}
        }
        let own = match code {
            Code::Single { .. } | Code::Project(_) => Unit::Own,
            Code::Standard => Unit::Std,
            Code::Export { at, .. } => Unit::Library(*at),
        };
        let has_main = source
            .functions
            .iter()
            .any(|function| function.name == MAIN && function.pos.origin.unit() == Unit::Own);
        if has_main
            && let Code::Project(project) = code
            && project.export.is_some()
        {
            let file = project.folder.join(export::FILE);
            let told = Error::new(format!(
                "{}: `{}` has a `main`, so it is a program, which exports nothing",
                file.display(),
                project.name
            ));
            return Err(fail(told.placed(error::Place { file, bytes: 0..0 })));
        }
        // A file that stands alone is a program, and says so when it has
        // no `main`. So is a project with a function named to start in,
        // and one whose tests run.
        let program = has_main || matches!(code, Code::Single { .. }) || start.word().is_some();
        let files: Vec<String> = match code {
            Code::Single { file, .. } => vec![(*file).to_string()],
            Code::Project(project) => project.files.iter().map(|file| file.name.clone()).collect(),
            Code::Standard | Code::Export { .. } => Vec::new(),
        };
        // `hl run` starts a test by its name too, for the run button of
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
            inputs: Some(&self.inputs),
            base: Some(match code {
                Code::Project(project) => project.folder.as_path(),
                _ => self.single.parent().unwrap_or(Path::new("")),
            }),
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
    /// Hilen files `parts`, in `target`, with the C files of `swaps` in place
    /// of the ones hilen writes. It links the objects and writes the program
    /// over the one in `target`, with `key` as the name of what it was built
    /// from. A run holds the one in `target`: the new program stays in a
    /// folder of its own then.
    fn put(
        &self,
        program: Program,
        checked: &typed::Program,
        parts: &[(Origin, String)],
        target: &Path,
        (key, swaps): (&str, &[(String, String)]),
    ) -> Result<Place, Failed> {
        let name = program.path.file_name().unwrap_or_default();
        let libraries = self.library_links();
        let others: Vec<String> = self
            .libraries
            .iter()
            .flat_map(|loaded| loaded.about.linked.iter().cloned())
            .collect();
        let std = &standard_c()?.headers;
        let named = name.to_string_lossy();
        let library_names: Vec<String> = self
            .libraries
            .iter()
            .map(|loaded| loaded.about.name.clone())
            .collect();
        let made = c_files(
            checked,
            parts,
            libraries.args,
            &others,
            (std, Some((&named, &library_names))),
        )?;
        let mut files = made.files;
        swapped(&mut files, swaps)?;
        let mut links = made.links;
        links.add(&libraries);
        let c_folder = target.join(C_FOLDER).join(name);
        let mut objects = objects(&files, &c_folder, &self.options, PROGRAM_KEPT, (std, true))?;
        for loaded in &self.libraries {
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

    /// What the C functions of the loaded libraries need.
    fn library_links(&self) -> CLinks {
        let mut links = CLinks::default();
        for loaded in &self.libraries {
            links.add(&loaded.about.links);
        }
        links
    }

    /// A name for everything a program of a project is built from: what
    /// its library would be built from, the function it starts in, and
    /// what each library it links was built from. A change behind the
    /// export of a library changes the program, which links its code.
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
}

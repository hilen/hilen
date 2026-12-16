//! A project: a folder with a project file, `math.toml`. Every `.math`
//! file in that folder is a part of the project, and the project file
//! names the libraries the project uses.

use std::{
    collections::BTreeMap,
    fs::{read_dir, read_to_string},
    io,
    ops::Range,
    path::{Path, PathBuf},
};

use serde::Deserialize;
use toml::Spanned;

use crate::{
    error::{Error, Place},
    export,
    lexer::is_name,
    names::is_small_case,
    options::Profiles,
    script,
};

/// The name of the project file.
pub const MANIFEST: &str = "math.toml";
/// The ending of a source file.
pub const SOURCE: &str = "math";
/// The name of the standard library, which no project can have.
const STANDARD: &str = "std";

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct Manifest {
    package: Package,
    #[serde(default)]
    dependencies: BTreeMap<Spanned<String>, Dependency>,
    #[serde(default)]
    profile: Profiles,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct Package {
    name: Spanned<String>,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct Dependency {
    path: Option<PathBuf>,
    lib: Option<PathBuf>,
}

/// Where a library a project uses comes from.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Source {
    /// The folder of the project of the library. The compiler builds it.
    Folder(PathBuf),
    /// A ready library file.
    File(PathBuf),
}

#[derive(Clone)]
pub struct File {
    /// The name of the file, like `orbit.math`.
    pub name: String,
    pub text: String,
}

#[derive(Clone)]
pub struct Project {
    pub folder: PathBuf,
    pub name: String,
    /// The text of the project file.
    pub manifest: String,
    /// The libraries the project uses, in the order of their names.
    pub dependencies: Vec<(String, Source)>,
    /// The bytes of the name of each library in the project file, in the
    /// order of `dependencies`.
    named_at: Vec<Range<usize>>,
    /// The source files, in the order of their names.
    pub files: Vec<File>,
    /// The text of `export.math`, which names what a library gives.
    pub export: Option<String>,
    /// How the project builds, `[profile.debug]` and `[profile.release]`.
    pub profiles: Profiles,
}

/// The name is one a project or a library can have: small letters, digits
/// and `_` behind a letter, and not the name of the standard library.
pub fn is_project_name(name: &str) -> bool {
    let starts = name.chars().next().is_some_and(|c| c.is_ascii_lowercase());
    starts && is_small_case(name) && is_name(name) && name != STANDARD
}

impl Project {
    /// The project a path is a part of: a folder with a project file, the
    /// project file itself, or a source file next to one. None for a source
    /// file that stands alone.
    pub fn find(path: &Path) -> Result<Option<Self>, Error> {
        if script::is_script(path) {
            let path = path.canonicalize().map_err(Error::backend)?;
            let text = read_to_string(&path).map_err(Error::backend)?;
            return Self::script(&path, text);
        }
        let folder = if path.is_dir() {
            path
        } else {
            match path.parent() {
                // A bare file name has the empty folder, the one a command
                // runs in.
                Some(folder) if folder.as_os_str().is_empty() => Path::new("."),
                Some(folder) => folder,
                None => return Ok(None),
            }
        };
        if folder.join(MANIFEST).is_file() {
            Self::read(folder).map(Some)
        } else if path.is_dir() {
            Err(Error::new(format!(
                "{} has no project file `{MANIFEST}`",
                path.display()
            )))
        } else {
            Ok(None)
        }
    }

    pub fn script_index(&self) -> Option<usize> {
        self.files
            .iter()
            .position(|file| script::source(&file.text))
    }

    pub fn requested_file(&self, path: &Path) -> Option<usize> {
        self.script_index().or_else(|| {
            let name = path.file_name()?.to_string_lossy();
            self.files.iter().position(|file| file.name == name)
        })
    }

    pub fn script(path: &Path, text: String) -> Result<Option<Self>, Error> {
        let Some(folder) = path
            .ancestors()
            .skip(1)
            .find(|dir| dir.join(MANIFEST).is_file())
        else {
            return Ok(None);
        };
        let mut project = Self::read(folder)?;
        let name = path.strip_prefix(folder).expect("ancestor of script");
        project.files.retain(|file| folder.join(&file.name) != path);
        project.files.push(File {
            name: name.to_string_lossy().into_owned(),
            text,
        });
        Ok(Some(project))
    }

    /// Reads the project in a folder.
    pub fn read(folder: &Path) -> Result<Self, Error> {
        let path = folder.join(MANIFEST);
        let told = |problem: String| Error::new(format!("{}: {problem}", path.display()));
        // A mistake of the project file, with the bytes it is about.
        let told_at = |bytes: Range<usize>, problem: String| {
            let file = path.clone();
            told(problem).placed(Place { file, bytes })
        };
        let manifest = read_to_string(&path).map_err(|error| told(format!("{error}")))?;
        let Manifest {
            package,
            dependencies,
            profile,
        } = toml::from_str(&manifest).map_err(|error| {
            let problem = error.message().to_string();
            match error.span() {
                Some(bytes) => told_at(bytes, problem),
                None => told(problem),
            }
        })?;
        let named = package.name.span();
        let package = package.name.into_inner();
        if !is_project_name(&package) {
            return Err(told_at(
                named,
                format!(
                    "`{package}` is no name for a project, a name is written in small letters, digits and `_` behind a letter"
                ),
            ));
        }
        let mut found = Vec::with_capacity(dependencies.len());
        let mut named_at = Vec::with_capacity(dependencies.len());
        for (name, dependency) in dependencies {
            let bytes = name.span();
            let name = name.into_inner();
            let source = match (dependency.path, dependency.lib) {
                (Some(path), None) => Source::Folder(folder.join(path)),
                (None, Some(file)) => Source::File(folder.join(file)),
                _ => {
                    return Err(told_at(
                        bytes,
                        format!(
                            "the library `{name}` needs 1 of `path`, the folder of its project, and `lib`, its library file"
                        ),
                    ));
                }
            };
            if name == package {
                return Err(told_at(
                    bytes,
                    format!("`{name}` cannot use itself as a library"),
                ));
            }
            found.push((name, source));
            named_at.push(bytes);
        }
        let mut files = sources(folder)?;
        let export = files
            .iter()
            .position(|file| file.name == export::FILE)
            .map(|at| files.remove(at).text);
        Ok(Self {
            files,
            export,
            folder: folder.to_path_buf(),
            name: package,
            manifest,
            dependencies: found,
            named_at,
            profiles: profile,
        })
    }

    /// Where the project file names a library: the library at this place
    /// of `dependencies`.
    pub fn place_of(&self, at: usize) -> Option<Place> {
        let bytes = self.named_at.get(at)?.clone();
        let file = self.folder.join(MANIFEST);
        Some(Place { file, bytes })
    }

    /// Where the project file names the library with this name.
    pub fn named(&self, library: &str) -> Option<Place> {
        let at = self
            .dependencies
            .iter()
            .position(|(name, _)| name == library)?;
        self.place_of(at)
    }
}

/// The source files of a folder, in the order of their names.
fn sources(folder: &Path) -> Result<Vec<File>, Error> {
    let told = |error: io::Error| Error::new(format!("{}: {error}", folder.display()));
    let mut paths = Vec::new();
    for entry in read_dir(folder).map_err(told)? {
        let path = entry.map_err(told)?.path();
        if path.is_file() && path.extension().is_some_and(|ending| ending == SOURCE) {
            paths.push(path);
        }
    }
    paths.sort();
    let mut files = Vec::with_capacity(paths.len());
    for path in paths {
        let text = read_to_string(&path)
            .map_err(|error| Error::new(format!("{}: {error}", path.display())))?;
        if script::source(&text) {
            continue;
        }
        let name = path.file_name().unwrap_or(path.as_os_str());
        files.push(File {
            name: name.to_string_lossy().into_owned(),
            text,
        });
    }
    Ok(files)
}

#[cfg(test)]
mod tests {
    use std::fs::{create_dir, write};

    use tempfile::tempdir;

    use super::*;

    #[test]
    fn a_project_name_is_small_and_starts_with_a_letter() {
        for name in ["geo", "orbit_2", "a"] {
            assert!(is_project_name(name), "{name}");
        }
        for name in ["Geo", "2d", "_x", "std", "if", "my-lib", ""] {
            assert!(!is_project_name(name), "{name}");
        }
    }

    #[test]
    fn a_project_is_its_file_its_sources_and_its_libraries() {
        let dir = tempdir().unwrap();
        let manifest = r#"[package]
name = "orbit"

[dependencies]
shapes = { lib = "libs/shapes.mathlib" }
geo = { path = "../geo" }
"#;
        write(dir.path().join(MANIFEST), manifest).unwrap();
        write(dir.path().join("b.math"), "B = 2\n").unwrap();
        write(dir.path().join("a.math"), "A = 1\n").unwrap();
        write(dir.path().join("notes.txt"), "no source").unwrap();
        create_dir(dir.path().join("deep")).unwrap();
        write(dir.path().join("deep").join("c.math"), "C = 3\n").unwrap();
        let project = Project::read(dir.path()).unwrap();
        assert_eq!(project.name, "orbit");
        let names: Vec<&str> = project
            .files
            .iter()
            .map(|file| file.name.as_str())
            .collect();
        // Only the sources of the folder itself, in the order of their names.
        assert_eq!(names, ["a.math", "b.math"]);
        assert_eq!(
            project.dependencies,
            [
                ("geo".to_string(), Source::Folder(dir.path().join("../geo"))),
                (
                    "shapes".to_string(),
                    Source::File(dir.path().join("libs/shapes.mathlib"))
                ),
            ]
        );
        // The project file says where it names each library.
        let named = |library: &str| project.named(library).map(|place| &manifest[place.bytes]);
        assert_eq!(named("geo"), Some("geo"));
        assert_eq!(named("shapes"), Some("shapes"));
        assert_eq!(named("other"), None);
        assert!(manifest[project.named("geo").unwrap().bytes.start..].starts_with("geo = { path"));
        // A source file next to the project file is a part of the project.
        let found = Project::find(&dir.path().join("a.math")).unwrap();
        assert_eq!(found.map(|project| project.name), Some("orbit".to_string()));
        // One in a folder with no project file stands alone.
        let alone = Project::find(&dir.path().join("deep").join("c.math")).unwrap();
        assert!(alone.is_none());
    }

    #[test]
    fn a_wrong_project_file_says_what_is_wrong() {
        let dir = tempdir().unwrap();
        let told = |manifest: &str| {
            write(dir.path().join(MANIFEST), manifest).unwrap();
            let error = Project::read(dir.path()).err().unwrap();
            let text = error.describe("");
            text.rsplit_once(&format!("{MANIFEST}: "))
                .map(|(_, problem)| problem.to_string())
                .unwrap_or(text)
        };
        assert!(
            told("[package]\nname = \"Orbit\"\n").starts_with("`Orbit` is no name for a project")
        );
        assert_eq!(
            told("[package]\nname = \"orbit\"\n[dependencies]\ngeo = {}\n"),
            "the library `geo` needs 1 of `path`, the folder of its project, and `lib`, its library file"
        );
        assert_eq!(
            told("[package]\nname = \"orbit\"\n[dependencies]\norbit = { path = \".\" }\n"),
            "`orbit` cannot use itself as a library"
        );
        assert!(told("[package]\nname = \"orbit\"\nversion = 1\n").contains("unknown field"));
        // An editor gets the bytes of what is wrong.
        let placed = |manifest: &str| {
            write(dir.path().join(MANIFEST), manifest).unwrap();
            let error = Project::read(dir.path()).err().unwrap();
            let place = error.place().unwrap().clone();
            assert_eq!(place.file, dir.path().join(MANIFEST));
            manifest[place.bytes].to_string()
        };
        assert_eq!(placed("[package]\nname = \"Orbit\"\n"), "\"Orbit\"");
        let no_source = "[package]\nname = \"orbit\"\n[dependencies]\ngeo = {}\n";
        assert_eq!(placed(no_source), "geo");
        assert_eq!(
            placed("[package]\nname = \"orbit\"\nversion = 1\n"),
            "version"
        );
        // A folder with no project file is no project.
        let empty = tempdir().unwrap();
        let error = Project::find(empty.path()).err().unwrap();
        assert!(
            error
                .describe("")
                .ends_with("has no project file `math.toml`")
        );
    }
}

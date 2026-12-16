//! The libraries of a build: read from a library file, or built from the
//! folder of a project and kept for the next build.

use std::{fs::read, path::PathBuf};

use super::{
    C_FOLDER, COMPILER, Code, Failed, Front, Loaded, MAIN, OBJECT, OBJECTS_KEPT, PROGRAM_KEPT,
    Session, Start,
    objects::{c_files, objects},
    parts_of, standard_c, tidy,
};
use crate::{
    cache::{name_of, root, store},
    check::{Tests, World},
    error::{Error, Unit},
    export::{self, Exports, text},
    libfile::{About, ENDING, Library, Needs},
    project::{Project, Source},
    script,
    target::target_in,
};

impl Session {
    /// Loads every library a project uses. Gives their places in the list,
    /// in the order of the project file. `chain` are the folders of the
    /// projects whose libraries are being loaded around this one.
    pub(super) fn load_all(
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
    pub(super) fn load(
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
                    if self.libraries[at].about.export != needs.export {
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
                            eprintln!("hl: {}, it is built again", error.message());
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
                            eprintln!("hl: `{name}` was not kept for the next build: {error}");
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
            export,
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
            export,
            objects: paths,
            uses,
        });
        Ok(self.libraries.len() - 1)
    }

    /// A name for everything a library is built from: the compiler, the
    /// project file, the sources and the exports of the libraries it uses.
    /// A change behind the export of a library it uses does not change the
    /// name, so the library is not built again for it.
    pub(super) fn built_from(&self, project: &Project, uses: &[usize]) -> String {
        let named = self.options.name();
        let mut parts = vec![
            COMPILER.as_bytes(),
            named.as_bytes(),
            project.manifest.as_bytes(),
        ];
        let embedded: Vec<_> = project
            .files
            .iter()
            .map(|file| {
                self.inputs
                    .key(&project.folder.join(&file.name), &file.text)
            })
            .collect();
        parts.extend(embedded.iter().map(String::as_bytes));
        for file in &project.files {
            parts.push(file.name.as_bytes());
            parts.push(file.text.as_bytes());
        }
        // What the library exports changes its export.
        parts.push(export::FILE.as_bytes());
        parts.push(project.export.as_deref().unwrap_or_default().as_bytes());
        for at in uses {
            let about = &self.libraries[*at].about;
            parts.push(about.name.as_bytes());
            parts.push(about.export.as_bytes());
        }
        name_of(&parts)
    }

    /// Makes the library of a project from its checked code, with the
    /// object file of each of its Hilen files.
    pub(super) fn library(
        &self,
        project: &Project,
        uses: &[usize],
        front: &Front,
    ) -> Result<Library, Failed> {
        let export = self.export(project, uses, front)?;
        let fail = |error: Error| self.failed(error, project);
        let others: Vec<String> = self
            .reached(uses)
            .into_iter()
            .flat_map(|at| self.libraries[at].about.linked.iter().cloned())
            .collect();
        let std = &standard_c()?.headers;
        let library_names: Vec<String> = self
            .libraries
            .iter()
            .map(|loaded| loaded.about.name.clone())
            .collect();
        let made = c_files(
            &front.checked,
            &parts_of(project),
            false,
            &others,
            (std, Some((&project.name, &library_names))),
        )
        .map_err(fail)?;
        // The objects of a library are kept in its own `target`. A library
        // that cannot have one, like one in a folder that cannot change,
        // compiles each C file each time.
        let cached = self
            .script
            .then(|| script::cache(&project.folder))
            .transpose()?;
        let folder = match target_in(cached.as_deref().unwrap_or(&project.folder)) {
            Ok(target) => target.join(C_FOLDER).join(&project.name),
            Err(error) => {
                eprintln!(
                    "hl: the objects of `{}` are not kept, {}: {error}",
                    project.name,
                    project.folder.display()
                );
                self.scratch.path().join(&project.name)
            }
        };
        let paths = objects(
            &made.files,
            &folder,
            &self.options,
            PROGRAM_KEPT,
            (std, true),
        )
        .map_err(fail)?;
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
                export: about.export.clone(),
            }
        };
        Ok(Library {
            about: About {
                name: project.name.clone(),
                compiler: COMPILER.clone(),
                built_from: self.built_from(project, uses),
                export: name_of(&[export.as_bytes()]),
                uses: uses.iter().map(needs).collect(),
                links: made.links,
                linked: made.linked,
            },
            export,
            objects,
        })
    }

    /// The export of the library of a project, from its checked code.
    pub(super) fn export(
        &self,
        project: &Project,
        uses: &[usize],
        front: &Front,
    ) -> Result<String, Failed> {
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
            inputs: Some(&self.inputs),
            base: Some(&project.folder),
        };
        let path = project.folder.join(export::FILE);
        let Some(text) = &project.export else {
            return Err(fail(Error::new(format!(
                "{}: the library `{}` has no such file, which names what it gives",
                path.display(),
                project.name
            ))));
        };
        let exports = Exports::read(text, &path).map_err(fail)?;
        text::write(
            &project.name,
            &front.source,
            &front.checked,
            &world,
            &project.files,
            &exports,
        )
        .map_err(fail)
    }
}

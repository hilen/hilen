//! The problems the server sends: the first mistake the compiler finds
//! in a file that stands alone, or in a project. The mistake of a project
//! shows in the file that has it, open or not.

use std::{
    fs::read_to_string,
    ops::Range,
    path::{Path, PathBuf},
};

use lsp_types::{Diagnostic, DiagnosticSeverity, PublishDiagnosticsParams, Uri};

use super::{
    NAME, Server,
    content::{export_uri, is_content},
    explicit::Problem,
    exports::export_view,
    file_of,
    shelf::file_uri,
    text::Lines,
};
use crate::{
    build::{Failed, explicit::look},
    check::{World, check},
    error::{Origin, Pos},
    explicit,
    export::FILE,
    lexer::scan,
    library,
    project::{MANIFEST, Project},
    script,
};

/// Where in its file a mistake is.
enum Spot {
    /// A place the compiler names, by its line and its column.
    At(Pos),
    /// Some bytes of the file.
    Bytes(Range<usize>),
    /// No place: the mistake shows on the first line.
    Top,
}

/// The mistake of a project, with the file an editor shows it in.
struct Mistake {
    file: PathBuf,
    spot: Spot,
    message: String,
}

/// No problems for a file, which takes the ones the editor shows for it
/// away.
pub(super) fn clean(uri: &Uri, version: Option<i32>) -> PublishDiagnosticsParams {
    PublishDiagnosticsParams::new(uri.clone(), Vec::new(), version)
}

/// The mistake of a failed check of a project, with the file that has it:
/// a source file, or the project file for a mistake about a library.
fn mistake_of(project: &Project, failed: &Failed) -> Mistake {
    let Failed { error, texts } = failed;
    let message = error.message().to_string();
    let source = error.pos().and_then(|pos| match pos.origin {
        Origin::File(at) => Some((pos, texts.files.get(at)?)),
        Origin::Program | Origin::Library(_) | Origin::Export(_) => None,
    });
    if let Some((pos, file)) = source {
        let file = PathBuf::from(file);
        // A source file of a library is named through the folder of the
        // project, like `app/../geo/point.math`.
        let own = project
            .files
            .iter()
            .any(|part| project.folder.join(&part.name) == file);
        let file = if own {
            file
        } else {
            file.canonicalize().unwrap_or(file)
        };
        return Mistake {
            file,
            spot: Spot::At(pos),
            message,
        };
    }
    // The export of a library is made from the library, so a mistake in it
    // is told where the project file names the library.
    let export = error.pos().and_then(|pos| match pos.origin {
        Origin::Export(at) => project.named(texts.libraries.get(at)?),
        Origin::Program | Origin::Library(_) | Origin::File(_) => None,
    });
    // The message of a mistake with a place in a text names that text.
    let told = || match error.pos() {
        Some(_) => error.describe_in(&project.name, texts),
        None => message.clone(),
    };
    match export.as_ref().or(error.place()) {
        Some(place) => Mistake {
            file: place.file.clone(),
            spot: Spot::Bytes(place.bytes.clone()),
            message: told(),
        },
        None => Mistake {
            file: project.folder.join(MANIFEST),
            spot: Spot::Top,
            message: told(),
        },
    }
}

impl Server {
    /// What the close of a file changes for the other files in its
    /// folder. With another file of the folder still open its project is
    /// checked again: the closed file now counts as the disk has it. With
    /// none open, the mistakes shown in files that are not open go away.
    pub(super) fn closed(&mut self, uri: &Uri) -> Vec<PublishDiagnosticsParams> {
        let Some(path) = file_of(uri) else {
            return Vec::new();
        };
        let Some(folder) = path.parent() else {
            return Vec::new();
        };
        let beside = |open: &&Uri| file_of(open).is_some_and(|open| open.parent() == Some(folder));
        match self.docs.keys().find(beside).cloned() {
            Some(other) => self.problems(&other, None),
            None => {
                let marked = self.marked.remove(folder).unwrap_or_default();
                marked.iter().map(|uri| clean(uri, None)).collect()
            }
        }
    }

    /// The problems to send after the text of a file changed. A file that
    /// stands alone has the first mistake the compiler finds in it. A
    /// project has 1 mistake, shown in the file it is in, so every open
    /// file of the project gets its problems again. A file of the standard
    /// library or the export of a library is no program and has none.
    pub(super) fn problems(
        &mut self,
        uri: &Uri,
        version: Option<i32>,
    ) -> Vec<PublishDiagnosticsParams> {
        if is_content(uri) {
            return vec![clean(uri, version)];
        }
        let around = match self.export_of(uri) {
            Some(project) => Ok(Some(project)),
            None => self
                .project_of(uri)
                .map(|around| around.map(|around| around.project)),
        };
        let project = match around {
            Ok(Some(project)) => project,
            Ok(None) => {
                let found = self.alone(uri).into_iter().collect();
                return vec![PublishDiagnosticsParams::new(uri.clone(), found, version)];
            }
            // The project file does not read. That is the mistake to tell:
            // the names of the project are not known without it.
            Err(error) => {
                let Some(folder) = file_of(uri).and_then(|path| Some(path.parent()?.to_path_buf()))
                else {
                    return vec![clean(uri, version)];
                };
                let mistake = match error.place() {
                    Some(place) => Mistake {
                        file: place.file.clone(),
                        spot: Spot::Bytes(place.bytes.clone()),
                        message: error.message().to_string(),
                    },
                    None => Mistake {
                        file: folder.join(MANIFEST),
                        spot: Spot::Top,
                        message: error.message().to_string(),
                    },
                };
                return self.shown(&folder, Some(&mistake), uri, version);
            }
        };
        // The check of a project is a build of it with no program made, so
        // the editor and `math run` tell the same mistake.
        let looked = look(&project);
        let stale = self.stale_exports(&project.folder, &looked.exports);
        self.stale.extend(stale);
        self.exports.insert(project.folder.clone(), looked.exports);
        if let Some(made) = &looked.explicit {
            for (file, made) in project.files.iter().zip(&made.files) {
                if let Some(file) = file_uri(&project.folder.join(&file.name)) {
                    self.built(&file, made);
                }
            }
            for (name, made) in &made.exports {
                if let Some(export) = export_uri(&project.folder, name) {
                    self.built(&export, made);
                }
            }
            if let (Some(export), Some(source)) = (&made.export, &project.export)
                && let Some(file) = file_uri(&project.folder.join(FILE))
            {
                self.built(&file, &export_view(source, export));
            }
        }
        let mistake = looked.failed.map(|failed| mistake_of(&project, &failed));
        if let Some(mistake) = &mistake {
            self.broke_in(&project.folder, mistake, uri);
        }
        self.shown(&project.folder, mistake.as_ref(), uri, version)
    }

    /// The first mistake the compiler finds in a file that stands alone.
    /// A file with none gets its explicit code.
    fn alone(&mut self, uri: &Uri) -> Option<Diagnostic> {
        let text = self.docs.get(uri)?.clone();
        let scan = scan(&text, Origin::Program);
        let checked = match scan.error {
            Some(error) => Err(error),
            None => library::with(&text, scan.tokens.clone()).and_then(|program| {
                let checked = check(&program, &World::EDITOR)?;
                Ok((program, checked))
            }),
        };
        let error = match checked {
            Ok((program, checked)) => {
                let made = explicit::write(&text, Origin::Program, &program, &checked.facts);
                self.built(uri, &made);
                return None;
            }
            Err(error) => error,
        };
        let own = error.pos().filter(|pos| pos.origin == Origin::Program);
        let spot = own.map_or(Spot::Top, Spot::At);
        let found = self.diagnostic(&text, &spot, error.message().to_string());
        let problem = Problem {
            file: None,
            line: found.range.start.line,
        };
        self.broke(uri, problem);
        Some(found)
    }

    /// Each open file of the project in `folder` has the problem
    /// `mistake`: a file that has it on a line of its own, any other one in
    /// the file that has it.
    fn broke_in(&mut self, folder: &Path, mistake: &Mistake, changed: &Uri) {
        let text = match self
            .docs
            .iter()
            .find(|(uri, _)| file_of(uri).as_ref() == Some(&mistake.file))
        {
            Some((_, text)) => text.clone(),
            None => read_to_string(&mistake.file).unwrap_or_default(),
        };
        let line = self
            .diagnostic(&text, &mistake.spot, String::new())
            .range
            .start
            .line;
        let open: Vec<(Uri, PathBuf)> = self
            .docs
            .keys()
            .filter_map(|uri| Some((uri.clone(), file_of(uri)?)))
            .filter(|(uri, _)| self.in_check(uri, changed, folder))
            .collect();
        for (uri, path) in open {
            let file = (path != mistake.file)
                .then(|| {
                    mistake
                        .file
                        .file_name()
                        .map(|name| name.to_string_lossy().to_string())
                })
                .flatten();
            self.broke(&uri, Problem { file, line });
        }
    }

    fn in_check(&self, uri: &Uri, changed: &Uri, folder: &Path) -> bool {
        uri == changed
            || (file_of(uri).is_some_and(|path| path.parent() == Some(folder))
                && !self.docs.get(uri).is_some_and(|text| script::source(text)))
    }

    /// The problems of a project in the folder `folder` after a check:
    /// its mistake in the file that has it, open or not, and none in every
    /// other open file of the folder. `changed` is the file whose change
    /// asked for the check, with its version. Its problems come first.
    fn shown(
        &mut self,
        folder: &Path,
        mistake: Option<&Mistake>,
        changed: &Uri,
        version: Option<i32>,
    ) -> Vec<PublishDiagnosticsParams> {
        let target = mistake.and_then(|mistake| file_uri(&mistake.file));
        let found = |uri: &Uri, text: &str| match mistake {
            Some(mistake) if target.as_ref() == Some(uri) => {
                vec![self.diagnostic(text, &mistake.spot, mistake.message.clone())]
            }
            _ => Vec::new(),
        };
        let mut open: Vec<&Uri> = self
            .docs
            .keys()
            .filter(|uri| self.in_check(uri, changed, folder))
            .collect();
        // The order of a map differs from run to run.
        open.sort_by_key(|uri| (*uri != changed, uri.as_str()));
        let mut sent = Vec::with_capacity(open.len() + 1);
        for uri in open {
            let version = version.filter(|_| uri == changed);
            let text = self.docs.get(uri).map_or("", String::as_str);
            sent.push(PublishDiagnosticsParams::new(
                uri.clone(),
                found(uri, text),
                version,
            ));
        }
        // A mistake in a file that is not open, like the project file or
        // a source file of a library.
        let mut marked = Vec::new();
        if let (Some(mistake), Some(target)) = (mistake, &target)
            && !self.docs.contains_key(target)
        {
            // A file that cannot be read still gets the mistake, on its
            // first line.
            let text = read_to_string(&mistake.file).unwrap_or_default();
            let found = found(target, &text);
            sent.push(PublishDiagnosticsParams::new(target.clone(), found, None));
            marked.push(target.clone());
        }
        let before = self.marked.insert(folder.to_path_buf(), marked.clone());
        for uri in before.unwrap_or_default() {
            if !marked.contains(&uri) && !self.docs.contains_key(&uri) {
                sent.push(clean(&uri, None));
            }
        }
        sent
    }

    /// A mistake as the editor shows it in the text of a file, at `spot`.
    fn diagnostic(&self, text: &str, spot: &Spot, message: String) -> Diagnostic {
        let scan = scan(text, Origin::Program);
        let lines = Lines::new(text, self.encoding);
        let bytes = match spot {
            Spot::At(pos) => {
                let start = lines.byte_of(*pos);
                let token = scan
                    .tokens
                    .iter()
                    .find(|token| token.range.start == start && !token.range.is_empty());
                match token {
                    Some(token) => token.range.clone(),
                    // A char the lexer does not know is no token.
                    None => start..start + text[start..].chars().next().map_or(0, char::len_utf8),
                }
            }
            Spot::Bytes(bytes) => bytes.start.min(text.len())..bytes.end.min(text.len()),
            Spot::Top => 0..text.find('\n').unwrap_or(text.len()),
        };
        Diagnostic {
            range: lines.range(&bytes),
            severity: Some(DiagnosticSeverity::ERROR),
            source: Some(NAME.to_string()),
            message,
            ..Diagnostic::default()
        }
    }
}

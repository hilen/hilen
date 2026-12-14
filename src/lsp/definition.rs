//! Where the name under the cursor is defined: in its file, in another
//! source file of its project, in a file of the standard library, or in a
//! library. A library whose project is on disk leads to its source, one
//! that comes as a library file to what it exports.

use std::path::{Component, Path, PathBuf};

use lsp_types::{GotoDefinitionParams, GotoDefinitionResponse, Location, Uri};

use super::{
    Server,
    index::Symbol,
    known::{Home, Known},
    shelf::{Part, books, file_uri, sources},
    text::Lines,
};
use crate::project::{Project, Source};

impl Server {
    pub(super) fn definition(
        &self,
        params: &GotoDefinitionParams,
    ) -> Option<GotoDefinitionResponse> {
        let place = &params.text_document_position_params;
        let (view, symbol) = self.symbol_at(place)?;
        let (home, bytes) = view.known().definition(&symbol)?;
        let location = match home {
            Home::Here => Location::new(place.text_document.uri.clone(), view.lines.range(&bytes)),
            Home::Library(at) => {
                let book = view.shelf.get(at)?;
                let source = match &book.part {
                    Part::Export(library) => {
                        self.in_source(&place.text_document.uri, library, &symbol)
                    }
                    Part::Standard | Part::Source => None,
                };
                match source {
                    Some(location) => location,
                    None => {
                        let lines = Lines::new(&book.text, self.encoding);
                        Location::new(book.uri.clone()?, lines.range(&bytes))
                    }
                }
            }
        };
        Some(GotoDefinitionResponse::Scalar(location))
    }

    /// Where the source of `library` defines `symbol`, when the project of
    /// the file at `uri` uses the library from the folder of its project.
    fn in_source(&self, uri: &Uri, library: &str, symbol: &Symbol) -> Option<Location> {
        let around = self.around(uri)?;
        let (_, source) = around
            .project
            .dependencies
            .iter()
            .find(|(name, _)| name == library)?;
        let Source::Folder(folder) = source else {
            return None;
        };
        let project = Project::read(folder).ok()?;
        let folder = plain(&project.folder);
        let files = project
            .files
            .into_iter()
            .map(|file| {
                let address = file_uri(&folder.join(&file.name));
                (file.text, address)
            })
            .collect();
        let found = sources(files, books());
        let (home, bytes) = Known::new(&found.first()?.index, &found).definition(symbol)?;
        let book = match home {
            Home::Here => found.first()?,
            Home::Library(at) => found.get(at)?,
        };
        let lines = Lines::new(&book.text, self.encoding);
        Some(Location::new(book.uri.clone()?, lines.range(&bytes)))
    }
}

/// The path with each `..` taken out against the folder in front of it, as
/// the project file names the folder of a library, like `app/../geo`. Only
/// the words of the path count, so a link stays a link.
fn plain(path: &Path) -> PathBuf {
    let mut plain = PathBuf::new();
    for part in path.components() {
        match part {
            Component::ParentDir
                if !matches!(
                    plain.components().next_back(),
                    None | Some(Component::ParentDir)
                ) =>
            {
                plain.pop();
            }
            Component::CurDir => {}
            _ => plain.push(part),
        }
    }
    plain
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_folder_of_a_library_has_no_step_up_in_its_path() {
        assert_eq!(plain(Path::new("/w/app/../geo")), Path::new("/w/geo"));
        assert_eq!(plain(Path::new("/w/app/./geo")), Path::new("/w/app/geo"));
        assert_eq!(plain(Path::new("../geo")), Path::new("../geo"));
    }
}

//! The file `export.math` of a library in an editor. Its explicit code is
//! the text the compiler writes from it, and its C the C of that text, each
//! name of the file next to its code.

use std::{collections::HashMap, path::PathBuf};

use lsp_types::Uri;

use super::{Server, file_of};
use crate::{
    c_mode::CCode,
    explicit::Explicit,
    export::{Exports, FILE},
    project::Project,
};

impl Server {
    /// The project whose `export.math` is the file at `uri`, with the text
    /// of each open file as the editor has it.
    pub(super) fn export_of(&self, uri: &Uri) -> Option<Project> {
        let path = file_of(uri)?;
        if path.file_name()? != FILE {
            return None;
        }
        let mut project = Project::find(&path).ok()??;
        if project.folder.join(FILE) != path {
            return None;
        }
        self.open_texts(&mut project);
        Some(project)
    }

    /// The text of each open file of `project`, as the editor has it.
    pub(super) fn open_texts(&self, project: &mut Project) {
        let open: HashMap<PathBuf, &String> = self
            .docs
            .iter()
            .filter_map(|(uri, text)| Some((file_of(uri)?, text)))
            .collect();
        let folder = project.folder.clone();
        for file in &mut project.files {
            if let Some(text) = open.get(&folder.join(&file.name)) {
                file.text.clone_from(text);
            }
        }
        if let Some(text) = open.get(&folder.join(FILE)) {
            project.export = Some((*text).clone());
        }
    }
}

/// The explicit code of `export.math`, whose text is `source`: `export`,
/// the text the compiler writes from it. Its first lines stand for no line
/// of the file.
pub(super) fn export_view(source: &str, export: &str) -> Explicit {
    Explicit {
        signatures: Default::default(),
        text: export.to_string(),
        starts: once_top(pairs(source, export)),
    }
}

/// The lines of the C of `export.math`, whose text is `source`: the C of
/// `export`, the text the compiler writes from it. The code of each name
/// starts at the first C of its text.
pub(super) fn export_c_starts(made: &CCode, source: &str, export: &str) -> Vec<(u32, u32)> {
    let c = made.starts(export);
    let end = made.text.split('\n').count();
    let mut last = 0;
    let pairs = pairs(source, export).into_iter().map(|(line, at)| {
        // 2 pairs on 1 line hold the head of the C first, the code of the
        // line comes with the last one.
        let found = c
            .iter()
            .rfind(|(of, _)| *of == at)
            .or_else(|| c.iter().find(|(of, _)| *of > at))
            .map_or(end, |(_, line)| *line);
        last = last.max(found);
        (line, last)
    });
    let number = |line: usize| u32::try_from(line).unwrap_or(u32::MAX);
    once_top(pairs.collect())
        .into_iter()
        .map(|(source, line)| (number(source), number(line)))
        .collect()
}

/// Where the code of each name of `export.math` starts in `export`.
fn pairs(source: &str, export: &str) -> Vec<(usize, usize)> {
    match Exports::read(source, &PathBuf::from(FILE)) {
        Ok(exports) => exports.lines(source, export),
        Err(_) => Vec::new(),
    }
}

/// The pairs behind a first pair on the first lines of both texts, so the
/// lines in front of the code of the first name stand for no line of the
/// file.
fn once_top(pairs: Vec<(usize, usize)>) -> Vec<(usize, usize)> {
    if pairs.first() == Some(&(0, 0)) {
        return pairs;
    }
    let mut all = vec![(0, 0)];
    all.extend(pairs);
    all
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn each_name_stands_next_to_its_code() {
        let source = "// what geo gives\narea\nTAU\n";
        let export = "area(w: R, h: R) -> R = w * h\n\nTAU = 6.28\n";
        assert_eq!(export_view(source, export).starts, [(0, 0), (1, 0), (2, 2)]);
        assert_eq!(export_view("area\n", export).starts, [(0, 0)]);
    }
}

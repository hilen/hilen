//! The texts only the server has: the files of the standard library, which
//! are inside the binary, and the header of each library a project uses.
//! An editor gets each one under an address of the scheme `math`, like
//! `math:std/heap.math`, and asks the server for its text with the request
//! `workspace/textDocumentContent` of LSP 3.18. So the editor shows the
//! text of the server that runs, and no copy of it that can get old.

use std::{
    borrow::Cow,
    path::{Path, PathBuf},
    str::FromStr,
};

use lsp_types::{ServerCapabilities, ServerInfo, Uri, request::Request as RequestKind};
use serde::{Deserialize, Serialize};
use url::Url;

use super::{Server, shelf::std_text};
use crate::{build::look, library::c_file, project::Project};

pub const SCHEME: &str = "math";
const STD: &str = "std";
const HEADER: &str = "header";
/// The key of the query of a header that holds the folder of its project.
const PROJECT: &str = "project";
const EXTENSION: &str = ".math";

/// The editor asks for the text at an address of the scheme.
pub enum TextDocumentContent {}

impl RequestKind for TextDocumentContent {
    type Params = ContentParams;
    type Result = ContentResult;
    const METHOD: &'static str = "workspace/textDocumentContent";
}

/// The server tells the editor that the text at an address changed, so
/// the editor asks for it again.
pub enum TextDocumentContentRefresh {}

impl RequestKind for TextDocumentContentRefresh {
    type Params = ContentParams;
    type Result = ();
    const METHOD: &'static str = "workspace/textDocumentContent/refresh";
}

#[derive(Debug, Deserialize, Serialize)]
pub struct ContentParams {
    pub uri: Uri,
}

#[derive(Debug, Deserialize, Serialize)]
pub struct ContentResult {
    pub text: String,
}

/// The answer to the first message of the editor, with the capabilities
/// that `lsp-types` has no field for.
#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Started {
    pub capabilities: Capabilities,
    pub server_info: ServerInfo,
}

#[derive(Serialize)]
pub struct Capabilities {
    #[serde(flatten)]
    pub base: ServerCapabilities,
    pub workspace: ContentWorkspace,
}

/// The schemes whose texts the server gives.
#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
pub struct ContentWorkspace {
    pub text_document_content: ContentOptions,
}

#[derive(Serialize)]
pub struct ContentOptions {
    pub schemes: Vec<String>,
}

impl ContentWorkspace {
    pub fn new() -> Self {
        Self {
            text_document_content: ContentOptions {
                schemes: vec![SCHEME.to_string()],
            },
        }
    }
}

/// What an address of the scheme names.
#[derive(Debug, PartialEq, Eq)]
pub enum Named {
    /// A file of the standard library, by its name, like `heap.math`.
    Std(String),
    /// The header of the library `name` of the project in `folder`.
    Header { folder: PathBuf, name: String },
    /// A C file of the standard library, a header or its code, by its
    /// name, like `text.h` or `text.c`.
    C(String),
}

/// The address of the file `name` of the standard library.
pub fn std_uri(name: &str) -> Option<Uri> {
    Uri::from_str(&format!("{SCHEME}:{STD}/{name}")).ok()
}

/// The address of the header of the library `name` that the project in
/// `folder` uses. It stays the same when the library changes.
pub fn header_uri(folder: &Path, name: &str) -> Option<Uri> {
    let mut url = Url::parse(&format!("{SCHEME}:{HEADER}/{name}{EXTENSION}")).ok()?;
    url.query_pairs_mut()
        .append_pair(PROJECT, &folder.to_string_lossy());
    Uri::from_str(url.as_str()).ok()
}

/// What the address names. None for an address of another scheme.
pub fn named(uri: &Uri) -> Option<Named> {
    let url = Url::parse(uri.as_str()).ok()?;
    if url.scheme() != SCHEME {
        return None;
    }
    let path = url.path();
    if let Some(name) = path.strip_prefix(&format!("{STD}/")) {
        if c_file(name).is_some() {
            return Some(Named::C(name.to_string()));
        }
        return Some(Named::Std(name.to_string()));
    }
    let name = path
        .strip_prefix(&format!("{HEADER}/"))?
        .strip_suffix(EXTENSION)?;
    let (_, folder) = url.query_pairs().find(|(key, _)| key == PROJECT)?;
    Some(Named::Header {
        folder: PathBuf::from(folder.as_ref()),
        name: name.to_string(),
    })
}

/// The address is one of the scheme: a text the server has, which no
/// editor can change.
pub fn is_content(uri: &Uri) -> bool {
    Url::parse(uri.as_str()).is_ok_and(|url| url.scheme() == SCHEME)
}

impl Server {
    /// The headers the editor has open with another text than `headers`,
    /// the ones of the project in `folder` as a check read them now.
    pub(super) fn stale_headers(&self, folder: &Path, headers: &[(String, String)]) -> Vec<Uri> {
        headers
            .iter()
            .filter_map(|(name, header)| {
                let uri = header_uri(folder, name)?;
                let shown = self.docs.get(&uri)?;
                (shown != header).then_some(uri)
            })
            .collect()
    }

    /// The text at an address of the scheme. A header comes from the last
    /// check of its project, or from a new look at the project when no
    /// check read it yet, like right after the server started.
    pub(super) fn content(&self, uri: &Uri) -> Result<ContentResult, String> {
        if let Some(text) = self.explicit_text(uri) {
            return Ok(ContentResult { text });
        }
        if let Some(text) = self.c_text(uri) {
            return Ok(ContentResult { text });
        }
        let text = match named(uri) {
            Some(Named::Std(name)) => std_text(&name)
                .ok_or_else(|| format!("the standard library has no file `{name}`"))?
                .to_string(),
            Some(Named::Header { folder, name }) => {
                let headers = match self.headers.get(&folder) {
                    Some(headers) => Cow::Borrowed(headers),
                    None => {
                        let project = Project::find(&folder)
                            .map_err(|error| error.message().to_string())?
                            .ok_or_else(|| format!("{} holds no project", folder.display()))?;
                        Cow::Owned(look(&project).headers)
                    }
                };
                let found = headers.iter().find(|(known, _)| *known == name);
                let (_, header) = found.ok_or_else(|| {
                    format!(
                        "the project in {} uses no library `{name}`",
                        folder.display()
                    )
                })?;
                header.clone()
            }
            Some(Named::C(name)) => match c_file(&name) {
                Some(file) => file.text.to_string(),
                None => return Err(format!("the standard library has no header `{name}`")),
            },
            None => return Err(format!("math has no text at {}", uri.as_str())),
        };
        Ok(ContentResult { text })
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn an_address_tells_what_it_names() {
        let uri = std_uri("heap.math").unwrap();
        assert_eq!(uri.as_str(), "math:std/heap.math");
        assert_eq!(named(&uri), Some(Named::Std("heap.math".to_string())));
        assert!(is_content(&uri));
        let folder = Path::new("/Users/me/my app");
        let uri = header_uri(folder, "geo").unwrap();
        assert_eq!(
            uri.as_str(),
            "math:header/geo.math?project=%2FUsers%2Fme%2Fmy+app"
        );
        assert_eq!(
            named(&uri),
            Some(Named::Header {
                folder: folder.to_path_buf(),
                name: "geo".to_string(),
            })
        );
        let text = std_uri("text.h").unwrap();
        assert_eq!(text.as_str(), "math:std/text.h");
        assert_eq!(named(&text), Some(Named::C("text.h".to_string())));
        let file = Uri::from_str("file:///project/main.math").unwrap();
        assert_eq!(named(&file), None);
        assert!(!is_content(&file));
    }
}

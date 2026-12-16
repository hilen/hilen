use std::{
    cell::RefCell,
    collections::HashMap,
    fs::read,
    path::{Path, PathBuf},
    sync::Arc,
};

use crate::{
    cache::name_of,
    error::Origin,
    lexer::{TokenKind, lex},
};

pub type EmbeddedFile = Result<Arc<[u8]>, String>;

#[derive(Default)]
pub struct Inputs {
    files: RefCell<HashMap<PathBuf, EmbeddedFile>>,
}

impl Inputs {
    pub fn load(&self, source: &Path, name: &str) -> EmbeddedFile {
        let path = source.parent().unwrap_or(Path::new("")).join(name);
        self.files
            .borrow_mut()
            .entry(path)
            .or_insert_with_key(|path| {
                read(path)
                    .map(Arc::from)
                    .map_err(|why| format!("cannot embed {}: {why}", path.display()))
            })
            .clone()
    }

    pub fn key(&self, source: &Path, text: &str) -> String {
        if !text.contains("embed_") {
            return String::new();
        }
        let Ok(tokens) = lex(text, Origin::Program) else {
            return String::new();
        };
        let mut keys = String::new();
        for call in tokens.windows(4) {
            if let TokenKind::Ident(name) = &call[0].kind
                && matches!(name.as_str(), "embed_text" | "embed_bytes")
                && call[1].kind == TokenKind::LeftParen
                && let TokenKind::Text(path) = &call[2].kind
                && call[3].kind == TokenKind::RightParen
            {
                match self.load(source, path) {
                    Ok(bytes) => keys.push_str(&name_of(&[&bytes])),
                    Err(_) => keys.push_str("missing"),
                }
            }
        }
        keys
    }
}

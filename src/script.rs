use std::{
    fs::File,
    io::{BufRead, BufReader},
    path::{Path, PathBuf},
};

use crate::{
    cache::{name_of, root},
    error::Error,
};

const HEADER: &str = "#!/usr/bin/env math";

pub fn source(text: &str) -> bool {
    text.starts_with(HEADER)
        && text
            .lines()
            .next()
            .is_some_and(|line| line.trim_end() == HEADER)
}

pub fn is_script(path: &Path) -> bool {
    if !path.is_file() {
        return false;
    }
    let Ok(file) = File::open(path) else {
        return false;
    };
    let mut reader = BufReader::new(file);
    let mut line = String::new();
    reader
        .fill_buf()
        .is_ok_and(|bytes| bytes.starts_with(HEADER.as_bytes()))
        && reader.read_line(&mut line).is_ok()
        && source(&line)
}

pub fn cache(path: &Path) -> Result<PathBuf, Error> {
    let path = path.canonicalize().map_err(Error::backend)?;
    let key = name_of(&[path.as_os_str().as_encoded_bytes()]);
    let folder = root().ok_or_else(|| Error::new("cannot find the script cache"))?;
    Ok(folder.join("scripts").join(key))
}

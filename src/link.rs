use std::{fs::write, path::Path, process::Command};

use tempfile::tempdir;

use crate::error::Error;

const RUNTIME: &str = include_str!("runtime.c");

pub fn link(object: &[u8], output: &Path) -> Result<(), Error> {
    let dir = tempdir().map_err(Error::backend)?;
    let object_path = dir.path().join("program.o");
    let runtime_path = dir.path().join("runtime.c");
    write(&object_path, object).map_err(Error::backend)?;
    write(&runtime_path, RUNTIME).map_err(Error::backend)?;
    let result = Command::new("cc")
        .arg(&object_path)
        .arg(&runtime_path)
        .arg("-O2")
        .arg("-o")
        .arg(output)
        .output()
        .map_err(|error| Error::new(format!("cannot run `cc`: {error}")))?;
    if result.status.success() {
        Ok(())
    } else {
        Err(Error::new(format!(
            "`cc` could not link the program:\n{}",
            String::from_utf8_lossy(&result.stderr)
        )))
    }
}

//! The small list of C functions. The linker of Apple reads a list of
//! every function of the system for each link, which is about half of its
//! time. The list has the C functions of the system that the standard
//! library names, the power function, and what the C runtime calls. The
//! compiler writes them as a list of its own, in the text form the linker
//! reads. A program that calls any other C function links without it.

use std::{
    fs::read,
    path::{Path, PathBuf},
};

use object::{File, Object, ObjectSymbol};

use super::{RUNTIME, RUNTIME_FLAGS};
use crate::{
    ast::{Body, Program},
    cache::{name_of, store},
    codegen::POW,
    error::Error,
    library::{FILES, standard},
};

/// The library every program on a mac gets the functions of C from.
const SYSTEM: &str = "/usr/lib/libSystem.B.dylib";
/// The ending of a list, a text based stub of a library.
const ENDING: &str = "tbd";

/// The list for a system like `arm64-macos`, in the folder `folder`,
/// written when it is not there yet. `runtime` is the object file of the
/// C runtime. None when the list cannot be made: the link then reads the
/// list of the system.
pub fn small_list(folder: &Path, target: &str, runtime: &Path) -> Option<PathBuf> {
    // Another runtime or another standard library needs other functions,
    // so each gets a list of its own.
    let mut parts = vec![
        RUNTIME.as_bytes(),
        RUNTIME_FLAGS.as_bytes(),
        target.as_bytes(),
    ];
    parts.extend(FILES.iter().map(|file| file.text.as_bytes()));
    let path = folder.join(format!("{}.{ENDING}", name_of(&parts)));
    if path.is_file() {
        return Some(path);
    }
    match needed(runtime)
        .and_then(|names| store(text(target, &names).as_bytes(), &path).map_err(Error::backend))
    {
        Ok(()) => Some(path),
        Err(error) => {
            eprintln!(
                "math: the list of C functions was not written: {}",
                error.message()
            );
            None
        }
    }
}

/// The symbols of the C functions a program can need, sorted.
fn needed(runtime: &Path) -> Result<Vec<String>, Error> {
    let bytes = read(runtime).map_err(Error::backend)?;
    let object = File::parse(bytes.as_slice()).map_err(Error::backend)?;
    let mut names = Vec::new();
    for symbol in object.symbols().filter(ObjectSymbol::is_undefined) {
        names.push(symbol.name().map_err(Error::backend)?.to_string());
    }
    let mut library = Program::default();
    standard(&mut library)?;
    let system = |body: &Body| match body {
        Body::Foreign(foreign) => library
            .imports
            .get(foreign.block)
            .is_some_and(|block| block.library.is_none()),
        Body::Code(_) | Body::Hidden { .. } => false,
    };
    let named = library
        .functions
        .iter()
        .filter(|function| system(&function.body))
        .map(|function| function.name.as_str());
    // The symbol of a C function has a `_` in front of its name on a mac.
    names.extend(named.chain([POW]).map(|name| format!("_{name}")));
    names.sort();
    names.dedup();
    Ok(names)
}

/// The list as the linker reads it.
fn text(target: &str, names: &[String]) -> String {
    format!(
        "--- !tapi-tbd
tbd-version: 4
targets: [ {target} ]
install-name: '{SYSTEM}'
exports:
  - targets: [ {target} ]
    symbols: [ {} ]
...
",
        names.join(", ")
    )
}

#[cfg(test)]
mod tests {
    use tempfile::tempdir;

    use super::{super::runtime_object, *};

    #[test]
    fn the_functions_come_from_the_runtime_and_the_standard_library() {
        let scratch = tempdir().unwrap();
        let runtime = runtime_object(None, scratch.path()).unwrap();
        let names = needed(&runtime).unwrap();
        let has = |wanted: &str| names.iter().any(|name| name == wanted);
        // From the standard library and from the sign `^`.
        assert!(has("_sqrt") && has("_atan2") && has("_pow"), "{names:?}");
        // From the runtime. Its symbol has a `_` in front only on a mac.
        let runtime = |name: &String| name.trim_start_matches('_') == "strtod";
        assert!(names.iter().any(runtime), "{names:?}");
        assert!(names.is_sorted());
    }

    #[test]
    fn the_list_names_the_system_library_and_each_function() {
        let names = ["_pow".to_string(), "_printf".to_string()];
        let text = text("arm64-macos", &names);
        assert!(text.starts_with("--- !tapi-tbd\ntbd-version: 4\n"));
        assert!(text.contains("install-name: '/usr/lib/libSystem.B.dylib'\n"));
        assert!(text.contains("  - targets: [ arm64-macos ]\n    symbols: [ _pow, _printf ]\n"));
        assert!(text.ends_with("...\n"));
    }
}

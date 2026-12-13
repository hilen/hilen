//! The small list of C functions. The linker of Apple reads a list of
//! every function of the system for each link, which is about half of its
//! time. The small list has only the functions of the system that the
//! objects of a link call: each symbol they leave open that none of them
//! defines. The compiler writes them as a list of its own, in the text form
//! the linker reads. A program that calls a C function of another library
//! links without it.

use std::{
    collections::BTreeSet,
    fs::read,
    path::{Path, PathBuf},
};

use object::{File, Object, ObjectSymbol};

use crate::{
    cache::{name_of, store},
    error::Error,
};

/// The library every program on a mac gets the functions of C from.
const SYSTEM: &str = "/usr/lib/libSystem.B.dylib";
/// The ending of a list, a text based stub of a library.
const ENDING: &str = "tbd";

/// The list for a system like `arm64-macos` and the object files
/// `objects`, in the folder `folder`, written when it is not there yet.
/// None when the list cannot be made, like for an object with the code of
/// LTO in it, which is no machine code yet: the link then reads the list
/// of the system.
pub fn small_list(folder: &Path, target: &str, objects: &[PathBuf]) -> Option<PathBuf> {
    let names = match needed(objects) {
        Ok(names) => names,
        Err(error) => {
            eprintln!(
                "math: the list of C functions was not written: {}",
                error.message()
            );
            return None;
        }
    };
    let mut parts = vec![target.as_bytes()];
    parts.extend(names.iter().map(String::as_bytes));
    let path = folder.join(format!("{}.{ENDING}", name_of(&parts)));
    if path.is_file() {
        return Some(path);
    }
    match store(text(target, &names).as_bytes(), &path) {
        Ok(()) => Some(path),
        Err(error) => {
            eprintln!("math: the list of C functions was not written: {error}");
            None
        }
    }
}

/// The symbols the object files leave open and none of them defines,
/// sorted.
fn needed(objects: &[PathBuf]) -> Result<Vec<String>, Error> {
    let mut open = BTreeSet::new();
    let mut defined = BTreeSet::new();
    for path in objects {
        let bytes = read(path).map_err(Error::backend)?;
        let object = File::parse(bytes.as_slice()).map_err(Error::backend)?;
        for symbol in object.symbols() {
            let name = symbol.name().map_err(Error::backend)?.to_string();
            if symbol.is_undefined() {
                open.insert(name);
            } else if symbol.is_global() {
                defined.insert(name);
            }
        }
    }
    Ok(open.difference(&defined).cloned().collect())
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
    use crate::options::Options;

    #[test]
    fn the_functions_are_the_ones_the_objects_call_and_none_defines() {
        let scratch = tempdir().unwrap();
        let runtime = runtime_object(None, scratch.path(), &Options::debug()).unwrap();
        let names = needed(&[runtime]).unwrap();
        // The runtime calls `strtod` of C. Its symbol has a `_` in front
        // only on a mac.
        let named = |wanted: &str| {
            names
                .iter()
                .any(|name| name.trim_start_matches('_') == wanted)
        };
        assert!(named("strtod"), "{names:?}");
        // And it calls its own functions, which it defines.
        assert!(!named("math_rt_fail"), "{names:?}");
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

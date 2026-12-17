//! The small list of C functions. The linker of Apple reads a list of
//! every function of the system for each link, which is about half of its
//! time. The small list has only the functions of the system that the
//! objects of a link call: each symbol they leave open that none of them
//! defines. The compiler writes them as a list of its own, in the text form
//! the linker reads. A program that calls a C function of another library
//! links without it.

#[cfg(not(bootstrap))]
mod native;

use std::path::{Path, PathBuf};

#[cfg(test)]
use std::{collections::BTreeSet, fs::read};
#[cfg(test)]
use object::{File, Object, ObjectSymbol};

#[cfg(not(bootstrap))]
use native::{needed, text};
#[cfg(bootstrap)]
use self::{reference_needed as needed, reference_text as text};
use crate::cache::{name_of, store};
#[cfg(test)]
use crate::error::Error;

#[cfg(test)]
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
                "hl: the list of C functions was not written: {}",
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
            eprintln!("hl: the list of C functions was not written: {error}");
            None
        }
    }
}

#[cfg(test)]
fn reference_needed(objects: &[PathBuf]) -> Result<Vec<String>, Error> {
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

#[cfg(test)]
fn reference_text(target: &str, names: &[String]) -> String {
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
    use std::fs::{read_to_string, write};

    use object::macho::{CPU_TYPE_ARM64, LC_SYMTAB, MH_MAGIC_64, MH_OBJECT, N_ABS, N_EXT, N_STAB, N_UNDF};
    use tempfile::tempdir;

    use super::*;

    fn object_bytes(symbols: &[(&str, u8)]) -> Vec<u8> {
        let mut strings = vec![0];
        let mut entries = Vec::new();
        for &(name, flags) in symbols {
            entries.extend((strings.len() as u32).to_le_bytes());
            entries.push(flags);
            entries.extend([0; 11]);
            strings.extend(name.as_bytes());
            strings.push(0);
        }
        let header = [MH_MAGIC_64, CPU_TYPE_ARM64.0, 0, MH_OBJECT.0, 1, 24, 0, 0];
        let table = [
            LC_SYMTAB.0,
            24,
            56,
            symbols.len() as u32,
            56 + entries.len() as u32,
            strings.len() as u32,
        ];
        let mut bytes: Vec<_> = header.into_iter().chain(table).flat_map(u32::to_le_bytes).collect();
        bytes.extend(entries);
        bytes.extend(strings);
        bytes
    }

    #[test]
    fn the_cached_list_matches_the_symbols_left_open_across_objects() {
        let scratch = tempdir().unwrap();
        let folder = scratch.path();
        let objects = [folder.join("first object.o"), folder.join("second.o")];
        let open = (N_UNDF | N_EXT).0;
        write(&objects[0], object_bytes(&[("_puts", open), ("_own", open), ("_abs", open)])).unwrap();
        write(&objects[1], object_bytes(&[
            ("_own", (N_ABS | N_EXT).0),
            ("_abs", N_ABS.0),
            ("_puts", open),
            ("_debug", N_STAB),
        ])).unwrap();
        let names = reference_needed(&objects).unwrap();
        assert_eq!(names, ["_abs", "_puts"]);
        #[cfg(not(bootstrap))]
        assert_eq!(native::needed(&objects).unwrap(), names);
        for target in ["arm64-macos", "x86_64-macos"] {
            let path = small_list(folder, target, &objects).unwrap();
            assert_eq!(read_to_string(&path).unwrap(), reference_text(target, &names));
            let reversed = [objects[1].clone(), objects[0].clone()];
            assert_eq!(small_list(folder, target, &reversed), Some(path));
        }
    }

    #[test]
    fn an_unreadable_object_leaves_the_system_list_in_use() {
        let scratch = tempdir().unwrap();
        let folder = scratch.path();
        let objects = [folder.join("valid.o"), folder.join("bad.o")];
        write(&objects[0], object_bytes(&[("_puts", N_EXT.0)])).unwrap();
        assert!(small_list(folder, "arm64-macos", &objects).is_none());
        let object = object_bytes(&[]);
        for bytes in [&b"BC\xc0\xde"[..], &object[..31]] {
            write(&objects[1], bytes).unwrap();
            assert!(reference_needed(&objects).is_err());
            assert!(small_list(folder, "arm64-macos", &objects).is_none());
        }
        #[cfg(not(bootstrap))]
        {
            // The object crate treats truncated load commands as an empty symbol table.
            write(&objects[1], &object[..40]).unwrap();
            assert!(small_list(folder, "arm64-macos", &objects).is_none());
        }
        assert_eq!(folder.read_dir().unwrap().count(), 2);
    }

    #[cfg(target_os = "macos")]
    #[test]
    fn the_functions_are_the_ones_the_objects_call_and_none_defines() {
        use super::super::std_objects;
        use crate::options::Options;

        let scratch = tempdir().unwrap();
        let objects = std_objects(None, scratch.path(), &Options::debug()).unwrap();
        let names = needed(&objects).unwrap();
        #[cfg(not(bootstrap))]
        assert_eq!(names, reference_needed(&objects).unwrap());
        assert!(names.iter().any(|name| name == "_strtod"), "{names:?}");
        assert!(!names.iter().any(|name| name == "_hilen_fail"), "{names:?}");
        assert!(names.is_sorted());
    }

    #[test]
    fn the_list_names_the_system_library_and_each_function() {
        let names = ["_pow".to_string(), "_printf".to_string()];
        let text = text("arm64-macos", &names);
        #[cfg(not(bootstrap))]
        assert_eq!(text, reference_text("arm64-macos", &names));
        assert!(text.starts_with("--- !tapi-tbd\ntbd-version: 4\n"));
        assert!(text.contains("install-name: '/usr/lib/libSystem.B.dylib'\n"));
        assert!(text.contains("  - targets: [ arm64-macos ]\n    symbols: [ _pow, _printf ]\n"));
        assert!(text.ends_with("...\n"));
    }
}

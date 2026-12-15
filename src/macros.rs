//! The macros the C of a Math file sees: the ones `std.h` and the headers
//! of C it includes define, as the `cc` of this machine reads them. A name
//! of the C that is one of them would be replaced by the macro.

use std::{
    collections::HashSet,
    fs::{create_dir_all, read_to_string, write},
    io,
    path::Path,
    process::{Command, Stdio},
    sync::LazyLock,
};

use tempfile::tempdir;

use crate::{
    build::COMPILER,
    c_mode::guard_of,
    cache::{name_of, root, store, trim},
    library::{FILES, HEADERS, STD_HEADER, header_of},
    options::C_STANDARD,
};

/// The folder of the cache with the lists of macros.
const FOLDER: &str = "macros";
const ENDING: &str = "txt";
/// How many lists the folder keeps: the ones of the last compilers.
const KEPT: usize = 8;

/// `cc` is asked once for each compiler and the list is kept, like the
/// objects of C, so a build of kept objects needs no `cc`.
static DEFINED: LazyLock<HashSet<String>> = LazyLock::new(|| {
    let name = format!("{}.{ENDING}", name_of(&[COMPILER.as_bytes()]));
    let kept = root().map(|root| root.join(FOLDER).join(name));
    if let Some(text) = kept.as_ref().and_then(|path| read_to_string(path).ok()) {
        return text.lines().map(str::to_string).collect();
    }
    match read() {
        Ok(names) => {
            if let Some(path) = &kept
                && let Err(error) = keep(&names, path)
            {
                eprintln!("math: the macros of C were not kept: {error}");
            }
            names
        }
        Err(error) => {
            eprintln!("math: the macros of C are not known, {error}");
            HashSet::new()
        }
    }
});

/// A header the C of a Math file includes defines a macro named `name`.
pub fn is_macro(name: &str) -> bool {
    DEFINED.contains(name)
}

/// Asks `cc` for every macro of a file that includes `std.h`.
fn read() -> Result<HashSet<String>, String> {
    let folder = tempdir().map_err(|error| format!("no folder for the headers: {error}"))?;
    let written = |error: std::io::Error| format!("cannot write a header: {error}");
    for header in &HEADERS {
        write(folder.path().join(header.name), header.text).map_err(written)?;
    }
    // The writer of the C of the standard library asks for these macros,
    // so its headers are not made yet. A header of a Math file defines no
    // macro but its guard, so the guard alone stands for it.
    for file in &FILES {
        let guard = guard_of(file.name);
        let text = format!("#ifndef {guard}\n#define {guard}\n#endif\n");
        write(folder.path().join(header_of(file.name)), text).map_err(written)?;
    }
    let source = folder.path().join("macros.c");
    write(&source, format!("#include \"{STD_HEADER}\"\n")).map_err(written)?;
    let output = Command::new("cc")
        .args([C_STANDARD, "-dM", "-E", "-iquote"])
        .arg(folder.path())
        .arg(&source)
        .stdin(Stdio::null())
        .output()
        .map_err(|error| format!("cannot run `cc`: {error}"))?;
    if !output.status.success() {
        return Err(format!(
            "`cc` could not read the headers:\n{}",
            String::from_utf8_lossy(&output.stderr)
        ));
    }
    Ok(names(&String::from_utf8_lossy(&output.stdout)))
}

/// Writes the names into the file `path`, 1 on each line.
fn keep(names: &HashSet<String>, path: &Path) -> io::Result<()> {
    let folder = path.parent().unwrap_or(Path::new("."));
    create_dir_all(folder)?;
    let mut sorted: Vec<&str> = names.iter().map(String::as_str).collect();
    sorted.sort_unstable();
    store(sorted.join("\n").as_bytes(), path)?;
    trim(folder, ENDING, KEPT)
}

/// The name of each `#define` of the text.
fn names(text: &str) -> HashSet<String> {
    text.lines()
        .filter_map(|line| line.strip_prefix("#define "))
        .filter_map(|rest| rest.split([' ', '(']).next())
        .filter(|name| !name.is_empty())
        .map(str::to_string)
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_define_names_its_macro() {
        let found = names("#define SIZE_MAX UINTPTR_MAX\n#define isnan(x) x\n#define EMPTY\n");
        let mut found: Vec<&str> = found.iter().map(String::as_str).collect();
        found.sort_unstable();
        assert_eq!(found, ["EMPTY", "SIZE_MAX", "isnan"]);
    }

    #[test]
    fn cc_tells_the_macros_of_the_headers() {
        assert!(is_macro("SIZE_MAX"));
        assert!(is_macro("INT8_MIN"));
        assert!(!is_macro("TAU"));
    }
}

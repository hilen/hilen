//! The headers of the C of the Hilen files of the standard library, 1 for
//! each file, like `text.hl.h` for `text.hl`. A header declares each
//! function the C of its file gives the other C files, and defines each
//! struct its file owns. `std.h` includes them all, so no other C declares
//! one again.

use std::collections::{BTreeSet, HashSet};

use super::{
    OwnHeaders, Part, Writer,
    emit::Out,
    tokens::{Kind, piece, tokens},
};
use crate::{
    cdecl::type_header,
    error::{Error, Origin},
    library::header_of,
    typed::Program,
};

/// The headers, and the names of what they declare.
#[derive(Default)]
pub struct StdHeaders {
    /// The name of each header file, with its text.
    pub files: Vec<(String, String)>,
    structs: HashSet<String>,
    functions: HashSet<String>,
}

impl StdHeaders {
    /// A header defines the struct with the C name `name`.
    pub(super) fn defines(&self, name: &str) -> bool {
        self.structs.contains(name)
    }

    /// A header declares the function with the C name `name`.
    pub(super) fn declares(&self, name: &str) -> bool {
        self.functions.contains(name)
    }

    pub(super) fn struct_names(&self) -> impl Iterator<Item = &str> {
        self.structs.iter().map(String::as_str)
    }
}

/// The int types of C a header can name, which `stdint.h` defines.
const INTS: [&str; 8] = [
    "int8_t", "int16_t", "int32_t", "int64_t", "uint8_t", "uint16_t", "uint32_t", "uint64_t",
];

/// The headers of the Hilen files `parts` of the standard library, whose
/// functions that 1 file calls from another are `across`.
pub fn std_headers(
    program: &Program,
    parts: &[(Origin, String)],
    across: &BTreeSet<usize>,
) -> Result<StdHeaders, Error> {
    let none = StdHeaders::default();
    let own = OwnHeaders::default();
    let part = |origin: Origin| Part {
        origin,
        across,
        entry: false,
        args: false,
        std: &none,
        own: &own,
    };
    let mut writers = Vec::with_capacity(parts.len());
    let mut prototypes = Vec::with_capacity(parts.len());
    for (origin, _) in parts {
        let mut made = Writer::new(program, part(*origin));
        made.write_all()?;
        let given: Vec<usize> = made
            .written
            .iter()
            .map(|(at, _)| *at)
            .filter(|at| program.functions[*at].pos.origin == *origin && made.linked(*at))
            .collect();
        let mut writer = Writer::new(program, part(*origin));
        writer.in_header = true;
        let lines: Vec<String> = given
            .iter()
            .map(|at| format!("{};", writer.prototype(*at)))
            .collect();
        prototypes.push((given, lines));
        writers.push(writer);
    }
    let owner_of = |index: usize, at: usize| {
        let origin = program.structs[index].origin;
        parts
            .iter()
            .position(|(part, _)| *part == origin)
            .unwrap_or(at)
    };
    // A struct a header names that no header of C defines belongs to the
    // header of the file of its definition, which defines it then, with
    // each struct it holds.
    let mut owned: Vec<BTreeSet<usize>> = vec![BTreeSet::new(); parts.len()];
    loop {
        let mut grew = false;
        for (at, writer) in writers.iter().enumerate() {
            let used: Vec<usize> = writer.used.borrow().iter().copied().collect();
            for index in used {
                if !writer.from_std[index] {
                    grew |= owned[owner_of(index, at)].insert(index);
                }
            }
        }
        if !grew {
            break;
        }
        for (writer, owns) in writers.iter().zip(&owned) {
            for &index in owns {
                writer.use_struct(index);
            }
        }
    }
    let mut headers = StdHeaders::default();
    let mut includes: Vec<BTreeSet<usize>> = vec![BTreeSet::new(); parts.len()];
    let mut texts = Vec::with_capacity(parts.len());
    for (at, mut writer) in writers.into_iter().enumerate() {
        let used: Vec<usize> = writer.used.borrow().iter().copied().collect();
        for index in used {
            if writer.from_std[index] {
                continue;
            }
            if owned[at].contains(&index) {
                headers.structs.insert(writer.structs[index].clone());
            } else {
                includes[at].insert(owner_of(index, at));
                writer.from_std[index] = true;
            }
        }
        let (given, lines) = &prototypes[at];
        headers.functions.extend(
            given
                .iter()
                .map(|function| writer.functions[*function].clone()),
        );
        let mut body = Out::default();
        writer.write_types(&mut body);
        if !lines.is_empty() {
            body.gap();
            for line in lines {
                body.line(line);
            }
        }
        texts.push((body.done().0, writer.includes.take()));
    }
    for (at, others) in includes.iter().enumerate() {
        if let Some(other) = others.iter().find(|other| includes[**other].contains(&at)) {
            return Err(Error::new(format!(
                "the headers of {} and {} of the standard library need each other",
                parts[at].1, parts[*other].1
            )));
        }
    }
    for (at, (body, system)) in texts.iter().enumerate() {
        let mut names = BTreeSet::new();
        let words = tokens(body);
        for token in words.iter().filter(|token| token.kind == Kind::Word) {
            if let Some(header) = type_header(piece(body, token)) {
                names.insert(header.to_string());
            }
        }
        let mut names: Vec<String> = names.into_iter().collect();
        names.extend(includes[at].iter().map(|other| header_of(&parts[*other].1)));
        let ints = words.iter().any(|token| INTS.contains(&piece(body, token)));
        let file = &parts[at].1;
        headers
            .files
            .push((header_of(file), header(file, body, ints, system, &names)));
    }
    Ok(headers)
}

/// The text of the header of `file` around `body`. It includes `stdint.h`
/// when `ints` says it names an int type, the headers of C `system` and the
/// headers `names`.
fn header(
    file: &str,
    body: &str,
    ints: bool,
    system: &BTreeSet<String>,
    names: &[String],
) -> String {
    let guard = guard_of(file);
    let mut text = format!("#ifndef {guard}\n#define {guard}\n");
    if ints || !system.is_empty() {
        text.push('\n');
    }
    if ints {
        text.push_str("#include <stdint.h>\n");
    }
    for name in system {
        if name == "hilen_net.h" {
            text.push_str(&format!("#include \"{name}\"\n"));
        } else {
            text.push_str(&format!("#include <{name}>\n"));
        }
    }
    if !names.is_empty() {
        text.push('\n');
        for name in names {
            text.push_str(&format!("#include \"{name}\"\n"));
        }
    }
    let body = body.trim_matches('\n');
    if !body.is_empty() {
        text.push('\n');
        text.push_str(body);
        text.push('\n');
    }
    text.push_str("\n#endif\n");
    text
}

/// The guard of the header of `file`, the only macro the header defines.
pub fn guard_of(file: &str) -> String {
    let stem = file.strip_suffix(".hl").unwrap_or(file);
    format!("HILEN_{}_HILEN_H", stem.to_uppercase())
}

#[cfg(test)]
mod tests {
    use crate::library::{FILES, HEADERS, STD_HEADER, header_of};

    #[test]
    fn std_h_includes_the_header_of_each_hilen_file() {
        let std = HEADERS
            .iter()
            .find(|header| header.name == STD_HEADER)
            .unwrap();
        for file in &FILES {
            let line = format!("#include \"{}\"", header_of(file.name));
            assert!(std.text.contains(&line), "{line} is not in std.h");
        }
    }
}

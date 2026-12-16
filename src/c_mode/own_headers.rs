//! The headers of the C of a build besides the ones of the standard
//! library: 1 for each library the code uses, like `gm/gm.h`, and 1 for
//! the project, named like it, like `app.h`. The header of a library
//! defines its structs that the C names and declares its functions that
//! the C calls. The header of the project defines each struct that 2 C
//! files name and declares each function that 1 Hilen file calls from
//! another. A C file includes the ones it uses and defines and declares
//! nothing of them itself.

use std::collections::{BTreeMap, BTreeSet, HashMap};

use super::{Part, StdHeaders, Writer, emit::Out};
use crate::{
    error::{Error, Origin, Unit},
    library::{STD_FOLDER, STD_HEADER},
    typed::{Program, Type},
};

/// The headers, and the names of what each one gives.
#[derive(Default)]
pub struct OwnHeaders {
    /// The path of each header below the folder of the C, with its text.
    pub files: Vec<(String, String)>,
    /// The header that defines each struct, by its C name.
    structs: HashMap<String, usize>,
    /// The header that declares each function, by its C name.
    functions: HashMap<String, usize>,
}

impl OwnHeaders {
    /// A header defines the struct with the C name `name`.
    pub(super) fn defines(&self, name: &str) -> bool {
        self.structs.contains_key(name)
    }

    /// A header declares the function with the C name `name`.
    pub(super) fn declares(&self, name: &str) -> bool {
        self.functions.contains_key(name)
    }

    /// The path of the header that defines the struct or declares the
    /// function with the C name `name`.
    pub(super) fn giving(&self, name: &str) -> Option<&str> {
        let at = self
            .structs
            .get(name)
            .or_else(|| self.functions.get(name))?;
        Some(self.files[*at].0.as_str())
    }
}

/// Whose header a thing goes into. The headers of libraries come first, a
/// library header never needs the one of the project.
#[derive(Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
enum Owner {
    Library(usize),
    Project,
}

/// What 1 header holds, by places in the program.
#[derive(Default)]
struct Plan {
    structs: BTreeSet<usize>,
    functions: BTreeSet<usize>,
}

/// The headers of the build of the Hilen files `parts`, whose functions
/// that 1 file calls from another are `across`. `project` is the name of
/// the project and `libraries` the name of each library by its place.
pub fn own_headers(
    program: &Program,
    parts: &[(Origin, String)],
    across: &BTreeSet<usize>,
    std: &StdHeaders,
    (project, libraries): (&str, &[String]),
) -> Result<OwnHeaders, Error> {
    let none = OwnHeaders::default();
    let Some(&(first, _)) = parts.first() else {
        return Ok(none);
    };
    let part = |origin: Origin| Part {
        origin,
        across,
        entry: false,
        args: false,
        std,
        own: &none,
    };
    // The C files that name each struct, and the functions of libraries
    // the code calls.
    let mut named_in: HashMap<usize, BTreeSet<usize>> = HashMap::new();
    let mut called = BTreeSet::new();
    for (at, (origin, _)) in parts.iter().enumerate() {
        let mut writer = Writer::new(program, part(*origin));
        writer.write_all()?;
        for index in writer.used.borrow().iter() {
            if !writer.from_std[*index] {
                named_in.entry(*index).or_default().insert(at);
            }
        }
        for at in writer.externs.borrow().iter() {
            if !std.declares(&writer.functions[*at]) {
                called.insert(*at);
            }
        }
    }
    for (index, item) in program.structs.iter().enumerate() {
        let file = item
            .written
            .and_then(|(pos, _)| parts.iter().position(|(origin, _)| *origin == pos.origin));
        if let Some(at) = file
            && item.of.is_empty()
        {
            named_in.entry(index).or_default().insert(at);
        }
    }
    let mut plans: BTreeMap<Owner, Plan> = BTreeMap::new();
    for at in &called {
        let owner = match program.functions[*at].pos.origin.unit() {
            Unit::Library(library) => Owner::Library(library),
            Unit::Own | Unit::Std => Owner::Project,
        };
        plans.entry(owner).or_default().functions.insert(*at);
    }
    for at in across {
        plans
            .entry(Owner::Project)
            .or_default()
            .functions
            .insert(*at);
    }
    for (index, files) in &named_in {
        let owner = owner_of(program, *index);
        if matches!(owner, Owner::Library(_)) || files.len() > 1 {
            plans.entry(owner).or_default().structs.insert(*index);
        }
    }
    let mut headers = OwnHeaders::default();
    for (owner, plan) in plans {
        let path = match owner {
            Owner::Library(at) => {
                let name = libraries.get(at).map_or("library", String::as_str);
                format!("{name}/{name}.h")
            }
            Owner::Project => format!("{project}.h"),
        };
        let mut writer = Writer::new(
            program,
            Part {
                origin: first,
                across,
                entry: false,
                args: false,
                std,
                own: &headers,
            },
        );
        writer.in_header = true;
        let lines: Vec<String> = plan
            .functions
            .iter()
            .map(|at| format!("{};", writer.prototype(*at)))
            .collect();
        for index in &plan.structs {
            writer.use_struct(*index);
        }
        let mut body = Out::default();
        writer.write_types(&mut body);
        if !lines.is_empty() {
            body.gap();
            for line in &lines {
                body.line(line);
            }
        }
        let used: Vec<usize> = writer.used.borrow().iter().copied().collect();
        let defined: Vec<String> = used
            .iter()
            .filter(|index| !writer.from_std[**index])
            .map(|index| writer.structs[*index].clone())
            .collect();
        let mut includes: BTreeSet<String> = used
            .iter()
            .filter_map(|index| headers.giving(&writer.structs[*index]))
            .map(|path| format!("\"{path}\""))
            .collect();
        includes.extend(
            writer
                .includes
                .take()
                .iter()
                .map(|name| format!("<{name}>")),
        );
        let declared: Vec<String> = plan
            .functions
            .iter()
            .map(|at| writer.functions[*at].clone())
            .collect();
        drop(writer);
        let at = headers.files.len();
        headers
            .structs
            .extend(defined.into_iter().map(|name| (name, at)));
        headers
            .functions
            .extend(declared.into_iter().map(|name| (name, at)));
        let text = header(
            &guard_of(&path),
            &includes,
            body.done().0.trim_matches('\n'),
        );
        headers.files.push((path, text));
    }
    Ok(headers)
}

/// The header that defines the struct at `index`: the one of its library
/// or of the project. A copy of a template of the standard library goes
/// with the first struct of a library it holds, else into the header of
/// the project.
fn owner_of(program: &Program, index: usize) -> Owner {
    let item = &program.structs[index];
    match item.unit {
        Unit::Library(at) => Owner::Library(at),
        Unit::Own => Owner::Project,
        Unit::Std => item
            .of
            .iter()
            .find_map(|ty| match ty {
                Type::Struct(inner) => match owner_of(program, *inner) {
                    Owner::Library(at) => Some(Owner::Library(at)),
                    Owner::Project => None,
                },
                _ => None,
            })
            .unwrap_or(Owner::Project),
    }
}

/// The guard of the header at `path`, like `HILEN_PROJECT_APP_H` for
/// `app.h`. No guard of the standard library has `PROJECT` in it.
fn guard_of(path: &str) -> String {
    let stem = path
        .rsplit('/')
        .next()
        .unwrap_or(path)
        .trim_end_matches(".h");
    let letters: String = stem
        .chars()
        .map(|letter| {
            if letter.is_ascii_alphanumeric() {
                letter.to_ascii_uppercase()
            } else {
                '_'
            }
        })
        .collect();
    format!("HILEN_PROJECT_{letters}_H")
}

/// The text of a header with the guard `guard` around `body`. It includes
/// `std.h` and the headers `includes`, each in its `""` or `<>`.
fn header(guard: &str, includes: &BTreeSet<String>, body: &str) -> String {
    let mut text = format!("#ifndef {guard}\n#define {guard}\n\n");
    text.push_str(&format!("#include \"{STD_FOLDER}/{STD_HEADER}\"\n"));
    for name in includes.iter().filter(|name| name.starts_with('<')) {
        text.push_str(&format!("#include {name}\n"));
    }
    for name in includes.iter().filter(|name| name.starts_with('"')) {
        text.push_str(&format!("#include {name}\n"));
    }
    if !body.is_empty() {
        text.push('\n');
        text.push_str(body);
        text.push('\n');
    }
    text.push_str("\n#endif\n");
    text
}

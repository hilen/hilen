//! The names of the C. A name of the source stays as it is where C lets
//! it, and gets a number behind it where C or another name has it already.
//! No name has a `_` at an end or 2 of them in a row.

use std::{
    collections::{HashMap, HashSet},
    rc::Rc,
    sync::LazyLock,
};

use crate::{
    error::{Error, Pos},
    header_names::names_of,
    library::{HEADERS, MEMORY_HEADER},
    macros::is_macro,
};

/// The words C keeps for itself. A name of the source that is one of them
/// gets a number behind it.
const KEYWORDS: &[&str] = &[
    "auto",
    "break",
    "case",
    "char",
    "const",
    "continue",
    "default",
    "do",
    "double",
    "else",
    "enum",
    "extern",
    "float",
    "for",
    "goto",
    "if",
    "inline",
    "int",
    "long",
    "register",
    "restrict",
    "return",
    "short",
    "signed",
    "sizeof",
    "static",
    "struct",
    "switch",
    "typedef",
    "union",
    "unsigned",
    "void",
    "volatile",
    "while",
    "bool",
    "true",
    "false",
    "NULL",
    "nullptr",
    "constexpr",
    "typeof",
    "typeof_unqual",
    "static_assert",
    "alignas",
    "alignof",
    "thread_local",
];

/// Names of the C library that a C compiler knows with no header. A
/// function of that name would meet the one of C, so it gets a number
/// behind it. A local or a field can have such a name: it hides only a
/// function the C of the file does not call.
const LIBRARY: &[&str] = &[
    "main", "abs", "free", "malloc", "calloc", "realloc", "exit", "printf", "puts", "strlen",
    "memcpy", "memset", "memcmp", "time", "clock", "random", "index", "remove", "rename", "read",
    "write", "signal",
];

#[derive(Clone, Default)]
pub(super) struct Names {
    taken: HashSet<String>,
    /// The names the headers of C the C can include give it.
    headers: Rc<HeaderSets>,
}

/// The names of the headers of C, see `header_names`.
#[derive(Default)]
struct HeaderSets {
    macros: HashSet<String>,
    declared: HashSet<String>,
}

impl Names {
    /// No name taken yet, and the names of the headers of C `headers`
    /// kept from the ones of the C.
    pub(super) fn with_headers<'h>(headers: impl IntoIterator<Item = &'h str>) -> Self {
        let mut sets = HeaderSets::default();
        for header in headers {
            let names = names_of(header);
            sets.macros.extend(names.macros.iter().cloned());
            sets.declared.extend(names.declared.iter().cloned());
        }
        Self {
            taken: HashSet::new(),
            headers: Rc::new(sets),
        }
    }

    /// No name taken yet, with the names of the headers of these names,
    /// for the fields of a struct.
    pub(super) fn apart(&self) -> Self {
        Self {
            taken: HashSet::new(),
            headers: Rc::clone(&self.headers),
        }
    }

    /// Keeps a name that something has already, like a C function.
    pub(super) fn keep(&mut self, name: &str) {
        self.taken.insert(name.to_string());
    }

    /// A new name from `base`, free of every name taken so far.
    pub(super) fn fresh(&mut self, base: &str) -> String {
        let (name, owned) = cleaned(base);
        let owned =
            owned || self.headers.declared.contains(&name) || self.headers.macros.contains(&name);
        self.free(name, owned)
    }

    /// A new name of a local or a field from `base`, which only C keywords
    /// and macros keep from it.
    pub(super) fn local(&mut self, base: &str) -> String {
        let (name, owned) = cleaned_local(base);
        let owned = owned || self.headers.macros.contains(&name);
        self.free(name, owned)
    }

    /// Frees a name that nothing has any more.
    pub(super) fn give_up(&mut self, name: &str) {
        self.taken.remove(name);
    }

    /// `base`, or else `base` with the first number from 2 on that no name
    /// has. A name C has, `owned`, always gets a number.
    fn free(&mut self, base: String, owned: bool) -> String {
        let mut number = if owned { 2 } else { 1 };
        loop {
            let name = match number {
                1 => base.clone(),
                _ => format!("{base}_{number}"),
            };
            if self.taken.insert(name.clone()) {
                return name;
            }
            number += 1;
        }
    }

    /// The name of the symbol `base` with no number behind it, for a
    /// function that another unit names the same way.
    pub(super) fn fixed(&mut self, base: &str) -> String {
        let name = linked_name(base).unwrap_or_else(|| clean(base));
        self.taken.insert(name.clone());
        name
    }
}

/// The starts of the symbols of Hilen functions, which no name of the C of
/// std or of a program has. A `_` or a `.` follows the start.
const SYMBOL_STARTS: [&str; 4] = ["hilen_fn", "hilen_op", "hilen_static", "hilen_test"];

/// The start of the symbol of a Hilen function and the rest behind it.
fn symbol_parts(symbol: &str) -> Option<(&str, &str)> {
    SYMBOL_STARTS.iter().find_map(|start| {
        let rest = symbol.strip_prefix(start)?.strip_prefix(['_', '.'])?;
        (!rest.is_empty()).then_some((*start, rest))
    })
}

/// The C name of the symbol of a function that links with another unit:
/// its start and its parts, with a `_` between each 2. 2 symbols can get 1
/// name this way, `clash` refuses such a build. None for a symbol of no
/// Hilen function.
fn linked_name(symbol: &str) -> Option<String> {
    let (start, rest) = symbol_parts(symbol)?;
    Some(format!("{start}_{}", joined(rest)))
}

/// Refuses a build in which 2 symbols of functions that link get 1 C name.
/// Each symbol comes with the place of its function, None for one that a
/// library file gives.
pub(super) fn clash<'a>(
    symbols: impl IntoIterator<Item = (&'a str, Option<Pos>)>,
) -> Result<(), Error> {
    let mut named: HashMap<String, (&str, Option<Pos>)> = HashMap::new();
    for (symbol, pos) in symbols {
        let Some(name) = linked_name(symbol) else {
            continue;
        };
        let Some((first, first_pos)) = named.get(&name) else {
            named.insert(name, (symbol, pos));
            continue;
        };
        if *first == symbol {
            continue;
        }
        let shown = |symbol: &'a str| symbol_parts(symbol).map_or(symbol, |(_, rest)| rest);
        let message = format!(
            "`{}` and `{}` get the same C name `{name}`, so one of them needs another name",
            shown(first),
            shown(symbol)
        );
        return Err(match pos.or(*first_pos) {
            Some(pos) => Error::at(pos, message),
            None => Error::new(message),
        });
    }
    Ok(())
}

/// The names a header declares outside a struct: a function, a type, a
/// type of a function, a variable.
fn declared_names(text: &str) -> Vec<String> {
    let word = |text: &str| {
        let text = text.trim_end_matches(|c: char| !(c.is_alphanumeric() || c == '_'));
        let start = text
            .rfind(|c: char| !(c.is_alphanumeric() || c == '_'))
            .map_or(0, |at| at + 1);
        text[start..].to_string()
    };
    let methods: HashSet<_> = text
        .lines()
        .filter_map(|line| line.split_once("Class##")?.1.split_once('(').map(|p| p.0))
        .collect();
    let mut names = Vec::new();
    let mut comment = false;
    for line in text.lines() {
        if comment || line.starts_with("/*") {
            comment = !line.contains("*/");
            continue;
        }
        if line.starts_with("HILEN_") {
            if let Some((_, args)) = line.split_once('(')
                && let Some((class, _)) = args.split_once(',')
            {
                names.extend(methods.iter().map(|method| format!("{class}{method}")));
            }
            continue;
        }
        if line.is_empty() || line.starts_with([' ', '#']) {
            continue;
        }
        let name = match (line.find("(*"), line.find('(')) {
            (Some(at), _) => word(&line[..at + line[at..].find(')').unwrap_or(0)]),
            (None, Some(at)) => word(&line[..at]),
            (None, None) => word(line),
        };
        if !name.is_empty() && name != "struct" {
            names.push(name);
        }
    }
    names
}

fn is_std(name: &str) -> bool {
    static NAMES: LazyLock<HashSet<String>> = LazyLock::new(|| {
        HEADERS
            .iter()
            .chain([&MEMORY_HEADER])
            .flat_map(|header| declared_names(header.text))
            .collect()
    });
    NAMES.contains(name)
        || name.starts_with("HILEN_PROJECT_") && name.ends_with("_H")
        || name.starts_with("HILEN_") && name.ends_with("_HILEN_H")
}

/// A name C takes, with a `_2` behind a name that C, its library or the
/// standard library could have.
pub(super) fn clean(text: &str) -> String {
    match cleaned(text) {
        (name, true) => format!("{name}_2"),
        (name, false) => name,
    }
}

/// The name C takes for `text`, and whether a word of C, a name of the C
/// library or a name of the standard library could be that name.
fn cleaned(text: &str) -> (String, bool) {
    let (name, owned) = cleaned_local(text);
    let owned = owned || LIBRARY.contains(&name.as_str());
    (name, owned)
}

/// `cleaned` for a local or a field, which can have the name of a function
/// of the C library. A macro of the same name, like `SIZE_MAX`, would
/// replace it.
fn cleaned_local(text: &str) -> (String, bool) {
    let mut name = joined(text);
    if name.is_empty() {
        name.push_str("value");
    }
    if name.starts_with(|first: char| first.is_ascii_digit()) {
        name.insert(0, 'n');
    }
    let owned = KEYWORDS.contains(&name.as_str()) || is_std(&name) || is_macro(&name);
    (name, owned)
}

/// `text` with each run of characters that are no letter or digit made 1
/// `_`, and none at its ends.
fn joined(text: &str) -> String {
    let mut name = String::with_capacity(text.len());
    for letter in text.chars() {
        if letter.is_alphanumeric() {
            name.push(letter);
        } else if !name.is_empty() && !name.ends_with('_') {
            name.push('_');
        }
    }
    if name.ends_with('_') {
        name.pop();
    }
    name
}

/// `text` in capitals, with a `_` where a capital follows a small letter
/// or a digit, like `IP_ADDRESS` for `IpAddress`.
pub(super) fn capitals(text: &str) -> String {
    let mut name = String::with_capacity(text.len() + 4);
    let mut after_small = false;
    for letter in text.chars() {
        if letter.is_ascii_uppercase() && after_small {
            name.push('_');
        }
        after_small = letter.is_ascii_lowercase() || letter.is_ascii_digit();
        name.push(letter.to_ascii_uppercase());
    }
    name
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{
        build::c_view::c_of_text,
        cdecl::{std_enums, std_structs},
    };

    #[test]
    fn method_names_keep_only_their_own_type_parameters() {
        let source = r"Cell { data: T }
Cell {
    get = data
    set T { self.data = a }
    other<U>(value: U) = value
}
main {
    cell = Cell { data: 5 }
    cell.set(6)
    print(cell.other(7))
    print(cell.other(true))
    print(cell.get)
}";
        let Ok(made) = c_of_text(source, "cell.hl") else {
            panic!("cell.hl has no C");
        };
        for name in [
            "Cell_I64_get(",
            "Cell_I64_set(",
            "Cell_I64_other_I64(",
            "Cell_I64_other_Bool(",
        ] {
            assert!(made.text.contains(name), "{}", made.text);
        }
    }

    #[test]
    fn a_linked_name_joins_the_parts_of_its_symbol() {
        assert_eq!(
            linked_name("hilen_fn_gm.hello").unwrap(),
            "hilen_fn_gm_hello"
        );
        assert_eq!(
            linked_name("hilen_op_Text.add.Text").unwrap(),
            "hilen_op_Text_add_Text"
        );
        assert_eq!(
            linked_name("hilen_fn_Array..I64.count").unwrap(),
            "hilen_fn_Array_I64_count"
        );
        assert_eq!(linked_name("hilen_test.pick").unwrap(), "hilen_test_pick");
        assert_eq!(linked_name("hilen_fn_a._b_").unwrap(), "hilen_fn_a_b");
        assert_eq!(linked_name("hilen_fnord"), None);
        assert_eq!(linked_name("free"), None);
    }

    // The failure this guards: `b_c` of the library `a` and `c` of the
    // library `a_b` get 1 C name, and a program that uses both does not
    // link.
    #[test]
    fn symbols_with_1_c_name_are_refused() {
        let refused = clash([("hilen_fn_a.b_c", None), ("hilen_fn_a_b.c", None)]).unwrap_err();
        assert_eq!(
            refused.message(),
            "`a.b_c` and `a_b.c` get the same C name `hilen_fn_a_b_c`, so one of them needs another name"
        );
        // A symbol named twice is 1 function, like one a library file
        // gives and its export names.
        let once = [
            ("hilen_fn_gm.hello", None),
            ("hilen_fn_gm.hello", None),
            ("hilen_fn_gm.hi", None),
        ];
        assert!(clash(once).is_ok());
    }

    // The failure this guards: a function of a program with the name of
    // one of the standard library, which C would see as 1 function.
    #[test]
    fn every_name_of_the_standard_library_is_kept_from_a_program() {
        let headers = HEADERS.iter().chain([&MEMORY_HEADER]);
        let names: Vec<String> = headers
            .flat_map(|header| declared_names(header.text))
            .collect();
        assert!(names.len() > 100, "{names:?}");
        for name in &names {
            assert_eq!(joined(name), *name, "{name}");
            let numbered = name
                .rsplit_once('_')
                .is_some_and(|(_, end)| end.bytes().all(|byte| byte.is_ascii_digit()));
            assert!(!numbered, "{name}");
            assert_eq!(symbol_parts(name), None, "{name}");
            // A struct name, and an enum of C with its constants, is kept
            // in `name_structs`, the C of a program uses the one of the
            // header.
            if std_structs().chain(std_enums()).any(|known| known == name) {
                continue;
            }
            assert_ne!(clean(name), *name, "a program can name something `{name}`");
        }
    }

    #[test]
    fn a_name_of_the_source_stays_where_c_lets_it() {
        assert_eq!(clean("Point.length"), "Point_length");
        assert_eq!(clean("square..F64"), "square_F64");
        assert_eq!(clean("int"), "int_2");
        assert_eq!(clean("län"), "län");
        let mut names = Names::default();
        assert_eq!(names.fresh("x"), "x");
        assert_eq!(names.fresh("x"), "x_2");
        assert_eq!(names.fresh("x"), "x_3");
        assert_eq!(names.local("case"), "case_2");
        assert_eq!(names.local("case"), "case_3");
        assert_eq!(names.local("round"), "round");
        assert_eq!(names.fresh("round"), "round_2");
        for name in [
            "Text_shout",
            "Array_I64",
            "Heap_F64",
            "Weak_I64",
            "Dictionary_I64",
            "float_F64",
            "int64_I64",
            "uint8_F64",
            "hilen_score",
            "HILEN_SCORE",
        ] {
            assert_eq!(names.fresh(name), name);
        }
        assert_eq!(names.fresh("int64_mul"), "int64_mul_2");
        assert_eq!(names.fresh("double_hash"), "double_hash_2");
        assert_eq!(names.fresh("SIZE_MAX"), "SIZE_MAX_2");
        assert_eq!(names.local("HILEN_PROJECT_APP_H"), "HILEN_PROJECT_APP_H_2");
        assert_eq!(names.fresh("y0"), "y0");
        assert_eq!(names.fresh("_a__b_"), "a_b");
        let mut hilen = Names::with_headers(["math.h"]);
        assert_eq!(hilen.local("NAN"), "NAN_2");
        assert_eq!(hilen.local("hypot"), "hypot");
        assert_eq!(hilen.fresh("hypot"), "hypot_2");
        assert_eq!(hilen.fresh("sqrtf"), "sqrtf_2");
        assert_eq!(hilen.apart().local("NAN"), "NAN_2");
    }

    #[test]
    fn a_constant_of_an_enum_is_in_capitals() {
        assert_eq!(capitals("Season"), "SEASON");
        assert_eq!(capitals("IpAddress"), "IP_ADDRESS");
        assert_eq!(capitals("V4"), "V4");
        assert_eq!(capitals("Pair_F64"), "PAIR_F64");
        assert_eq!(capitals("v4Only"), "V4_ONLY");
    }
}

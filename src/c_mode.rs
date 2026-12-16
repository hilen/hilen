//! C mode: a program as C, made from the typed program, which `cc` builds.
//! Each Hilen file is 1 C file. Each allocation, free, copy and check is a
//! line of its own here: a call into the C of the standard library, which
//! `std.h` declares, or the C of what is done in place. A function of
//! another Hilen file of the program is declared, its own C file has its
//! code.

mod body;
mod callbacks;
mod calls;
mod constants;
mod declared;
mod each;
mod emit;
mod headers;
mod helpers;
mod import_c;
mod leaves;
mod lists;
mod map;
mod moves;
mod names;
mod numbers;
mod once;
mod own_headers;
mod ownership;
mod parens;
mod places;
mod print;
mod prototypes;
mod pure;
mod quoted;
mod switch;
mod tables;
mod texts;
mod threads;
mod tokens;
mod types;
mod value;
mod views;
mod zeros;

use std::{
    cell::RefCell,
    collections::{BTreeSet, HashMap, HashSet, VecDeque},
    mem::take,
    rc::Rc,
};

use self::{
    calls::STDLIB_H,
    constants::Defined,
    emit::{Node, Out},
    helpers::Helpers,
    names::Names,
    numbers::MATH_H,
    prototypes::{Prototype, inserted, trimmed},
};
pub use self::{
    headers::{StdHeaders, guard_of, std_headers},
    map::Region,
    own_headers::{OwnHeaders, own_headers},
};
use crate::{
    error::{Error, Origin, Pos, Unit},
    library::{STD_FOLDER, STD_HEADER},
    link::CLinks,
    typed::{Function, Program, Type},
};

/// The C name of the `main` of Hilen. `main` is the one of C.
const MAIN_NAME: &str = "hilen_main";
/// The C function behind `args`. Only a program that calls it needs the
/// `main` of C to keep its arguments.
const ARGS: &str = "hilen_args";
const COMMAND: &str = "hilen_command_name";

/// The C of 1 Hilen file, with the lines of the source each part of it
/// stands for, see `starts`.
pub struct CCode {
    pub text: String,
    /// Each line of the C that stands for a line of the source: the line
    /// of the source from 1 and the line of the C from 0.
    pub marks: Vec<(usize, usize)>,
    /// The lines of the C, from 0, that hilen writes on its own inside the
    /// code of the source, like the locals at the top of a function.
    pub apart: Vec<usize>,
    /// The code of the source in the C, in the order of the C.
    pub regions: Vec<Region>,
    /// The functions of the other Hilen files that this C calls.
    pub across: BTreeSet<usize>,
    /// The C libraries its `import C` functions are in, and whether it
    /// calls `args`.
    pub links: CLinks,
    /// The C holds a function. One with only types and constants gives an
    /// object with nothing in it.
    pub code: bool,
    /// The headers of the project and of its libraries, by their paths
    /// next to the C, for a C that stands alone, like the one an editor
    /// shows.
    pub headers: Vec<(String, String)>,
}

/// Which Hilen file a C file is of, and what it holds besides its code.
#[derive(Clone, Copy)]
pub struct Part<'a> {
    pub origin: Origin,
    /// The functions some Hilen file calls from another one. They keep the
    /// same name in every C file and are no `static` ones.
    pub across: &'a BTreeSet<usize>,
    /// The C file holds the `main` of a build of the tests.
    pub entry: bool,
    /// Another Hilen file of the program or a library it links calls
    /// `args`.
    pub args: bool,
    /// What the headers of the standard library declare, which the C
    /// declares no more.
    pub std: &'a StdHeaders,
    /// What the headers of the project and of its libraries give, see
    /// `own_headers`.
    pub own: &'a OwnHeaders,
}

/// The C of the Hilen file `part` names. The functions of that file come
/// first, in their order.
pub fn write(program: &Program, part: Part) -> Result<CCode, Error> {
    let mut writer = Writer::new(program, part);
    writer.write_all()?;
    Ok(writer.finish())
}

/// `Writer::linked` of a C file whose program is `program` and whose
/// functions that Hilen files call from each other are `across`.
fn links(program: &Program, across: &BTreeSet<usize>, at: usize) -> bool {
    let function = &program.functions[at];
    function.ready || (program.main.is_none() && function.shared) || across.contains(&at)
}

/// The symbols of the functions of the unit that another unit links, once
/// no 2 functions of the link get 1 C name. `others` are the symbols the
/// library files of the link give.
pub fn linked_symbols(
    program: &Program,
    across: &BTreeSet<usize>,
    others: &[String],
) -> Result<Vec<String>, Error> {
    let mut own = Vec::new();
    let mut symbols = Vec::new();
    for (at, function) in program.functions.iter().enumerate() {
        if function.foreign.is_some() || program.main == Some(at) || !links(program, across, at) {
            continue;
        }
        if function.ready {
            symbols.push((function.symbol.as_str(), None));
        } else {
            symbols.push((function.symbol.as_str(), Some(function.pos)));
            own.push(function.symbol.clone());
        }
    }
    symbols.extend(others.iter().map(|symbol| (symbol.as_str(), None)));
    names::clash(symbols)?;
    Ok(own)
}

pub(super) struct Writer<'a> {
    program: &'a Program,
    origin: Origin,
    across: &'a BTreeSet<usize>,
    /// The C file holds the `main` of a build of the tests.
    entry: bool,
    /// Code outside this C file calls `args`.
    args: bool,
    std: &'a StdHeaders,
    own: &'a OwnHeaders,
    /// The text is a header of the standard library, which checks no size
    /// of a struct another header defines.
    in_header: bool,
    /// Every name of the C outside a function.
    names: Names,
    /// The C name of each struct.
    structs: Vec<String>,
    /// Each struct a header of the standard library defines, which the C
    /// of a program uses and writes no struct of its own for.
    from_std: Vec<bool>,
    /// The C names of the fields of each struct, of its cases for an enum.
    fields: Vec<Vec<String>>,
    /// The constant of C of each case of each enum, none for a struct.
    cases: Vec<Vec<String>>,
    /// The enum of C each enum has for its cases, empty for a struct. An
    /// enum whose cases hold no values is that enum itself.
    case_types: Vec<String>,
    /// The C name of the live mark of each struct with a `drop`.
    live: Vec<String>,
    /// The structs the C names, which it defines.
    used: RefCell<BTreeSet<usize>>,
    /// The C name of each function.
    functions: Vec<String>,
    /// The functions to write, in the order they were asked for.
    queue: VecDeque<usize>,
    queued: Vec<bool>,
    /// The code of each function that is written, by its place.
    written: Vec<(usize, Vec<Node>)>,
    /// The C functions and the tables the code needs besides the functions
    /// of the program.
    helpers: Helpers,
    signatures: Vec<callbacks::Signature>,
    callables: RefCell<HashMap<usize, String>>,
    /// The C functions of `import C` blocks the code calls.
    foreign: RefCell<BTreeSet<usize>>,
    /// The functions whose body is `import C` that the code calls, each
    /// by a call of its C function in place of a C function of its own.
    direct: RefCell<BTreeSet<usize>>,
    /// The headers of C the code needs besides the ones of its C
    /// functions, like `math.h` for `pow`.
    includes: RefCell<BTreeSet<String>>,
    /// The functions of another unit the code calls, which the C declares.
    externs: RefCell<BTreeSet<usize>>,
    /// The functions of the other Hilen files of the program the code
    /// calls, which the C declares too.
    called_across: RefCell<BTreeSet<usize>>,
    /// The C name of each constant of the file, by its place in
    /// `Program::constants`.
    constant_names: HashMap<usize, String>,
    /// Whether the C defines each constant a use asked for.
    decided: HashMap<usize, bool>,
    /// The constants the C defines, in the order they were asked for.
    defined: Vec<Defined>,
    /// The place of the constant whose definition is being written.
    defining: Option<Pos>,
    /// The C names of the pure functions, see `pure`.
    pure: Rc<HashSet<String>>,
}

impl<'a> Writer<'a> {
    fn new(program: &'a Program, part: Part<'a>) -> Self {
        let mut headers: BTreeSet<&str> = [MATH_H, STDLIB_H].into();
        for function in &program.functions {
            if let Some(foreign) = &function.foreign {
                headers.extend(foreign.headers.iter().map(String::as_str));
            }
        }
        for handle in &program.handles {
            headers.extend(handle.headers.iter().map(String::as_str));
        }
        let mut names = Names::with_headers(headers);
        names.keep("pow");
        // A C function keeps the name C knows it by, and a function of
        // another unit the name the C of that unit gives it.
        for function in &program.functions {
            if function.foreign.is_some() {
                names.keep(&function.symbol);
            }
        }
        if let Some(frees) = program
            .functions
            .iter()
            .filter_map(|function| function.foreign.as_ref())
            .find_map(|foreign| foreign.frees.as_ref())
        {
            names.keep(frees);
        }
        let mut writer = Self {
            program,
            origin: part.origin,
            across: part.across,
            entry: part.entry,
            args: part.args,
            std: part.std,
            own: part.own,
            in_header: false,
            names,
            structs: Vec::new(),
            from_std: Vec::new(),
            cases: Vec::new(),
            case_types: Vec::new(),
            fields: Vec::new(),
            live: Vec::new(),
            used: RefCell::new(BTreeSet::new()),
            functions: Vec::new(),
            queue: VecDeque::new(),
            queued: vec![false; program.functions.len()],
            written: Vec::new(),
            helpers: Helpers::default(),
            signatures: callbacks::signatures(program),
            callables: RefCell::new(HashMap::new()),
            foreign: RefCell::new(BTreeSet::new()),
            direct: RefCell::new(BTreeSet::new()),
            includes: RefCell::new(BTreeSet::new()),
            externs: RefCell::new(BTreeSet::new()),
            called_across: RefCell::new(BTreeSet::new()),
            constant_names: HashMap::new(),
            decided: HashMap::new(),
            defined: Vec::new(),
            defining: None,
            pure: Rc::default(),
        };
        writer.name_functions();
        let pure = pure::pure_functions(program);
        writer.pure = Rc::new(
            pure.iter()
                .zip(&writer.functions)
                .filter(|(pure, _)| **pure)
                .map(|(_, name)| name.clone())
                .collect(),
        );
        writer.name_structs();
        writer.name_constants();
        writer
    }

    /// The C name of each function: its symbol, with each character C has no
    /// name for made a `_`. The symbol of a function that links with
    /// another unit stays the same in both, so it gets no number behind it.
    fn name_functions(&mut self) {
        let program = self.program;
        for (at, function) in program.functions.iter().enumerate() {
            if function.foreign.is_some() {
                self.functions.push(function.symbol.clone());
                continue;
            }
            if program.main == Some(at) {
                self.names.keep(MAIN_NAME);
                self.functions.push(MAIN_NAME.to_string());
                continue;
            }
            if self.linked(at) {
                let name = self.names.fixed(&function.symbol);
                self.functions.push(name);
                continue;
            }
            self.functions.push(String::new());
        }
        for (at, function) in program.functions.iter().enumerate() {
            if self.functions[at].is_empty() {
                self.functions[at] = self.names.fresh(&c_base(function));
            }
        }
    }

    /// Writes every function the C needs: the ones of the own code, then
    /// each one they call, and the ones the helpers call.
    fn write_all(&mut self) -> Result<(), Error> {
        let program = self.program;
        // An export shows the head of each function whose code only the
        // library file holds.
        let export = matches!(self.origin, Origin::Export(_));
        for (at, function) in program.functions.iter().enumerate() {
            if function.pos.origin == self.origin
                && !function.on_use
                && (!function.ready || export)
                && self.direct_target(at).is_none()
                && !self.local_hook(at)
            {
                self.ask(at);
            }
        }
        if let Some(main) = program.main.filter(|main| self.mine(*main)) {
            self.ask(main);
        }
        if self.entry
            && let Some(tests) = &program.tests
        {
            for test in tests {
                self.ask(test.function);
            }
        }
        loop {
            while let Some(at) = self.queue.pop_front() {
                let nodes = self.function(at)?;
                self.written.push((at, nodes));
            }
            if !self.write_helpers()? {
                break;
            }
        }
        Ok(())
    }

    /// Asks for the function at `at`, which the C then writes. A C
    /// function and one in another unit are only declared.
    pub(super) fn ask(&mut self, at: usize) {
        let function = &self.program.functions[at];
        if function.foreign.is_some() {
            self.foreign.borrow_mut().insert(at);
            return;
        }
        if function.ready || (function.body.is_none() && function.import_c.is_none()) {
            self.externs.borrow_mut().insert(at);
            return;
        }
        // The C file of its own Hilen file has its code.
        let unit = function.pos.origin.unit();
        if !function.on_use && unit == self.origin.unit() && function.pos.origin != self.origin {
            self.called_across.borrow_mut().insert(at);
            return;
        }
        if !self.queued[at] {
            self.queued[at] = true;
            self.queue.push_back(at);
        }
    }

    /// The function at `at` links with another C file: a library gives
    /// it, this library gives it to the programs that use it, or another
    /// Hilen file of the program calls it.
    pub(super) fn linked(&self, at: usize) -> bool {
        links(self.program, self.across, at)
    }

    /// The function at `at` is of the Hilen file of this C.
    fn mine(&self, at: usize) -> bool {
        self.program.functions[at].pos.origin == self.origin
    }

    /// The function of the program whose symbol is `symbol`.
    pub(super) fn by_symbol(&self, symbol: &str) -> Option<usize> {
        self.program
            .functions
            .iter()
            .position(|function| function.symbol == symbol)
    }

    pub(super) fn function_at(&self, at: usize) -> &'a Function {
        &self.program.functions[at]
    }

    /// The text of the C and its pairs of lines.
    fn finish(mut self) -> CCode {
        let mut out = Out::default();
        // The C of the standard library stands next to its headers.
        if matches!(self.origin, Origin::Library(_)) {
            out.line(&format!("#include \"{STD_HEADER}\""));
        } else {
            out.line(&format!("#include \"{STD_FOLDER}/{STD_HEADER}\""));
        }
        let has_code = !self.written.is_empty();
        let (mut regions, declared) = self.write_type_groups(&mut out);
        let (prototypes, heads) = self.write_declarations(&mut out, &declared);
        regions.extend(heads);
        let own_includes = self.own_headers_of_c();
        let (own, other): (Vec<_>, Vec<_>) = take(&mut self.written)
            .into_iter()
            .filter(|(at, _)| self.function_at(*at).method_of.is_none())
            .partition(|(at, _)| self.program.functions[*at].pos.origin == self.origin);
        let mut items: Vec<Item> = own
            .into_iter()
            .map(|(at, nodes)| Item::Function(at, nodes))
            .chain(take(&mut self.defined).into_iter().map(Item::Constant))
            .collect();
        items.sort_by_key(|item| {
            let (pos, at) = match item {
                Item::Function(at, _) => (self.program.functions[*at].pos, *at),
                Item::Constant(defined) => (self.program.constants[defined.index].pos, 0),
            };
            (pos.line, pos.column, at)
        });
        let mut code = HashMap::new();
        regions.extend(self.write_own(items, &mut out, &mut code));
        for (at, nodes) in &other {
            out.gap();
            code.insert(*at, out.at());
            out.nodes(nodes, 0);
        }
        let links = self.links();
        let keeps_args = self.args || links.args;
        if let Some(main) = self.program.main.filter(|main| self.mine(*main)) {
            out.gap();
            if keeps_args {
                out.line("int main(int argc, char **argv) {");
                out.line("    hilen_keep_args(argc, argv, 0);");
            } else {
                out.line("int main() {");
            }
            if self.function_at(main).result == Type::Unit {
                out.line(&format!("    {}();", self.functions[main]));
                out.line("    return 0;");
            } else {
                out.line(&format!("    return {}();", self.functions[main]));
            }
            out.line("}");
        }
        if self.entry {
            self.write_tests_entry(keeps_args, &mut out);
        }
        let (text, mut marks, mut apart) = out.done();
        let prototypes: Vec<Prototype> = prototypes
            .into_iter()
            .map(|(at, line)| Prototype {
                line,
                name: self.functions[at].clone(),
                code: code.get(&at).copied(),
            })
            .collect();
        let text = trimmed(&text, &prototypes, (&mut marks, &mut apart), &mut regions);
        let includes: Vec<String> = self
            .headers_of_c()
            .iter()
            .map(|header| format!("#include <{header}>"))
            .chain(
                own_includes
                    .iter()
                    .map(|header| format!("#include \"{header}\"")),
            )
            .collect();
        let text = inserted(&text, &includes, (&mut marks, &mut apart), &mut regions);
        CCode {
            text,
            marks,
            apart,
            regions,
            across: take(self.called_across.get_mut()),
            links,
            code: has_code,
            headers: Vec::new(),
        }
    }

    fn function_region(&self, at: usize, first: usize, end: usize) -> Region {
        let function = self.function_at(at);
        let last = function
            .body
            .as_ref()
            .and_then(|body| body.lines.as_ref())
            .and_then(|lines| lines.end)
            .unwrap_or(function.pos.line);
        Region {
            first: function.pos.line,
            last,
            lines: first..end,
        }
    }

    /// Writes the functions and the constants of the file in the order
    /// of the source, and gives where each one is. `code` gets the line
    /// each function starts on.
    fn write_own(
        &self,
        items: Vec<Item>,
        out: &mut Out,
        code: &mut HashMap<usize, usize>,
    ) -> Vec<Region> {
        let mut regions = Vec::with_capacity(items.len());
        let mut constant_above = None;
        for item in items {
            match item {
                Item::Function(at, nodes) => {
                    out.gap();
                    let first = out.at();
                    code.insert(at, first);
                    out.nodes(&nodes, 0);
                    regions.push(self.function_region(at, first, out.at()));
                    constant_above = None;
                }
                Item::Constant(defined) => {
                    let constant = &self.program.constants[defined.index];
                    // Constants on lines one after another stand so in the
                    // C too.
                    if constant_above.is_none_or(|last: usize| constant.pos.line > last + 1) {
                        out.gap();
                    }
                    let first = out.at();
                    out.marked(&defined.definition(), constant.pos.line);
                    regions.push(Region {
                        first: constant.pos.line,
                        last: constant.last_line,
                        lines: first..out.at(),
                    });
                    constant_above = Some(constant.last_line);
                }
            }
        }
        regions
    }

    /// The `main` of a build of the tests. With no argument it lists the
    /// names of the tests, 1 on each line. With the number of a test it
    /// runs that test.
    fn write_tests_entry(&self, keeps_args: bool, out: &mut Out) {
        let Some(tests) = &self.program.tests else {
            return;
        };
        let names: String = tests
            .iter()
            .map(|test| format!("{}\n", test.name))
            .collect();
        out.gap();
        out.line("int main(int argc, char **argv) {");
        if keeps_args {
            out.line("    hilen_keep_args(argc, argv, 1);");
        }
        out.line(&format!(
            "    int64_t picked = hilen_pick_test({}, argc, argv);",
            tests.len()
        ));
        out.line("    if (picked == -1) {");
        out.line(&format!(
            "        hilen_print_c({});",
            places::c_string(&names)
        ));
        out.line("        return 0;");
        out.line("    }");
        out.line("    switch (picked) {");
        for (number, test) in tests.iter().enumerate() {
            out.line(&format!(
                "    case {number}: {}(); break;",
                self.functions[test.function]
            ));
        }
        out.line("    }");
        out.line("    return 0;");
        out.line("}");
    }

    /// The headers of C this C includes: the ones of the C functions it
    /// calls and of the handles it names, and the ones its code needs.
    fn headers_of_c(&self) -> BTreeSet<String> {
        let mut headers = self.includes.borrow().clone();
        for at in self.foreign.borrow().iter() {
            if let Some(foreign) = &self.program.functions[*at].foreign {
                headers.extend(foreign.headers.iter().cloned());
            }
        }
        headers
    }

    /// The headers of the project and of its libraries this C includes:
    /// the ones that define a struct it names or declare a function it
    /// calls or defines.
    fn own_headers_of_c(&self) -> BTreeSet<String> {
        let structs = self.used.borrow();
        let names = structs.iter().map(|index| self.structs[*index].as_str());
        let calls = self.externs.borrow();
        let across = self.called_across.borrow();
        let functions = calls
            .iter()
            .chain(across.iter())
            .chain(self.written.iter().map(|(at, _)| at))
            .map(|at| self.functions[*at].as_str());
        names
            .chain(functions)
            .filter_map(|name| self.own.giving(name))
            .map(str::to_string)
            .collect()
    }

    /// The C type of the handle at `at`, whose headers the C includes.
    pub(super) fn handle_type(&self, at: usize) -> String {
        let handle = &self.program.handles[at];
        self.includes
            .borrow_mut()
            .extend(handle.headers.iter().cloned());
        handle.c_type.clone()
    }

    /// The C includes the header `name` of C.
    pub(super) fn include(&self, name: &str) {
        self.includes.borrow_mut().insert(name.to_string());
    }

    /// What a link needs for the C functions this C calls: the C
    /// libraries they are in, whether one is a function of the system
    /// that the standard library does not name, and whether the code
    /// calls `args`.
    fn links(&self) -> CLinks {
        let mut links = CLinks::default();
        for at in self.foreign.borrow().iter() {
            let function = &self.program.functions[*at];
            let Some(foreign) = &function.foreign else {
                continue;
            };
            match &foreign.library {
                Some(library) if !links.libraries.contains(library) => {
                    links.libraries.push(library.clone());
                }
                Some(_) => {}
                None => links.unlisted |= function.pos.origin.unit() != Unit::Std,
            }
        }
        let args = |at: usize| {
            matches!(
                self.program.functions[at].import_c.as_deref(),
                Some(ARGS | COMMAND)
            )
        };
        links.args = self.externs.borrow().iter().any(|at| args(*at))
            || self.direct.borrow().iter().any(|at| args(*at))
            || (0..self.queued.len()).any(|at| self.queued[at] && args(at));
        links
    }
}

/// The name of a function of this C alone, its symbol with no prefix. The
/// prefix keeps a function from meeting one of the C library at link
/// time, which a `static` function of C never does.
/// A function or a constant of the Hilen file, which its C writes in the
/// order of the source.
enum Item {
    Function(usize, Vec<Node>),
    Constant(Defined),
}

/// The C name of a function before another name can take it: the name a
/// function written in place is given to, or else its function and its
/// line, like `main_line_9`. Any other function has its own name.
fn c_base(function: &Function) -> String {
    if let Some(label) = &function.label {
        return label.clone();
    }
    match function.symbol.rsplit_once(".fn") {
        Some((outer, count))
            if !count.is_empty() && count.bytes().all(|digit| digit.is_ascii_digit()) =>
        {
            format!("{}_line_{}", own_name(outer), function.pos.line)
        }
        _ => own_name(&function.symbol).to_string(),
    }
}

fn own_name(symbol: &str) -> &str {
    ["hilen_fn_", "hilen_static_", "hilen_op_", "hilen_test."]
        .iter()
        .find_map(|prefix| symbol.strip_prefix(prefix))
        .unwrap_or(symbol)
}

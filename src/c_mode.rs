//! C mode: a program as C, made from the typed program, which `cc` builds.
//! Each Math file is 1 C file. Each allocation, free, copy and check is a
//! line of its own here: a call into the C of the standard library, which
//! `std.h` declares, or the C of what is done in place. A function of
//! another Math file of the program is declared, its own C file has its
//! code.

mod body;
mod calls;
mod emit;
mod helpers;
mod import_c;
mod lists;
mod names;
mod numbers;
mod places;
mod print;
mod texts;
mod types;
mod value;

use std::{
    cell::RefCell,
    collections::{BTreeSet, HashMap, VecDeque},
    mem::take,
};

use self::{
    emit::{Node, Out},
    helpers::Helpers,
    names::Names,
};
use crate::{
    error::{Error, Origin, Unit},
    explicit::starts,
    library::STD_HEADER,
    link::CLinks,
    typed::{Function, Program},
};

/// The C of 1 Math file, with where the code of the lines of the source
/// starts in it, like `Explicit::starts`.
pub struct CCode {
    pub text: String,
    pub starts: Vec<(usize, usize)>,
    /// The functions of the other Math files that this C calls.
    pub across: BTreeSet<usize>,
    /// The C libraries its `import C` functions are in.
    pub links: CLinks,
}

/// Which Math file a C file is of, and what it holds besides its code.
#[derive(Clone, Copy)]
pub struct Part<'a> {
    pub origin: Origin,
    /// The name of the Math file.
    pub file: &'a str,
    /// The functions some Math file calls from another one. They keep the
    /// same name in every C file and are no `static` ones.
    pub across: &'a BTreeSet<usize>,
    /// The C file holds the `main` of a build of the tests.
    pub entry: bool,
}

/// The C of the Math file `part` names. The functions of that file come
/// first, in their order.
pub fn write(program: &Program, part: Part) -> Result<CCode, Error> {
    let mut writer = Writer::new(program, part);
    writer.write_all()?;
    Ok(writer.finish(part.file))
}

pub(super) struct Writer<'a> {
    program: &'a Program,
    origin: Origin,
    across: &'a BTreeSet<usize>,
    /// The C file holds the `main` of a build of the tests.
    entry: bool,
    /// Every name of the C outside a function.
    names: Names,
    /// The C name of each struct.
    structs: Vec<String>,
    /// Each struct a header of the standard library defines, which the C
    /// of a program uses and writes no struct of its own for.
    from_std: Vec<bool>,
    /// The C names of the fields of each struct, of its cases for an enum.
    fields: Vec<Vec<String>>,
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
    /// The type of a function value of each function type, by its place in
    /// `Program::callables`.
    callables: RefCell<HashMap<usize, String>>,
    /// The struct a changing method that gives a value gives back, its
    /// `self` and the value, by the place of the method.
    pairs: RefCell<HashMap<usize, String>>,
    /// The C functions of `import C` blocks the code calls, and the ones
    /// that free their texts.
    foreign: RefCell<BTreeSet<usize>>,
    frees: RefCell<BTreeSet<String>>,
    /// The functions of another unit the code calls, which the C declares.
    externs: RefCell<BTreeSet<usize>>,
    /// The functions of the other Math files of the program the code
    /// calls, which the C declares too.
    called_across: RefCell<BTreeSet<usize>>,
    /// The code calls `pow` of the C library.
    power: RefCell<bool>,
}

impl<'a> Writer<'a> {
    fn new(program: &'a Program, part: Part<'a>) -> Self {
        let mut names = Names::default();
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
            names,
            structs: Vec::new(),
            from_std: Vec::new(),
            fields: Vec::new(),
            live: Vec::new(),
            used: RefCell::new(BTreeSet::new()),
            functions: Vec::new(),
            queue: VecDeque::new(),
            queued: vec![false; program.functions.len()],
            written: Vec::new(),
            helpers: Helpers::default(),
            callables: RefCell::new(HashMap::new()),
            pairs: RefCell::new(HashMap::new()),
            foreign: RefCell::new(BTreeSet::new()),
            frees: RefCell::new(BTreeSet::new()),
            externs: RefCell::new(BTreeSet::new()),
            called_across: RefCell::new(BTreeSet::new()),
            power: RefCell::new(false),
        };
        writer.name_functions();
        writer.name_structs();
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
                self.functions.push(self.names.fresh("math_main"));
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
                self.functions[at] = self.names.fresh(own_name(&function.symbol));
            }
        }
    }

    /// Writes every function the C needs: the ones of the own code, then
    /// each one they call, and the ones the helpers call.
    fn write_all(&mut self) -> Result<(), Error> {
        let program = self.program;
        for (at, function) in program.functions.iter().enumerate() {
            if function.pos.origin == self.origin && !function.ready && !function.on_use {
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
        // The C file of its own Math file has its code.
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
    /// Math file of the program calls it.
    pub(super) fn linked(&self, at: usize) -> bool {
        let function = &self.program.functions[at];
        function.ready
            || (self.program.main.is_none() && function.shared)
            || self.across.contains(&at)
    }

    /// The function at `at` is of the Math file of this C.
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
    fn finish(mut self, file: &str) -> CCode {
        let mut out = Out::default();
        out.line(&format!(
            "// The C of {file}, which math builds into the program."
        ));
        out.line(&format!("#include \"{STD_HEADER}\""));
        self.write_types(&mut out);
        self.write_declarations(&mut out);
        let (own, other): (Vec<_>, Vec<_>) = take(&mut self.written)
            .into_iter()
            .partition(|(at, _)| self.program.functions[*at].pos.origin == self.origin);
        let mut own = own;
        own.sort_by_key(|(at, _)| {
            let pos = self.program.functions[*at].pos;
            (pos.line, pos.column, *at)
        });
        for (_, nodes) in &own {
            out.gap();
            out.nodes(nodes, 0);
        }
        for (_, nodes) in &other {
            out.gap();
            out.nodes(nodes, 0);
        }
        self.write_helper_code(&mut out);
        if let Some(main) = self.program.main.filter(|main| self.mine(*main)) {
            out.gap();
            out.line("int main(int argc, char **argv) {");
            out.line("    math_keep_args(argc, argv, 0);");
            out.line(&format!("    {}();", self.functions[main]));
            out.line("    return 0;");
            out.line("}");
        }
        if self.entry {
            self.write_tests_entry(&mut out);
        }
        let links = self.links();
        let (text, marks) = out.done();
        CCode {
            text,
            starts: starts(&marks),
            across: take(self.called_across.get_mut()),
            links,
        }
    }

    /// The `main` of a build of the tests. With no argument it lists the
    /// names of the tests, 1 on each line. With the number of a test it
    /// runs that test.
    fn write_tests_entry(&self, out: &mut Out) {
        let Some(tests) = &self.program.tests else {
            return;
        };
        let names: String = tests
            .iter()
            .map(|test| format!("{}\n", test.name))
            .collect();
        out.gap();
        out.line("int main(int argc, char **argv) {");
        out.line("    // The first argument is the number of the test, no argument of it.");
        out.line("    math_keep_args(argc, argv, 1);");
        out.line(&format!(
            "    int64_t picked = math_test_pick({}, argc, argv);",
            tests.len()
        ));
        out.line("    if (picked == -1) {");
        out.line(&format!(
            "        math_print_c({});",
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

    /// What a link needs for the C functions this C calls: the C
    /// libraries they are in, and whether one is a function of the system
    /// that the standard library does not name.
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
        links
    }
}

/// The name of a function of this C alone, its symbol with no prefix. The
/// prefix keeps a function from meeting one of the C library at link
/// time, which a `static` function of C never does.
fn own_name(symbol: &str) -> &str {
    ["math_fn_", "math_static_", "math_op_", "math_test."]
        .iter()
        .find_map(|prefix| symbol.strip_prefix(prefix))
        .unwrap_or(symbol)
}

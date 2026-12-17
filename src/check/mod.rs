//! Finds every name of a program and the type of every value, and refuses
//! a program with a mistake. What it gives is the program as the code
//! generator needs it.

mod blocks;
mod body;
mod branch;
mod builder;
mod call;
mod captures;
mod compound;
mod dependencies;
mod cases;
mod expect;
mod expr;
mod facts;
mod foreign;
mod functions;
mod guard;
mod heads;
mod heap;
mod invoke;
mod known;
mod leave;
mod lines;
mod lists;
mod loans;
mod logic;
mod methods;
mod names;
mod numbers;
mod overload;
mod ownership;
mod parents;
mod patterns;
mod places;
mod projection;
mod reflect;
mod rounds;
mod slices;
#[cfg(not(bootstrap))]
pub(crate) mod slots;
mod start;
mod statics;
mod strict;
mod structs;
mod tasks;
mod template;
mod texts;
mod threads;
mod typing;
mod unrolled;
mod unwrap;
mod wrap;
mod written;

use std::{
    cell::RefCell,
    collections::{HashMap, HashSet},
};

use self::{
    builder::Made,
    facts::Gathered,
    names::{Names, Taken},
    template::{Callee, CopyOf, Generics, Named, Owner, StructTemplate, Template},
};
pub use self::{
    facts::{Dropped, Facts, Wrap, Written},
    names::{Tests, Used, World},
    strict::left_out,
};
use crate::{
    ast::binding::FieldDetails,
    ast::{self, ANY, BOOL, BinaryOp, Body, HEAP, Overload, TEXT, TypeName, VOID, WEAK},
    error::{Error, Pos, Unit},
    meta::Known,
    names::{capital_case, is_capital_case, is_small_case, small_case},
    number,
    typed::{self, Function, Handle, Program, Struct, Type},
};

pub const PRINT: &str = "print";
/// `print` to stderr.
pub const EPRINT: &str = "eprint";
/// Stops the build with a text, like `refuse("JSON has no form for a function")`.
pub const REFUSE: &str = "refuse";

/// What an operator does with the value left of it.
#[derive(Clone, Copy, PartialEq, Eq, Hash)]
enum Operator {
    /// The minus in front of a value, which has no value left of it.
    Negate,
    /// An operator with a value of this type right of it.
    Binary(BinaryOp, Type),
    /// `==`, `<` or `+=` with a value of this type right of it, or `[ ]`
    /// or `[ ]=` with an index of this type.
    Overload(Overload, Type),
}

/// What a call has to know of a function.
struct Signature<'a> {
    name: &'a str,
    /// The type of a method: a struct, or a number type for an operator with
    /// a number left of it.
    owner: Option<Type>,
    /// Where a method first changes its struct, if it does. No mark in
    /// the source says it, the checker reads it from the body.
    changes: Option<Pos>,
    /// Without the `self` of a method.
    params: Vec<Type>,
    /// The parameters, by their places in `params`, that the function
    /// takes from the caller, and `RECEIVER` for the `self` of a method that
    /// takes its value. Any other one is lent to it, and the caller
    /// keeps its value. No mark in the source says it, the checker reads it
    /// from the body.
    takes: Vec<usize>,
    mutates: Vec<usize>,
    projection: Option<projection::Projection>,
    /// What a call gives. No word of the source has to say it, so it is
    /// `Type::Unknown` until the checker has read it from the body.
    result: Type,
    /// The type behind a `->`, which the body has to give then.
    written: Option<Type>,
    /// What makes the function a copy of a template. None for a function
    /// that is no template.
    copy: Option<CopyOf>,
    /// The function is a `test` block, which no code can call.
    test: bool,
    /// The value the body gives when the checker knows it. A call whose
    /// values the checker knows gives this value with no call.
    known: Option<Known>,
    /// The C function a body of `{ import C }` calls.
    import_c: Option<String>,
}

/// The place in `Signature::takes` of the `self` of a method.
const RECEIVER: usize = usize::MAX;

/// A name outside every function with its value.
struct Constant<'a> {
    source: &'a ast::Constant,
    /// The constant as a function with no parameters, the form a value is
    /// checked in.
    signature: Signature<'a>,
}

/// Everything the body of a function can name.
struct Tables<'a> {
    #[cfg(not(bootstrap))]
    compound: RefCell<compound::Index>,
    world: &'a World<'a>,
    /// The structs that are no templates, then the copies of the template
    /// structs.
    structs: Vec<Struct>,
    declared_constants: usize,
    field_details: HashMap<Pos, (&'a FieldDetails, Option<usize>)>,
    /// Each struct as a message names it. A copy has the type of its `T`
    /// there, like `Pair<F64>`, where its name is the `Pair` a value prints
    /// with.
    labels: Vec<String>,
    /// The template struct and the type of its `T` that each struct is a
    /// copy of. None for a struct that is no template.
    copied: Vec<Option<(usize, Type)>>,
    struct_names: Names<'a, Named>,
    struct_templates: Vec<StructTemplate<'a>>,
    /// The copy of each template struct for a type of its `T`.
    struct_copies: compound::Copies,
    atomic_types: Vec<(Type, Pos)>,
    /// The functions that are no methods, then the methods, then the
    /// tests, then the copies of the templates.
    signatures: Vec<Signature<'a>>,
    /// The source of each function of `signatures`.
    sources: Vec<&'a ast::Function>,
    /// The functions that are no methods, by their names: one of
    /// `signatures`, or a template.
    functions: Names<'a, Callee>,
    /// The `test` blocks, by their places in `signatures`.
    tests: Vec<usize>,
    /// The methods that are no templates, by their types and names.
    methods: HashMap<(Owner, &'a str), usize>,
    /// The method an operator calls, by the type left of the operator.
    operators: HashMap<(Type, Operator), usize>,
    /// The functions and the methods that are templates. None of them is
    /// in `signatures`, each use with a new type of `T` puts a copy there.
    templates: Vec<Template<'a>>,
    method_templates: HashMap<(Owner, &'a str), usize>,
    /// The `static` functions of each struct and template struct, by their
    /// names.
    statics: HashMap<(Owner, &'a str), Callee>,
    /// The templates that say what an operator does.
    operator_templates: Vec<usize>,
    /// The copy of each template for a type of its `T` and a set of
    /// values of reflection.
    function_copies: compound::Copies,
    /// Each set of values of reflection a copy of a template takes. The
    /// first one is the set with none.
    known_sets: RefCell<Vec<Vec<Known>>>,
    /// In the order of the source. The value of a constant sees only the
    /// ones in front of it, so none is defined through itself.
    constants: Vec<Constant<'a>>,
    constant_names: Names<'a, usize>,
    /// The element type of each array type, by the place `Type::Array`
    /// names. A body makes new ones while the tables are shared, so they
    /// are in a cell.
    arrays: RefCell<Vec<Type>>,
    /// The key type and the value type of each dictionary type.
    dicts: RefCell<Vec<(Type, Type)>>,
    /// What each function type takes and gives, by the place
    /// `Type::Function` names.
    callables: RefCell<Vec<(Vec<Type>, Type)>>,
    /// The types of each key of a copy of a template with more than 1 type
    /// name, by the place `Type::Args` names.
    args: RefCell<Vec<Vec<Type>>>,
    /// The type of the value of each heap type, by the place `Type::Heap`
    /// and `Type::Weak` name.
    heaps: RefCell<Vec<Type>>,
    handles: Vec<Handle>,
    imports: &'a [ast::Import],
    /// The places of the values the source writes with `&` in front.
    written_lent: HashSet<Pos>,
    /// The builder of each struct or case that has one.
    builders: HashMap<Made, usize>,
    /// What each builder makes, by the place of the builder.
    built: HashMap<usize, Made>,
}

/// Checks the code of a build. `program` holds every text of it: the
/// standard library, the exports of the libraries and the own code. `world`
/// says what is built.
pub fn check<'a>(program: &'a ast::Program, world: &'a World<'a>) -> Result<Program, Error> {
    let mut tables = Tables::new(world);
    tables.imports = &program.imports;
    tables.written_lent.clone_from(&program.lent);
    tables.read_handles(program)?;
    tables.read_structs(program)?;
    for function in &program.functions {
        tables.add_function(function)?;
    }
    for block in &program.impls {
        if tables.heap_block(block)? {
            continue;
        }
        let (owner, generics) = tables.owner(&block.target)?;
        for method in &block.methods {
            tables.add_method(&owner, &generics, &block.target, method)?;
        }
        for function in &block.statics {
            tables.add_static(&owner, &generics, &block.target, function)?;
        }
    }
    tables.nothing_replaced(program)?;
    if world.tests != Tests::Left {
        for test in &program.tests {
            tables.add_test(test)?;
        }
    }
    tables.read_constants(program)?;
    tables.no_constant_names()?;
    tables.infer()?;
    // The value of a constant can call a function, and only now is it
    // known what each function gives and which methods change their struct.
    for index in 0..tables.constants.len() {
        rounds::constant(&tables, index).map_err(|stopped| stopped.error)?;
    }
    tables.try_templates()?;
    let mut functions = Vec::with_capacity(tables.signatures.len());
    let mut waits = Vec::with_capacity(tables.signatures.len());
    let mut numbers = Vec::new();
    let mut values: Vec<Function> = Vec::new();
    let mut gathered = Gathered::default();
    for index in 0..tables.signatures.len() {
        let mut read = rounds::function(&tables, index)
            .map_err(|stopped| tables.at_use(index, stopped.error))?;
        functions.push(read.function);
        values.append(&mut read.closures);
        waits.push(read.waits);
        let copy = tables.signatures[index].copy;
        read.found.note_numbers(&read.numbers);
        gathered.take(
            &tables,
            read.found,
            copy.map(|copy| tables.told_of(Some(copy))),
        );
        // A copy of a template has its own types for the same numbers.
        if copy.is_none() {
            numbers.append(&mut read.numbers);
        }
    }
    for constant in &tables.constants[..tables.declared_constants] {
        gathered.note_constant(&tables, constant.source.pos, constant.signature.result);
    }
    let facts = gathered.done(&tables);
    tables.all_known(&waits)?;
    tables.heads_fit(&functions)?;
    let plan = tables.plan_program(&mut functions, &values)?;
    tables.note_texts();
    tables.note_drops()?;
    tables.check_atomic_types()?;
    tables.note_compares();
    let main = if plan.entry {
        Some(start::start(&tables, &mut functions)?)
    } else {
        None
    };
    let tests = start::tests(&tables)?;
    let tests = plan.tests.then_some(tests);
    plan.add_closures(values, &mut functions);
    let constants = tables.constants[..tables.declared_constants]
        .iter()
        .map(|constant| typed::Constant {
            name: constant.source.name.clone(),
            pos: constant.source.pos,
            last_line: constant.source.last_line,
        })
        .collect();
    Ok(Program {
        structs: tables.structs,
        functions,
        main,
        tests,
        arrays: tables.arrays.into_inner(),
        dicts: tables.dicts.into_inner(),
        numbers,
        callables: tables.callables.into_inner(),
        handles: tables.handles,
        heaps: tables.heaps.into_inner(),
        facts,
        constants,
    })
}

fn of_standard_library(what: &str) -> String {
    format!("{what} belongs to the standard library, a program cannot define it")
}

fn of_library(world: &World, what: &str, library: usize) -> String {
    format!(
        "{what} belongs to the library `{}`, a program cannot define it",
        world.library_name(library)
    )
}

/// Refuses a body of `..` outside the export of a library, which holds
/// its code in the library file.
fn bodiless(function: &ast::Function) -> Result<(), Error> {
    let unit = function.pos.origin.unit();
    match function.body {
        Body::Hidden { .. } if !matches!(unit, Unit::Library(_)) => Err(Error::at(
            function.pos,
            "a body of `..` stands only in the export of a library",
        )),
        Body::ImportC if unit != Unit::Std => Err(Error::at(
            function.pos,
            "a body of `{ import C }` stands only in the standard library",
        )),
        Body::Code(_) | Body::Foreign(_) | Body::Hidden { .. } | Body::ImportC => Ok(()),
    }
}

/// The error for a name that is not written in small letters. `what` says
/// what the name is, like `field`.
fn not_small(what: &str, name: &str, pos: Pos) -> Error {
    Error::at(
        pos,
        format!(
            "{what} `{name}` is written in small letters, like `{}`",
            small_case(name)
        ),
    )
}

impl<'a> Tables<'a> {
    fn new(world: &'a World<'a>) -> Self {
        Self {
            world,
            structs: Vec::new(),
            declared_constants: 0,
            field_details: HashMap::new(),
            labels: Vec::new(),
            copied: Vec::new(),
            struct_names: Names::default(),
            struct_templates: Vec::new(),
            struct_copies: compound::Copies::default(),
            atomic_types: Vec::new(),
            signatures: Vec::new(),
            sources: Vec::new(),
            functions: Names::default(),
            tests: Vec::new(),
            methods: HashMap::new(),
            operators: HashMap::new(),
            templates: Vec::new(),
            method_templates: HashMap::new(),
            statics: HashMap::new(),
            operator_templates: Vec::new(),
            function_copies: compound::Copies::default(),
            known_sets: RefCell::new(vec![Vec::new()]),
            constants: Vec::new(),
            constant_names: Names::default(),
            #[cfg(not(bootstrap))]
            compound: RefCell::default(),
            arrays: RefCell::new(Vec::new()),
            dicts: RefCell::new(Vec::new()),
            callables: RefCell::new(Vec::new()),
            args: RefCell::new(Vec::new()),
            heaps: RefCell::new(Vec::new()),
            handles: Vec::new(),
            imports: &[],
            written_lent: HashSet::new(),
            builders: HashMap::new(),
            built: HashMap::new(),
        }
    }

    /// Refuses a name its unit cannot define: the unit has it already, or
    /// the standard library, or a library the unit uses. `kind` says what
    /// the name is, like `function`.
    fn can_define<T: Copy>(
        &self,
        names: &Names<'a, T>,
        kind: &str,
        name: &str,
        pos: Pos,
    ) -> Result<(), Error> {
        let what = format!("`{name}`");
        let message = match names.taken(self.world, pos.origin.unit(), name) {
            None => return Ok(()),
            Some(Taken::Same(_)) => format!("{kind} `{name}` is defined twice"),
            Some(Taken::Std) => of_standard_library(&what),
            Some(Taken::Library(at)) => of_library(self.world, &what, at),
        };
        Err(Error::at(pos, message))
    }

    /// The error for a bare name that more than 1 of the libraries in use
    /// have.
    fn in_many(&self, name: &str, libraries: &[usize], pos: Pos) -> Error {
        let names: Vec<&str> = libraries
            .iter()
            .map(|at| self.world.library_name(*at))
            .collect();
        let quoted: Vec<String> = names.iter().map(|library| format!("`{library}`")).collect();
        let long: Vec<String> = names
            .iter()
            .map(|library| format!("`{library}.{name}`"))
            .collect();
        Error::at(
            pos,
            format!(
                "`{name}` is in the libraries {}, write {}",
                quoted.join(" and "),
                long.join(" or ")
            ),
        )
    }

    /// Takes a function that is no method into the tables.
    fn add_function(&mut self, function: &'a ast::Function) -> Result<(), Error> {
        let found = self.template(function, None, Generics::default())?;
        let name = function.name.as_str();
        let unit = function.pos.origin.unit();
        self.can_define(&self.functions, "function", name, function.pos)?;
        if found.generic() {
            match function.body {
                Body::Hidden { .. } => {
                    return Err(Error::at(
                        function.pos,
                        format!("the template `{name}` needs its body, an export has it too"),
                    ));
                }
                Body::Foreign(_) => {
                    return Err(Error::at(
                        function.pos,
                        format!("`{name}` is a C function, which takes no `{ANY}`"),
                    ));
                }
                Body::Code(_) => {}
                Body::ImportC => bodiless(function)?,
            }
            let callee = Callee::Template(self.templates.len());
            self.functions.insert(unit, name, callee);
            self.templates.push(found);
            return Ok(());
        }
        let signature = self.signature(&found, None)?;
        bodiless(function)?;
        self.c_types_fit(&signature, function)?;
        let callee = Callee::Function(self.signatures.len());
        self.functions.insert(unit, name, callee);
        self.signatures.push(signature);
        self.sources.push(function);
        Ok(())
    }

    /// Takes a `test` block into the tables. No code can call a test, so
    /// its name is in no list of names.
    fn add_test(&mut self, test: &'a ast::Function) -> Result<(), Error> {
        if !is_small_case(&test.name) {
            return Err(not_small("test", &test.name, test.pos));
        }
        if self
            .tests
            .iter()
            .any(|index| self.sources[*index].name == test.name)
        {
            return Err(Error::at(
                test.pos,
                format!("test `{}` is defined twice", test.name),
            ));
        }
        // `hl run` starts a function or a test by the name alone.
        if self
            .functions
            .of(test.pos.origin.unit(), &test.name)
            .is_some()
        {
            return Err(Error::at(
                test.pos,
                format!(
                    "test `{}` has the name of a function, `hl run` would start the function",
                    test.name
                ),
            ));
        }
        let found = Template {
            source: test,
            generics: Generics::default(),
            owner: None,
            params: Vec::new(),
            written: None,
        };
        let mut signature = self.signature(&found, None)?;
        let void = |result: &TypeName| {
            result.library.is_none()
                && result.list.is_none()
                && result.args.is_empty()
                && result.name == VOID
        };
        if let Some(result) = &test.result
            && !void(result)
        {
            return Err(Error::at(
                result.pos,
                format!(
                    "test `{}` gives no value, so its head writes `-> {VOID}` or nothing",
                    test.name
                ),
            ));
        }
        signature.test = true;
        self.tests.push(self.signatures.len());
        self.signatures.push(signature);
        self.sources.push(test);
        Ok(())
    }

    /// A `mut` the head of a function writes is right: the function
    /// changes that parameter. A `self` the head of a method writes has
    /// `mut` when the method changes its value, and only then.
    fn heads_fit(&self, functions: &[Function]) -> Result<(), Error> {
        for (index, function) in functions.iter().enumerate() {
            let source = self.sources[index];
            let name = &source.name;
            if let Some(receiver) = &source.receiver {
                if receiver.mutable && !function.changing {
                    return Err(Error::at(
                        receiver.pos,
                        format!("`{name}` does not change its value, so its `self` has no `mut`"),
                    ));
                }
                if !receiver.mutable && function.changing {
                    return Err(Error::at(
                        receiver.pos,
                        format!("`{name}` changes its value, so its head writes `mut self`"),
                    ));
                }
            }
            // The `self` of a method is the first local, before the
            // parameters.
            let first = usize::from(self.signatures[index].owner.is_some());
            for (at, param) in source.params.iter().enumerate() {
                if param.mutable && !function.changed_params.contains(&(first + at)) {
                    return Err(Error::at(
                        param.pos,
                        format!(
                            "`{name}` does not change `{}`, so `{}` has no `mut`",
                            param.name, param.name
                        ),
                    ));
                }
            }
        }
        Ok(())
    }

    /// Takes the constants into the tables, in their order. Their values
    /// are checked later, when it is known what each function gives.
    fn read_constants(&mut self, program: &'a ast::Program) -> Result<(), Error> {
        for source in &program.constants {
            let name = source.name.as_str();
            self.can_define(&self.constant_names, "constant", name, source.pos)?;
            if !is_capital_case(name) {
                let like = capital_case(name);
                let example = if is_capital_case(&like) {
                    format!(", like `{like}`")
                } else {
                    String::new()
                };
                return Err(Error::at(
                    source.pos,
                    format!(
                        "constant `{name}` stands outside every function, so it is written in capitals{example}"
                    ),
                ));
            }
            let unit = source.pos.origin.unit();
            self.constant_names.insert(unit, name, self.constants.len());
            self.add_constant(source);
        }
        self.declared_constants = self.constants.len();
        for field in program.structs.iter().flat_map(|item| &item.fields) {
            if let Some(details) = &field.details {
                let index = details
                    .default
                    .as_ref()
                    .map(|value| self.add_constant(value));
                self.field_details.insert(field.pos, (details, index));
            }
        }
        Ok(())
    }

    fn add_constant(&mut self, source: &'a ast::Constant) -> usize {
        let signature = Signature {
            name: &source.name,
            owner: None,
            changes: None,
            params: Vec::new(),
            takes: Vec::new(),
            mutates: Vec::new(),
            projection: None,
            result: Type::Unknown,
            written: None,
            copy: None,
            test: false,
            known: None,
            import_c: None,
        };
        let index = self.constants.len();
        self.constants.push(Constant { source, signature });
        index
    }

    fn field_at(&self, owner: usize, index: usize) -> Option<(&'a FieldDetails, Option<usize>)> {
        let pos = self.structs[owner].fields[index].source?;
        self.field_details.get(&pos).copied()
    }

    /// A type as the source names it.
    fn type_name(&self, ty: Type) -> String {
        match ty {
            Type::Real | Type::Float32 | Type::Whole(_) => number::name_of(ty).unwrap_or_default(),
            Type::Bool => BOOL.to_string(),
            Type::Text => TEXT.to_string(),
            Type::Struct(index) => self.labels[index].clone(),
            Type::Array(at) => format!("[{}]", self.type_name(self.element(at))),
            Type::Dict(at) => {
                let (key, value) = self.entry(at);
                format!("[{}: {}]", self.type_name(key), self.type_name(value))
            }
            Type::Function(at) => self.function_name(at),
            Type::Args(at) => {
                let types: Vec<String> = self
                    .args_at(at)
                    .into_iter()
                    .map(|ty| self.type_name(ty))
                    .collect();
                types.join(", ")
            }
            Type::Handle(at) => self.handles[at].name.clone(),
            Type::Heap(at) => format!("{HEAP}<{}>", self.type_name(self.heap_value(at))),
            Type::Weak(at) => format!("{WEAK}<{}>", self.type_name(self.heap_value(at))),
            Type::Meta(meta) => meta.name().to_string(),
            Type::Unit => "no value".to_string(),
            Type::Unknown | Type::Open(_) => "a value".to_string(),
        }
    }
}

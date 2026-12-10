//! Finds every name of a program and the type of every value, and refuses
//! a program with a mistake. What it gives is the program as the code
//! generator needs it.

mod arrays;
mod body;
mod branch;
mod builder;
mod call;
mod captures;
mod cases;
mod expr;
mod foreign;
mod functions;
mod known;
mod leave;
mod lists;
mod logic;
mod names;
mod numbers;
mod random;
mod reflect;
mod rounds;
mod start;
mod structs;
mod system;
mod template;
mod texts;
mod time;
mod unrolled;
mod unwrap;
mod written;

use std::{cell::RefCell, collections::HashMap};

use self::{
    builder::Made,
    functions::{add_values, free_name},
    names::{Names, Taken},
    random::of_chance,
    template::{Callee, CopyOf, Named, Owner, Pattern, StructTemplate, Template},
    texts::file_op,
};
pub use self::{
    names::{Tests, Used, World},
    random::{RANDOM, SEED},
};
use crate::{
    ast::{self, ANY, BOOL, BinaryOp, Body, EXPECT, TEXT, TypeName},
    builtins::{SystemOp, TimeOp},
    error::{Error, Pos, Unit},
    meta::Known,
    names::{capital_case, is_capital_case, is_small_case, small_case},
    number,
    typed::{Function, Handle, Program, Struct, TextOp, Type},
};

pub const PRINT: &str = "print";
/// `print` to stderr.
pub const EPRINT: &str = "eprint";
/// Stops the build with a text, like `refuse("JSON has no form for a function")`.
pub const REFUSE: &str = "refuse";

/// What a sign does with the value left of it.
#[derive(Clone, Copy, PartialEq, Eq, Hash)]
enum Operator {
    /// The minus in front of a value, which has no value left of it.
    Negate,
    /// A sign with a value of this type right of it.
    Binary(BinaryOp, Type),
}

/// What a call has to know of a function.
struct Signature<'a> {
    name: &'a str,
    /// The type of a method: a struct, or a number type for a sign with
    /// a number left of it.
    owner: Option<Type>,
    /// Where a method first changes its struct, if it does. No mark in
    /// the source says it, the checker reads it from the body.
    changes: Option<Pos>,
    /// Without the `self` of a method.
    params: Vec<Type>,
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
}

/// A name outside every function with its value.
struct Constant<'a> {
    source: &'a ast::Constant,
    /// The constant as a function with no parameters, the form a value is
    /// checked in.
    signature: Signature<'a>,
}

/// Everything the body of a function can name.
struct Tables<'a> {
    world: &'a World<'a>,
    /// The structs that are no templates, then the copies of the template
    /// structs.
    structs: Vec<Struct>,
    /// Each struct as a message names it. A copy has the type of its `T`
    /// there, like `Pair<R>`, where its name is the `Pair` a value prints
    /// with.
    labels: Vec<String>,
    /// The template struct and the type of its `T` that each struct is a
    /// copy of. None for a struct that is no template.
    copied: Vec<Option<(usize, Type)>>,
    struct_names: Names<'a, Named>,
    struct_templates: Vec<StructTemplate<'a>>,
    /// The copy of each template struct for a type of its `T`.
    struct_copies: HashMap<(usize, Type), usize>,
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
    methods: HashMap<(usize, &'a str), usize>,
    /// The method a sign calls, by the type left of the sign.
    operators: HashMap<(Type, Operator), usize>,
    /// The functions and the methods that are templates. None of them is
    /// in `signatures`, each use with a new type of `T` puts a copy there.
    templates: Vec<Template<'a>>,
    method_templates: HashMap<(Owner, &'a str), usize>,
    /// The templates that say what a sign does.
    sign_templates: Vec<usize>,
    /// The copy of each template for a type of its `T` and a set of
    /// values of reflection.
    function_copies: HashMap<(usize, Type, usize), usize>,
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
    handles: Vec<Handle>,
    imports: &'a [ast::Import],
    /// The builder of each struct or case that has one.
    builders: HashMap<Made, usize>,
    /// What each builder makes, by the place of the builder.
    built: HashMap<usize, Made>,
}

/// Checks the code of a build. `program` holds every text of it: the
/// standard library, the headers of the libraries and the own code. `world`
/// says what is built.
pub fn check<'a>(program: &'a ast::Program, world: &'a World<'a>) -> Result<Program, Error> {
    let mut tables = Tables::new(world);
    tables.imports = &program.imports;
    tables.read_handles(program)?;
    tables.read_structs(program)?;
    for function in &program.functions {
        tables.add_function(function)?;
    }
    for block in &program.impls {
        let owner = tables.owner(&block.target)?;
        for method in &block.methods {
            tables.add_method(&owner, &block.target, method)?;
        }
    }
    if world.tests != Tests::Left {
        for test in &program.tests {
            tables.add_test(test)?;
        }
    }
    tables.read_constants(program)?;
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
    for index in 0..tables.signatures.len() {
        let mut read = rounds::function(&tables, index)
            .map_err(|stopped| tables.at_use(index, stopped.error))?;
        functions.push(read.function);
        values.append(&mut read.closures);
        waits.push(read.waits);
        // A copy of a template has its own types for the same numbers.
        if tables.signatures[index].copy.is_none() {
            numbers.append(&mut read.numbers);
        }
    }
    tables.all_known(&waits)?;
    tables.only_built(&mut functions)?;
    tables.getters_fit()?;
    tables.note_texts();
    let main = if world.program && world.tests != Tests::Run {
        Some(start::start(&tables, &mut functions)?)
    } else {
        None
    };
    let tests = start::tests(&tables)?;
    let tests = (world.tests == Tests::Run).then_some(tests);
    add_values(values, &mut functions);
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
    })
}

/// The error for a method or a sign that is defined a second time. `what`
/// is the thing as a message quotes it, and `plain` the message when both
/// definitions are of the same unit.
fn twice(
    world: &World,
    first: &ast::Function,
    second: &ast::Function,
    what: &str,
    plain: String,
) -> Error {
    let (before, after) = (first.pos.origin.unit(), second.pos.origin.unit());
    let message = match before {
        _ if before == after => plain,
        Unit::Std => of_standard_library(what),
        Unit::Library(at) => of_library(world, what, at),
        Unit::Own => plain,
    };
    Error::at(second.pos, message)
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

/// Refuses a body of `..` outside the header of a library, which holds
/// its code in the library file.
fn bodiless(function: &ast::Function) -> Result<(), Error> {
    let unit = function.pos.origin.unit();
    match function.body {
        Body::Hidden { .. } if !matches!(unit, Unit::Library(_)) => Err(Error::at(
            function.pos,
            "a body of `..` stands only in the header of a library",
        )),
        Body::Code(_) | Body::Foreign(_) | Body::Hidden { .. } => Ok(()),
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
            labels: Vec::new(),
            copied: Vec::new(),
            struct_names: Names::default(),
            struct_templates: Vec::new(),
            struct_copies: HashMap::new(),
            signatures: Vec::new(),
            sources: Vec::new(),
            functions: Names::default(),
            tests: Vec::new(),
            methods: HashMap::new(),
            operators: HashMap::new(),
            templates: Vec::new(),
            method_templates: HashMap::new(),
            sign_templates: Vec::new(),
            function_copies: HashMap::new(),
            known_sets: RefCell::new(vec![Vec::new()]),
            constants: Vec::new(),
            constant_names: Names::default(),
            arrays: RefCell::new(Vec::new()),
            dicts: RefCell::new(Vec::new()),
            callables: RefCell::new(Vec::new()),
            handles: Vec::new(),
            imports: &[],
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

    /// What the head of a function says, with a `T` where the head has
    /// one. `owner` is the type of a method.
    fn template(
        &self,
        function: &'a ast::Function,
        owner: Option<Pattern>,
    ) -> Result<Template<'a>, Error> {
        let name = function.name.as_str();
        let built_in = file_op(name).is_some()
            || of_chance(name)
            || TimeOp::named(name).is_some()
            || SystemOp::named(name).is_some()
            || name == TextOp::Letter.name();
        if [PRINT, EPRINT, EXPECT, REFUSE].contains(&name) || (owner.is_none() && built_in) {
            return Err(Error::at(
                function.pos,
                format!("`{}` is built in and cannot be defined", function.name),
            ));
        }
        let foreign = matches!(function.body, Body::Foreign(_));
        let pattern = |ty: &TypeName| {
            if foreign {
                self.foreign_pattern(ty)
            } else {
                self.pattern(ty)
            }
        };
        let mut params = Vec::with_capacity(function.params.len());
        for (at, param) in function.params.iter().enumerate() {
            if !is_small_case(&param.name) {
                return Err(not_small("parameter", &param.name, param.pos));
            }
            // A head with only a type gives its parameter the name `a`
            // itself, and that one stands at its type.
            if param.pos != param.ty.pos {
                free_name(&param.name, param.pos)?;
            }
            let before = &function.params[..at];
            if before.iter().any(|known| known.name == param.name) {
                return Err(Error::at(
                    param.pos,
                    format!("parameter `{}` is used twice", param.name),
                ));
            }
            params.push(pattern(&param.ty)?);
        }
        let written = match &function.result {
            Some(ty) => Some(pattern(ty)?),
            None => None,
        };
        let found = Template {
            source: function,
            owner,
            params,
            written,
        };
        Ok(found)
    }

    /// The head of a function with every type of it. `copy` says which
    /// copy of a template it is, None for a function that is no template.
    fn signature(
        &mut self,
        found: &Template<'a>,
        copy: Option<CopyOf>,
    ) -> Result<Signature<'a>, Error> {
        let source = found.source;
        let of = copy.map(|copy| copy.of);
        let pos = copy.map_or(source.pos, |copy| copy.asked);
        let owner = match &found.owner {
            Some(owner) => Some(self.make(owner, of, pos)?),
            None => None,
        };
        let mut params = Vec::with_capacity(found.params.len());
        for pattern in &found.params {
            params.push(self.make(pattern, of, pos)?);
        }
        let written = match &found.written {
            Some(written) => Some(self.make(written, of, pos)?),
            None => None,
        };
        let (unread, changes) = match source.body {
            Body::Code(_) => (Type::Unknown, None),
            // A head with no body writes what it gives, so one with
            // nothing written gives no value.
            Body::Foreign(_) => (Type::Unit, None),
            Body::Hidden { changes } => (Type::Unit, changes.then_some(source.pos)),
        };
        Ok(Signature {
            name: &source.name,
            owner,
            changes,
            params,
            result: written.unwrap_or(unread),
            written,
            copy,
            test: false,
            known: None,
        })
    }

    /// Takes a function that is no method into the tables.
    fn add_function(&mut self, function: &'a ast::Function) -> Result<(), Error> {
        let found = self.template(function, None)?;
        let name = function.name.as_str();
        let unit = function.pos.origin.unit();
        self.can_define(&self.functions, "function", name, function.pos)?;
        if found.generic() {
            match function.body {
                Body::Hidden { .. } => {
                    return Err(Error::at(
                        function.pos,
                        format!("the template `{name}` needs its body, a header has it too"),
                    ));
                }
                Body::Foreign(_) => {
                    return Err(Error::at(
                        function.pos,
                        format!("`{name}` is a C function, which takes no `{ANY}`"),
                    ));
                }
                Body::Code(_) => {}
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
        // `math run` starts a function or a test by the name alone.
        if self
            .functions
            .of(test.pos.origin.unit(), &test.name)
            .is_some()
        {
            return Err(Error::at(
                test.pos,
                format!(
                    "test `{}` has the name of a function, `math run` would start the function",
                    test.name
                ),
            ));
        }
        let found = Template {
            source: test,
            owner: None,
            params: Vec::new(),
            written: None,
        };
        let mut signature = self.signature(&found, None)?;
        signature.test = true;
        self.tests.push(self.signatures.len());
        self.signatures.push(signature);
        self.sources.push(test);
        Ok(())
    }

    /// The type a block of methods is for.
    fn owner(&self, target: &TypeName) -> Result<Pattern, Error> {
        if target.library.is_none()
            && let Some(ty) = number::named(&target.name)
        {
            return Ok(Pattern::Number(ty));
        }
        if target.library.is_none() && (target.name == BOOL || target.name == TEXT) {
            return Err(Error::at(
                target.pos,
                format!("`{}` is built in and gets no methods", target.name),
            ));
        }
        match self.named(target)? {
            Some(Named::Struct(index)) => Ok(Pattern::Struct(index)),
            Some(Named::Template(template)) => Ok(Pattern::Of(template, Box::new(Pattern::Any))),
            Some(Named::Handle(_)) => Err(Error::at(
                target.pos,
                format!("`{}` is a handle of C and gets no methods", target.name),
            )),
            None => Err(Error::at(
                target.pos,
                format!("unknown struct `{}`", target.name),
            )),
        }
    }

    /// Takes a method into the tables: one with a name, or one that says
    /// what a sign does.
    fn add_method(
        &mut self,
        owner: &Pattern,
        target: &TypeName,
        method: &'a ast::Function,
    ) -> Result<(), Error> {
        let found = self.template(method, Some(owner.clone()))?;
        let name = method.name.as_str();
        match method.body {
            Body::Code(_) => {}
            Body::Foreign(_) => {
                return Err(Error::at(method.pos, format!("`{name}` needs a body")));
            }
            Body::Hidden { .. } if found.generic() => {
                return Err(Error::at(
                    method.pos,
                    format!("the template `{name}` needs its body, a header has it too"),
                ));
            }
            Body::Hidden { .. } => bodiless(method)?,
        }
        let world = self.world;
        let sign = BinaryOp::of_sign(name);
        if sign.is_none() && matches!(owner, Pattern::Number(_)) {
            return Err(Error::at(
                method.pos,
                format!(
                    "`{}` is built in and gets only signs, like `+ C {{ .. }}`, no method with a name",
                    target.name
                ),
            ));
        }
        let twice_named = |first: &ast::Function| {
            let what = format!("the method `{name}` of `{}`", target.name);
            let plain = format!("method `{name}` is defined twice for `{}`", target.name);
            twice(world, first, method, &what, plain)
        };
        let twice_sign = |first: &ast::Function| {
            let what = format!("`{name}` for these types");
            let plain = format!("`{name}` is defined twice for these types");
            twice(world, first, method, &what, plain)
        };
        if found.generic() {
            let index = self.templates.len();
            if let Some(op) = sign {
                sign_takes(op, method, found.params.len())?;
                let same = |known: &&Template| {
                    known.source.name == name
                        && known.owner == found.owner
                        && known.params == found.params
                };
                let mut signs = self.sign_templates.iter().map(|at| &self.templates[*at]);
                if let Some(known) = signs.find(same) {
                    return Err(twice_sign(known.source));
                }
                self.sign_templates.push(index);
            } else {
                let (key, plain) = match owner {
                    Pattern::Of(template, _) => (Owner::Template(*template), None),
                    Pattern::Struct(owner) => (
                        Owner::Struct(*owner),
                        self.methods
                            .get(&(*owner, name))
                            .map(|at| self.sources[*at]),
                    ),
                    Pattern::Number(_)
                    | Pattern::Bool
                    | Pattern::Text
                    | Pattern::Handle(_)
                    | Pattern::Meta(_)
                    | Pattern::Unit
                    | Pattern::Any
                    | Pattern::Array(_)
                    | Pattern::Dict(..)
                    | Pattern::Function(..) => return Ok(()),
                };
                let template = self.method_templates.get(&(key, name));
                let first = template.map(|at| self.templates[*at].source).or(plain);
                if let Some(first) = first {
                    return Err(twice_named(first));
                }
                self.method_templates.insert((key, name), index);
            }
            self.templates.push(found);
            return Ok(());
        }
        let signature = self.signature(&found, None)?;
        let index = self.signatures.len();
        let known = match (sign, signature.owner) {
            (Some(op), Some(owner)) => {
                let operator = operator(op, owner, method, &signature)?;
                let known = self.operators.insert((owner, operator), index);
                known.map(|known| twice_sign(self.sources[known]))
            }
            (None, Some(Type::Struct(owner))) => {
                let template = self.method_templates.get(&(Owner::Struct(owner), name));
                let template = template.map(|at| self.templates[*at].source);
                let known = self.methods.insert((owner, name), index);
                known
                    .map(|known| self.sources[known])
                    .or(template)
                    .map(twice_named)
            }
            _ => None,
        };
        if let Some(error) = known {
            return Err(error);
        }
        self.signatures.push(signature);
        self.sources.push(method);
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
            let signature = Signature {
                name,
                owner: None,
                changes: None,
                params: Vec::new(),
                result: Type::Unknown,
                written: None,
                copy: None,
                test: false,
                known: None,
            };
            let unit = source.pos.origin.unit();
            self.constant_names.insert(unit, name, self.constants.len());
            self.constants.push(Constant { source, signature });
        }
        Ok(())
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
            Type::Handle(at) => self.handles[at].name.clone(),
            Type::Meta(meta) => meta.name().to_string(),
            Type::Unit => "no value".to_string(),
            Type::Unknown | Type::Open(_) => "a value".to_string(),
        }
    }
}

/// What a method with a sign as its name says: the sign with the value
/// right of it, or the minus in front of a value.
fn operator(
    op: BinaryOp,
    owner: Type,
    method: &ast::Function,
    signature: &Signature,
) -> Result<Operator, Error> {
    let sign = op.sign();
    sign_takes(op, method, signature.params.len())?;
    let operator = match signature.params.first() {
        Some(right) => Operator::Binary(op, *right),
        None => Operator::Negate,
    };
    let built_in = owner.is_number()
        && match operator {
            Operator::Negate => true,
            Operator::Binary(_, right) => right.is_number(),
        };
    if built_in {
        return Err(Error::at(
            method.pos,
            format!("`{sign}` of numbers is built in and cannot be defined"),
        ));
    }
    Ok(operator)
}

/// A sign stands between 2 values, so its method takes the right one. Only
/// the minus stands in front of 1 value too, and takes none then.
fn sign_takes(op: BinaryOp, method: &ast::Function, params: usize) -> Result<(), Error> {
    if params == 1 || (params == 0 && op == BinaryOp::Subtract) {
        return Ok(());
    }
    Err(Error::at(
        method.pos,
        format!(
            "`{}` stands between 2 values, so it takes the right one as its 1 parameter",
            op.sign()
        ),
    ))
}

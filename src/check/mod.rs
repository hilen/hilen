//! Finds every name of a program and the type of every value, and refuses
//! a program with a mistake. What it gives is the program as the code
//! generator needs it.

mod body;
mod call;
mod cases;
mod expr;
mod lists;
mod logic;
mod names;
mod start;
mod structs;
mod template;
mod texts;

use std::{cell::RefCell, collections::HashMap};

pub use self::names::{Used, World};
use self::{
    names::{Names, Taken},
    template::{Callee, CopyOf, Named, Owner, Pattern, StructTemplate, Template, no_any},
    texts::file_op,
};
use crate::{
    ast::{self, ANY, BOOL, BinaryOp, Body, REAL, TEXT, TypeName},
    error::{Error, Pos, Unit},
    names::{capital_case, is_capital_case, is_small_case, small_case},
    typed::{Program, Struct, Type},
};

pub const PRINT: &str = "print";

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
    /// The type of a method: a struct, or `R` for a sign with a number
    /// left of it.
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
    /// copies of the templates.
    signatures: Vec<Signature<'a>>,
    /// The source of each function of `signatures`.
    sources: Vec<&'a ast::Function>,
    /// The functions that are no methods, by their names: one of
    /// `signatures`, or a template.
    functions: Names<'a, Callee>,
    methods: HashMap<(usize, &'a str), usize>,
    /// The method a sign calls, by the type left of the sign.
    operators: HashMap<(Type, Operator), usize>,
    /// The functions and the methods that are templates. None of them is
    /// in `signatures`, each use with a new type of `T` puts a copy there.
    templates: Vec<Template<'a>>,
    method_templates: HashMap<(Owner, &'a str), usize>,
    /// The templates that say what a sign does.
    sign_templates: Vec<usize>,
    /// The copy of each template for a type of its `T`.
    function_copies: HashMap<(usize, Type), usize>,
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
}

/// Checks the code of a build. `program` holds every text of it: the
/// standard library, the headers of the libraries and the own code. `world`
/// says what is built.
pub fn check<'a>(program: &'a ast::Program, world: &'a World<'a>) -> Result<Program, Error> {
    let mut tables = Tables::new(world);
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
    tables.read_constants(program)?;
    tables.infer()?;
    // The value of a constant can call a function, and only now is it
    // known what each function gives and which methods change their struct.
    for index in 0..tables.constants.len() {
        body::constant(&tables, index)?;
    }
    tables.try_templates()?;
    let mut functions = Vec::with_capacity(tables.signatures.len());
    let mut waits = Vec::with_capacity(tables.signatures.len());
    for index in 0..tables.signatures.len() {
        let read = body::function(&tables, index).map_err(|error| tables.at_use(index, error))?;
        functions.push(read.function);
        waits.push(read.waits);
    }
    tables.all_known(&waits)?;
    tables.getters_fit()?;
    let main = if world.program {
        Some(start::start(&tables, &mut functions)?)
    } else {
        None
    };
    Ok(Program {
        structs: tables.structs,
        functions,
        main,
        arrays: tables.arrays.into_inner(),
        dicts: tables.dicts.into_inner(),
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

/// Refuses a function with no code where it cannot have none. A function
/// with no body is one of the C library: only the standard library names
/// one, and C takes and gives numbers. `numbers` says that this one does. A
/// body of `..` stands for code a library file holds.
fn bodiless(function: &ast::Function, numbers: bool) -> Result<(), Error> {
    let unit = function.pos.origin.unit();
    let problem = match function.body {
        Body::Code(_) => return Ok(()),
        Body::Hidden { .. } if matches!(unit, Unit::Library(_)) => return Ok(()),
        Body::Hidden { .. } => "a body of `..` stands only in the header of a library".to_string(),
        Body::External if unit != Unit::Std => format!("`{}` needs a body", function.name),
        Body::External if numbers => return Ok(()),
        Body::External => {
            "a function of the C library takes numbers and gives a number".to_string()
        }
    };
    Err(Error::at(function.pos, problem))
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
            methods: HashMap::new(),
            operators: HashMap::new(),
            templates: Vec::new(),
            method_templates: HashMap::new(),
            sign_templates: Vec::new(),
            function_copies: HashMap::new(),
            constants: Vec::new(),
            constant_names: Names::default(),
            arrays: RefCell::new(Vec::new()),
            dicts: RefCell::new(Vec::new()),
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
        if function.name == PRINT || (owner.is_none() && file_op(&function.name).is_some()) {
            return Err(Error::at(
                function.pos,
                format!("`{}` is built in and cannot be defined", function.name),
            ));
        }
        let mut params = Vec::with_capacity(function.params.len());
        for (at, param) in function.params.iter().enumerate() {
            if !is_small_case(&param.name) {
                return Err(not_small("parameter", &param.name, param.pos));
            }
            let before = &function.params[..at];
            if before.iter().any(|known| known.name == param.name) {
                return Err(Error::at(
                    param.pos,
                    format!("parameter `{}` is used twice", param.name),
                ));
            }
            params.push(self.pattern(&param.ty)?);
        }
        let written = match &function.result {
            Some(ty) => Some(self.pattern(ty)?),
            None => None,
        };
        let found = Template {
            source: function,
            owner,
            params,
            written,
        };
        if let (false, Some(written), Some(ty)) = (found.any(), &found.written, &function.result)
            && written.any()
        {
            let why = format!(
                "`{}` takes no value that says what `{ANY}` is",
                function.name
            );
            return Err(no_any(ty, &why));
        }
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
            // A function of the C library has no body to read. It gives a
            // number.
            Body::External => (Type::Real, None),
            // A header writes what a function gives, so one with nothing
            // written gives no value.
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
        })
    }

    /// Takes a function that is no method into the tables.
    fn add_function(&mut self, function: &'a ast::Function) -> Result<(), Error> {
        let found = self.template(function, None)?;
        let name = function.name.as_str();
        let unit = function.pos.origin.unit();
        self.can_define(&self.functions, "function", name, function.pos)?;
        if found.any() {
            // A template has no numbers to take, so it is no function of
            // the C library, and a header never hides its body.
            if matches!(function.body, Body::Hidden { .. }) {
                return Err(Error::at(
                    function.pos,
                    format!("the template `{name}` needs its body, a header has it too"),
                ));
            }
            bodiless(function, false)?;
            let callee = Callee::Template(self.templates.len());
            self.functions.insert(unit, name, callee);
            self.templates.push(found);
            return Ok(());
        }
        let signature = self.signature(&found, None)?;
        let real = |ty: &Type| *ty == Type::Real;
        bodiless(
            function,
            real(&signature.result) && signature.params.iter().all(real),
        )?;
        let callee = Callee::Function(self.signatures.len());
        self.functions.insert(unit, name, callee);
        self.signatures.push(signature);
        self.sources.push(function);
        Ok(())
    }

    /// The type a block of methods is for.
    fn owner(&self, target: &TypeName) -> Result<Pattern, Error> {
        if target.library.is_none() && target.name == REAL {
            return Ok(Pattern::Real);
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
            Body::External => {
                return Err(Error::at(method.pos, format!("`{name}` needs a body")));
            }
            Body::Hidden { .. } if found.any() => {
                return Err(Error::at(
                    method.pos,
                    format!("the template `{name}` needs its body, a header has it too"),
                ));
            }
            Body::Hidden { .. } => bodiless(method, false)?,
        }
        let world = self.world;
        let sign = BinaryOp::of_sign(name);
        if sign.is_none() && *owner == Pattern::Real {
            return Err(Error::at(
                method.pos,
                format!(
                    "`{REAL}` is built in and gets only signs, like `+ C {{ .. }}`, no method with a name"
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
        if found.any() {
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
                    Pattern::Real
                    | Pattern::Bool
                    | Pattern::Text
                    | Pattern::Unit
                    | Pattern::Any
                    | Pattern::Array(_)
                    | Pattern::Dict(..) => return Ok(()),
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
            };
            let unit = source.pos.origin.unit();
            self.constant_names.insert(unit, name, self.constants.len());
            self.constants.push(Constant { source, signature });
        }
        Ok(())
    }

    /// Reads the bodies until a whole round finds nothing new. A round
    /// finds what a function gives when no `->` says it, which methods
    /// change their struct, and which copies of the templates the code
    /// needs. A body can call a function below it, a method that calls a
    /// changing method on its own struct changes it too, and a copy has a
    /// body of its own that can need more copies. So 1 round is not
    /// enough. A function that calls itself gets what it gives from the
    /// block that does not.
    fn infer(&mut self) -> Result<(), Error> {
        loop {
            let mut grew = false;
            let mut wants = Vec::new();
            // A value or a body with a mistake is refused by the pass
            // after this one.
            for index in 0..self.constants.len() {
                if let Ok(mut found) = body::constant(self, index) {
                    wants.append(&mut found);
                }
            }
            for index in 0..self.signatures.len() {
                let Ok(mut read) = body::function(self, index) else {
                    continue;
                };
                let signature = &mut self.signatures[index];
                if signature.result == Type::Unknown && read.gives != Type::Unknown {
                    signature.result = read.gives;
                    grew = true;
                }
                if signature.changes.is_none() && read.changes.is_some() {
                    signature.changes = read.changes;
                    grew = true;
                }
                wants.append(&mut read.wants);
            }
            for want in wants {
                grew |= self.grant(want)?;
            }
            if !grew {
                return Ok(());
            }
        }
    }

    /// Reads the body of each template once with a `T` that is not known.
    /// A mistake that no type of `T` could mend, like a name nothing has,
    /// shows this way with no use of the template.
    fn try_templates(&mut self) -> Result<(), Error> {
        for template in 0..self.templates.len() {
            let source = self.templates[template].source;
            let signature = self.copy(template, Type::Unknown, source.pos)?;
            body::read(self, &signature, source)?;
        }
        Ok(())
    }

    /// A mistake in the copy of a template, told at the use that asked for
    /// the copy, with the line of the template it is in.
    fn at_use(&self, index: usize, error: Error) -> Error {
        let signature = &self.signatures[index];
        let Some(copy) = signature.copy else {
            return error;
        };
        let place = match error.pos() {
            Some(pos) => format!("in line {} of", pos.line),
            None => "in".to_string(),
        };
        Error::at(
            copy.asked,
            format!(
                "{}, {place} `{}` with `{ANY}` as `{}`",
                error.message(),
                signature.name,
                self.type_name(copy.of)
            ),
        )
    }

    /// Every function has what it gives. One that has not needs its own
    /// result to tell it, like a function that calls itself in every block.
    /// `waits` are the calls of each function whose result is not known.
    fn all_known(&self, waits: &[Vec<usize>]) -> Result<(), Error> {
        let unknown = |index: &usize| self.signatures[*index].result == Type::Unknown;
        let Some(mut at) = (0..self.signatures.len()).find(unknown) else {
            return Ok(());
        };
        // The first one can be a function that only calls the one to
        // blame. The calls lead to a function that waits for itself.
        let mut seen = vec![false; self.signatures.len()];
        while !seen[at] {
            seen[at] = true;
            match waits[at].iter().copied().find(unknown) {
                Some(next) => at = next,
                None => break,
            }
        }
        let name = self.signatures[at].name;
        Err(Error::at(
            self.sources[at].pos,
            format!(
                "cannot tell what `{name}` gives, every way through it needs what `{name}` gives. Write its type behind a `->`"
            ),
        ))
    }

    /// A method that takes no value and gives one is called with no `()`,
    /// like a field is read. So it cannot have the name of a field.
    fn getters_fit(&self) -> Result<(), Error> {
        for (signature, source) in self.signatures.iter().zip(&self.sources) {
            let Some(Type::Struct(owner)) = signature.owner else {
                continue;
            };
            let read = signature.params.is_empty()
                && !matches!(signature.result, Type::Unit | Type::Unknown);
            let item = &self.structs[owner];
            if read && item.fields.iter().any(|field| field.name == signature.name) {
                return Err(Error::at(
                    source.pos,
                    format!(
                        "`{}` has a field `{}`, a method that is called with no `()` cannot have its name",
                        item.name, signature.name
                    ),
                ));
            }
        }
        Ok(())
    }

    /// A type as the source names it.
    fn type_name(&self, ty: Type) -> String {
        match ty {
            Type::Real => REAL.to_string(),
            Type::Bool => BOOL.to_string(),
            Type::Text => TEXT.to_string(),
            Type::Struct(index) => self.labels[index].clone(),
            Type::Array(at) => format!("[{}]", self.type_name(self.element(at))),
            Type::Dict(at) => {
                let (key, value) = self.entry(at);
                format!("[{}: {}]", self.type_name(key), self.type_name(value))
            }
            Type::Unit => "no value".to_string(),
            Type::Unknown => "a value".to_string(),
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
    let built_in = owner == Type::Real
        && matches!(operator, Operator::Negate | Operator::Binary(_, Type::Real));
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

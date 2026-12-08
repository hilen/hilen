//! Finds every name of a program and the type of every value, and refuses
//! a program with a mistake. What it gives is the program as the code
//! generator needs it.

mod body;
mod call;
mod expr;

use std::collections::HashMap;

use crate::{
    ast::{self, BinaryOp, REAL, TypeName},
    error::{Error, Origin, Pos},
    names::{capital_case, is_capital_case, is_small_case, small_case},
    typed::{Field, Program, Struct, Type},
};

pub const PRINT: &str = "print";
const MAIN: &str = "main";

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
}

/// A `let` outside every function.
struct Constant<'a> {
    source: &'a ast::Constant,
    /// The constant as a function with no parameters, the form a value is
    /// checked in.
    signature: Signature<'a>,
}

/// Everything the body of a function can name.
struct Tables<'a> {
    structs: Vec<Struct>,
    struct_names: HashMap<&'a str, usize>,
    /// The functions outside every `impl`, then the methods.
    signatures: Vec<Signature<'a>>,
    functions: HashMap<&'a str, usize>,
    methods: HashMap<(usize, &'a str), usize>,
    /// The method a sign calls, by the type left of the sign.
    operators: HashMap<(Type, Operator), usize>,
    /// In the order of the source. The value of a constant sees only the
    /// ones in front of it, so none is defined through itself.
    constants: Vec<Constant<'a>>,
    constant_names: HashMap<&'a str, usize>,
}

pub fn check(program: &ast::Program) -> Result<Program, Error> {
    let (structs, struct_names) = structs(program)?;
    let mut tables = Tables {
        structs,
        struct_names,
        signatures: Vec::new(),
        functions: HashMap::new(),
        methods: HashMap::new(),
        operators: HashMap::new(),
        constants: Vec::new(),
        constant_names: HashMap::new(),
    };
    let mut sources = Vec::new();
    for function in &program.functions {
        let signature = tables.signature(function, None)?;
        if function.body.is_none() {
            external(function, &signature)?;
        }
        let name = function.name.as_str();
        if let Some(&known) = tables.functions.get(name) {
            let plain = format!("function `{name}` is defined twice");
            return Err(twice(sources[known], function, &format!("`{name}`"), plain));
        }
        tables.functions.insert(name, tables.signatures.len());
        tables.signatures.push(signature);
        sources.push(function);
    }
    for block in &program.impls {
        let owner = tables.owner(&block.target)?;
        for method in &block.methods {
            tables.method(owner, &block.target, method, &mut sources)?;
        }
    }
    tables.read_constants(program)?;
    tables.infer(&sources);
    // The value of a constant can call a function, and only now is it
    // known what each function gives and which methods change their struct.
    for index in 0..tables.constants.len() {
        body::constant(&tables, index)?;
    }
    let mut functions = Vec::with_capacity(sources.len());
    let mut waits = Vec::with_capacity(sources.len());
    for (index, source) in sources.iter().enumerate() {
        let read = body::function(&tables, index, source)?;
        functions.push(read.function);
        waits.push(read.waits);
    }
    tables.all_known(&sources, &waits)?;
    tables.getters_fit(&sources)?;
    let main = main(&tables, &sources)?;
    Ok(Program {
        structs: tables.structs,
        functions,
        main,
    })
}

/// The error for a name that is defined a second time. `what` is the name
/// as a message quotes it, and `plain` the message when both definitions
/// are in the same text.
fn twice(first: &ast::Function, second: &ast::Function, what: &str, plain: String) -> Error {
    defined_twice(first.pos, second.pos, what, plain)
}

fn defined_twice(first: Pos, second: Pos, what: &str, plain: String) -> Error {
    let library = first.origin != Origin::Program && second.origin == Origin::Program;
    let message = if library {
        format!("{what} belongs to the standard library, a program cannot define it")
    } else {
        plain
    };
    Error::at(second, message)
}

/// A function with no body is one of the C library. Only the standard
/// library names one, and C takes and gives numbers.
fn external(function: &ast::Function, signature: &Signature) -> Result<(), Error> {
    if function.pos.origin == Origin::Program {
        return Err(Error::at(
            function.pos,
            format!("`{}` needs a body", function.name),
        ));
    }
    let numbers =
        signature.result == Type::Real && signature.params.iter().all(|ty| *ty == Type::Real);
    if numbers {
        Ok(())
    } else {
        Err(Error::at(
            function.pos,
            "a function of the C library takes numbers and gives a number",
        ))
    }
}

fn main(tables: &Tables, sources: &[&ast::Function]) -> Result<usize, Error> {
    let Some(&index) = tables.functions.get(MAIN) else {
        return Err(Error::new(
            "no `main` function, a program starts in `main { }`",
        ));
    };
    let source = sources[index];
    if !source.params.is_empty() {
        return Err(Error::at(source.pos, "`main` takes no parameters"));
    }
    if let Some(result) = &source.result {
        return Err(Error::at(
            source.pos,
            format!("`main` gives no value, remove `-> {}`", result.name),
        ));
    }
    if tables.signatures[index].result != Type::Unit {
        let tail = source.body.as_ref().and_then(|body| body.tail.as_ref());
        let pos = tail.map_or(source.pos, |tail| tail.pos);
        return Err(Error::at(
            pos,
            "`main` gives no value, end this line with `;`",
        ));
    }
    Ok(index)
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

fn structs(program: &ast::Program) -> Result<(Vec<Struct>, HashMap<&str, usize>), Error> {
    let mut names: HashMap<&str, usize> = HashMap::new();
    for (index, item) in program.structs.iter().enumerate() {
        let name = item.name.as_str();
        if name == REAL {
            return Err(Error::at(
                item.pos,
                format!("`{REAL}` is built in and cannot be defined"),
            ));
        }
        if let Some(&known) = names.get(name) {
            let first = program.structs[known].pos;
            let plain = format!("struct `{name}` is defined twice");
            return Err(defined_twice(first, item.pos, &format!("`{name}`"), plain));
        }
        names.insert(name, index);
    }
    let mut structs = Vec::with_capacity(program.structs.len());
    for item in &program.structs {
        let mut fields: Vec<Field> = Vec::with_capacity(item.fields.len());
        for field in &item.fields {
            if !is_small_case(&field.name) {
                return Err(not_small("field", &field.name, field.pos));
            }
            if fields.iter().any(|known| known.name == field.name) {
                return Err(Error::at(
                    field.pos,
                    format!("field `{}` is used twice", field.name),
                ));
            }
            fields.push(Field {
                name: field.name.clone(),
                ty: resolve(&names, &field.ty)?,
            });
        }
        structs.push(Struct {
            name: item.name.clone(),
            fields,
        });
    }
    // A struct that holds itself would be a row of reals with no end.
    for (index, item) in program.structs.iter().enumerate() {
        for (field, source) in structs[index].fields.iter().zip(&item.fields) {
            let Type::Struct(inner) = field.ty else {
                continue;
            };
            let mut seen = vec![false; structs.len()];
            if inner == index || holds(&structs, inner, index, &mut seen) {
                return Err(Error::at(
                    source.pos,
                    format!(
                        "a struct cannot hold itself, but `{}` holds itself through this field",
                        item.name
                    ),
                ));
            }
        }
    }
    Ok((structs, names))
}

/// The struct `from` has the struct `wanted` somewhere inside it.
fn holds(structs: &[Struct], from: usize, wanted: usize, seen: &mut [bool]) -> bool {
    if seen[from] {
        return false;
    }
    seen[from] = true;
    structs[from].fields.iter().any(|field| match field.ty {
        Type::Struct(inner) => inner == wanted || holds(structs, inner, wanted, seen),
        Type::Real | Type::Unit | Type::Unknown => false,
    })
}

fn resolve(names: &HashMap<&str, usize>, ty: &TypeName) -> Result<Type, Error> {
    if ty.name == REAL {
        return Ok(Type::Real);
    }
    names
        .get(ty.name.as_str())
        .map(|index| Type::Struct(*index))
        .ok_or_else(|| Error::at(ty.pos, format!("unknown type `{}`", ty.name)))
}

impl<'a> Tables<'a> {
    fn signature(
        &self,
        function: &'a ast::Function,
        owner: Option<Type>,
    ) -> Result<Signature<'a>, Error> {
        if function.name == PRINT {
            return Err(Error::at(
                function.pos,
                "`print` is built in and cannot be defined",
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
            params.push(resolve(&self.struct_names, &param.ty)?);
        }
        let written = match &function.result {
            Some(ty) => Some(resolve(&self.struct_names, ty)?),
            None => None,
        };
        // A function of the C library has no body to read. It gives a
        // number.
        let unread = if function.body.is_some() {
            Type::Unknown
        } else {
            Type::Real
        };
        Ok(Signature {
            name: &function.name,
            owner,
            changes: None,
            params,
            result: written.unwrap_or(unread),
            written,
        })
    }

    /// The type an `impl` block is for.
    fn owner(&self, target: &TypeName) -> Result<Type, Error> {
        if target.name == REAL {
            return Ok(Type::Real);
        }
        self.struct_names
            .get(target.name.as_str())
            .map(|index| Type::Struct(*index))
            .ok_or_else(|| Error::at(target.pos, format!("unknown struct `{}`", target.name)))
    }

    /// Takes a method of an `impl` block into the tables: one with a name,
    /// or one that says what a sign does.
    fn method(
        &mut self,
        owner: Type,
        target: &TypeName,
        method: &'a ast::Function,
        sources: &mut Vec<&'a ast::Function>,
    ) -> Result<(), Error> {
        let signature = self.signature(method, Some(owner))?;
        let name = method.name.as_str();
        if method.body.is_none() {
            return Err(Error::at(method.pos, format!("`{name}` needs a body")));
        }
        let index = self.signatures.len();
        let (known, what, plain) = match (BinaryOp::of_sign(name), owner) {
            (Some(op), _) => {
                let operator = operator(op, owner, method, &signature)?;
                (
                    self.operators.insert((owner, operator), index),
                    format!("`{name}` for these types"),
                    format!("`{name}` is defined twice for these types"),
                )
            }
            (None, Type::Struct(owner)) => (
                self.methods.insert((owner, name), index),
                format!("the method `{name}` of `{}`", target.name),
                format!("method `{name}` is defined twice for `{}`", target.name),
            ),
            (None, Type::Real | Type::Unit | Type::Unknown) => {
                return Err(Error::at(
                    method.pos,
                    format!(
                        "`{REAL}` is built in and gets only signs, like `+(other: C)`, no method with a name"
                    ),
                ));
            }
        };
        if let Some(known) = known {
            return Err(twice(sources[known], method, &what, plain));
        }
        self.signatures.push(signature);
        sources.push(method);
        Ok(())
    }

    /// Takes the constants into the tables, in their order. Their values
    /// are checked later, when it is known what each function gives.
    fn read_constants(&mut self, program: &'a ast::Program) -> Result<(), Error> {
        for source in &program.constants {
            let name = source.name.as_str();
            if let Some(&known) = self.constant_names.get(name) {
                let first = self.constants[known].source.pos;
                let plain = format!("constant `{name}` is defined twice");
                return Err(defined_twice(
                    first,
                    source.pos,
                    &format!("`{name}`"),
                    plain,
                ));
            }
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
            };
            self.constant_names.insert(name, self.constants.len());
            self.constants.push(Constant { source, signature });
        }
        Ok(())
    }

    /// Reads the bodies until a whole round finds nothing new. A round
    /// finds what a function gives when no `->` says it, and which methods
    /// change their struct. A body can call a function below it, and a
    /// method that calls a changing method on its own struct changes it
    /// too, so 1 round is not enough. A function that calls itself gets
    /// what it gives from the block that does not.
    fn infer(&mut self, sources: &[&'a ast::Function]) {
        loop {
            let mut grew = false;
            for (index, source) in sources.iter().enumerate() {
                let known = &self.signatures[index];
                if known.result != Type::Unknown && known.changes.is_some() {
                    continue;
                }
                // A body with a mistake is refused by the pass after this one.
                let Ok(read) = body::function(self, index, source) else {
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
            }
            if !grew {
                break;
            }
        }
    }

    /// Every function has what it gives. One that has not needs its own
    /// result to tell it, like a function that calls itself in every block.
    /// `waits` are the calls of each function whose result is not known.
    fn all_known(&self, sources: &[&ast::Function], waits: &[Vec<usize>]) -> Result<(), Error> {
        let unknown = |index: &usize| self.signatures[*index].result == Type::Unknown;
        let Some(mut at) = (0..sources.len()).find(unknown) else {
            return Ok(());
        };
        // The first one can be a function that only calls the one to
        // blame. The calls lead to a function that waits for itself.
        let mut seen = vec![false; sources.len()];
        while !seen[at] {
            seen[at] = true;
            match waits[at].iter().copied().find(unknown) {
                Some(next) => at = next,
                None => break,
            }
        }
        let name = self.signatures[at].name;
        Err(Error::at(
            sources[at].pos,
            format!(
                "cannot tell what `{name}` gives, every way through it needs what `{name}` gives. Write its type behind a `->`"
            ),
        ))
    }

    /// A method that takes no value and gives one is called with no `()`,
    /// like a field is read. So it cannot have the name of a field.
    fn getters_fit(&self, sources: &[&ast::Function]) -> Result<(), Error> {
        for (signature, source) in self.signatures.iter().zip(sources) {
            let Some(Type::Struct(owner)) = signature.owner else {
                continue;
            };
            let read = signature.params.is_empty()
                && matches!(signature.result, Type::Real | Type::Struct(_));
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
    fn type_name(&self, ty: Type) -> &str {
        match ty {
            Type::Real => REAL,
            Type::Struct(index) => &self.structs[index].name,
            Type::Unit => "no value",
            Type::Unknown => "a value",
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
    let operator = match signature.params.as_slice() {
        [] if op == BinaryOp::Subtract => Operator::Negate,
        [right] => Operator::Binary(op, *right),
        _ => {
            return Err(Error::at(
                method.pos,
                format!(
                    "`{sign}` stands between 2 values, so it takes the right one as its 1 parameter"
                ),
            ));
        }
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

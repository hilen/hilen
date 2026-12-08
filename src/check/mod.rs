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
    result: Type,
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
    /// In the order of the source. A constant sees only the ones in
    /// front of it, so none is defined through itself.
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
    // A method that calls a changing method on its own struct changes it
    // too, so the bodies are read until a whole round finds nothing new.
    loop {
        let mut grew = false;
        for (index, source) in sources.iter().enumerate() {
            if tables.signatures[index].changes.is_some() {
                continue;
            }
            // A body with a mistake is refused by the pass below.
            let found = body::function(&tables, index, source)
                .ok()
                .and_then(|(_, changes)| changes);
            if found.is_some() {
                tables.signatures[index].changes = found;
                grew = true;
            }
        }
        if !grew {
            break;
        }
    }
    // The value of a constant can call a method, and only now is it known
    // which methods change their struct.
    for constant in &tables.constants {
        body::constant(&tables, &constant.signature, constant.source)?;
    }
    let mut functions = Vec::with_capacity(sources.len());
    for (index, source) in sources.iter().enumerate() {
        functions.push(body::function(&tables, index, source)?.0);
    }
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
            "no `main` function, a program starts in `fn main()`",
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
    Ok(index)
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
        Type::Real | Type::Unit => false,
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
            let before = &function.params[..at];
            if before.iter().any(|known| known.name == param.name) {
                return Err(Error::at(
                    param.pos,
                    format!("parameter `{}` is used twice", param.name),
                ));
            }
            params.push(resolve(&self.struct_names, &param.ty)?);
        }
        let result = match &function.result {
            Some(ty) => resolve(&self.struct_names, ty)?,
            None => Type::Unit,
        };
        Ok(Signature {
            name: &function.name,
            owner,
            changes: None,
            params,
            result,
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
            (None, Type::Real | Type::Unit) => {
                return Err(Error::at(
                    method.pos,
                    format!(
                        "`{REAL}` is built in and gets only signs, like `fn +`, no method with a name"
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

    /// Reads the constants in their order, each with the type of its
    /// value. A constant sees the ones in front of it.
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
            let mut signature = Signature {
                name,
                owner: None,
                changes: None,
                params: Vec::new(),
                result: Type::Unit,
            };
            signature.result = body::constant(self, &signature, source)?;
            self.constant_names.insert(name, self.constants.len());
            self.constants.push(Constant { source, signature });
        }
        Ok(())
    }

    /// A type as the source names it.
    fn type_name(&self, ty: Type) -> &str {
        match ty {
            Type::Real => REAL,
            Type::Struct(index) => &self.structs[index].name,
            Type::Unit => "no value",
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

//! Finds every name of a program and the type of every value, and refuses
//! a program with a mistake. What it gives is the program as the code
//! generator needs it.

mod body;

use std::collections::HashMap;

use crate::{
    ast::{self, REAL, TypeName},
    error::{Error, Pos},
    typed::{Field, Program, Struct, Type},
};

pub const PRINT: &str = "print";
const MAIN: &str = "main";

/// What a call has to know of a function.
struct Signature<'a> {
    name: &'a str,
    /// The struct of a method.
    owner: Option<usize>,
    /// Where a method first changes its struct, if it does. No mark in
    /// the source says it, the checker reads it from the body.
    changes: Option<Pos>,
    /// Without the `self` of a method.
    params: Vec<Type>,
    result: Type,
}

/// Everything the body of a function can name.
struct Tables<'a> {
    structs: Vec<Struct>,
    struct_names: HashMap<&'a str, usize>,
    /// The functions outside every `impl`, then the methods.
    signatures: Vec<Signature<'a>>,
    functions: HashMap<&'a str, usize>,
    methods: HashMap<(usize, &'a str), usize>,
}

pub fn check(program: &ast::Program) -> Result<Program, Error> {
    let (structs, struct_names) = structs(program)?;
    let mut tables = Tables {
        structs,
        struct_names,
        signatures: Vec::new(),
        functions: HashMap::new(),
        methods: HashMap::new(),
    };
    let mut sources = Vec::new();
    for function in &program.functions {
        let signature = tables.signature(function, None)?;
        let known = tables
            .functions
            .insert(&function.name, tables.signatures.len());
        if known.is_some() {
            return Err(Error::at(
                function.pos,
                format!("function `{}` is defined twice", function.name),
            ));
        }
        tables.signatures.push(signature);
        sources.push(function);
    }
    for block in &program.impls {
        let owner = tables.owner(&block.target)?;
        for method in &block.methods {
            let signature = tables.signature(method, Some(owner))?;
            let known = tables
                .methods
                .insert((owner, &method.name), tables.signatures.len());
            if known.is_some() {
                return Err(Error::at(
                    method.pos,
                    format!(
                        "method `{}` is defined twice for `{}`",
                        method.name, block.target.name
                    ),
                ));
            }
            tables.signatures.push(signature);
            sources.push(method);
        }
    }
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
    let mut names = HashMap::new();
    for (index, item) in program.structs.iter().enumerate() {
        if item.name == REAL {
            return Err(Error::at(
                item.pos,
                format!("`{REAL}` is built in and cannot be defined"),
            ));
        }
        if names.insert(item.name.as_str(), index).is_some() {
            return Err(Error::at(
                item.pos,
                format!("struct `{}` is defined twice", item.name),
            ));
        }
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
        owner: Option<usize>,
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

    /// The struct an `impl` block is for.
    fn owner(&self, target: &TypeName) -> Result<usize, Error> {
        if target.name == REAL {
            return Err(Error::at(
                target.pos,
                format!("`{REAL}` is built in and cannot have methods"),
            ));
        }
        self.struct_names
            .get(target.name.as_str())
            .copied()
            .ok_or_else(|| Error::at(target.pos, format!("unknown struct `{}`", target.name)))
    }
}

//! The function a program starts in: `main`, or any function that takes
//! no value, which `math run` names after the file.

use super::{Tables, names::MAIN, template::Callee};
use crate::{
    error::{Error, Pos},
    typed::{Block, Expr, ExprKind, Function, Type},
};

/// The symbol of the function that prints what the function a program
/// starts in gives. No name of a program has the prefix of a symbol.
const PRINTS: &str = "math_start";

/// The place in `functions` of the function the program runs. A function
/// that gives a value gets one that prints the value, put at the end of
/// `functions`.
pub(super) fn start(tables: &Tables, functions: &mut Vec<Function>) -> Result<usize, Error> {
    let name = tables.world.start;
    let index = match tables.functions.of(tables.world.own, name) {
        Some(Callee::Function(index)) => index,
        // A function that takes a value of a type with `T` is a template.
        Some(Callee::Template(template)) => {
            let pos = tables.templates[template].source.pos;
            return Err(takes_values(name, pos));
        }
        None if name == MAIN => {
            return Err(Error::new(
                "no `main` function, a program starts in `main { }`",
            ));
        }
        None => {
            return Err(Error::new(format!(
                "no function `{name}` to run, the program has none of that name"
            )));
        }
    };
    let source = tables.sources[index];
    if !source.params.is_empty() {
        return Err(takes_values(name, source.pos));
    }
    let gives = tables.signatures[index].result;
    if name == MAIN {
        if let Some(result) = &source.result {
            return Err(Error::at(
                source.pos,
                format!("`main` gives no value, remove `-> {}`", result.name),
            ));
        }
        if gives != Type::Unit {
            let tail = source.body.code().and_then(|body| body.tail.as_ref());
            let pos = tail.map_or(source.pos, |tail| tail.pos);
            return Err(Error::at(
                pos,
                "`main` gives no value, end this line with `;`",
            ));
        }
        return Ok(index);
    }
    if gives == Type::Unit {
        return Ok(index);
    }
    let call = Expr {
        kind: ExprKind::Call {
            function: index,
            args: Vec::new(),
            changed: None,
        },
        ty: gives,
    };
    let print = Expr {
        kind: ExprKind::Print(Box::new(call)),
        ty: Type::Unit,
    };
    functions.push(Function {
        symbol: PRINTS.to_string(),
        pos: source.pos,
        locals: Vec::new(),
        params: 0,
        result: Type::Unit,
        changing: false,
        body: Some(Block {
            steps: Vec::new(),
            tail: Some(Box::new(print)),
        }),
        ready: false,
        shared: false,
        captures: None,
        foreign: None,
        on_use: false,
    });
    Ok(functions.len() - 1)
}

/// The error for a function that takes values, which a program cannot
/// start in.
fn takes_values(name: &str, pos: Pos) -> Error {
    let message = if name == MAIN {
        "`main` takes no parameters".to_string()
    } else {
        format!("`{name}` takes values, only a function that takes none can run")
    };
    Error::at(pos, message)
}

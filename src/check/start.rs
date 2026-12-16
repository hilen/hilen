//! The function a program starts in: `main`, or any function that takes
//! no value, which `hl run` names after the file. And the tests, which
//! `hl test` runs.

use super::{Tables, names::MAIN, template::Callee, texts::BYTE};
use crate::{
    error::{Error, Pos},
    typed::{Block, Expr, ExprKind, Function, Out, Statement, Test, Type},
};

/// The symbol of the function that prints what the function a program
/// starts in gives. No name of a program has the prefix of a symbol.
const PRINTS: &str = "hilen_start";

/// The place in `functions` of the function the program runs. A function
/// that gives a value gets one that prints the value, put at the end of
/// `functions`. A test that `hl run` names, for the run button of an
/// editor, gets one that runs it and then prints `ok` and its name.
pub(super) fn start(tables: &Tables, functions: &mut Vec<Function>) -> Result<usize, Error> {
    let name = tables.world.start;
    let index = match tables.functions.of(tables.world.own, name) {
        Some(Callee::Function(index)) => index,
        // A function that takes a value of a type with `T` is a template.
        Some(Callee::Template(template)) => {
            let pos = tables.templates[template].source.pos;
            return Err(takes_values(name, pos));
        }
        None => {
            let named = |at: &usize| tables.sources[*at].name == name;
            if let Some(test) = tables.tests.iter().copied().find(named) {
                let call = Statement::Run(Expr {
                    kind: ExprKind::Call {
                        function: test,
                        args: Vec::new(),
                        changed: None,
                    },
                    ty: Type::Unit,
                });
                let passed = Expr {
                    kind: ExprKind::PrintText(format!("ok {name}"), Out::Stdout),
                    ty: Type::Unit,
                };
                let body = Block {
                    drops: Vec::new(),
                    lines: None,
                    steps: vec![call],
                    tail: Some(Box::new(passed)),
                };
                functions.push(starter(tables.sources[test].pos, body));
                return Ok(functions.len() - 1);
            }
            if name == MAIN {
                return Err(Error::new(
                    "no `main` function, a program starts in `main { }`",
                ));
            }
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
        if matches!(gives, Type::Unit | BYTE) {
            return Ok(index);
        }
        if let Some(result) = &source.result {
            return Err(Error::at(
                source.pos,
                format!(
                    "`main` can only give `Void` or a `U8` exit code, remove `-> {}`",
                    result.name
                ),
            ));
        }
        let tail = source.body.code().and_then(|body| body.tail.as_ref());
        let pos = tail.map_or(source.pos, |tail| tail.pos);
        return Err(Error::at(
            pos,
            "`main` can only give a `U8` exit code, end this line with `;` to discard the value",
        ));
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
        kind: ExprKind::Print(Box::new(call), Out::Stdout),
        ty: Type::Unit,
    };
    let body = Block {
        drops: Vec::new(),
        lines: None,
        steps: Vec::new(),
        tail: Some(Box::new(print)),
    };
    functions.push(starter(source.pos, body));
    Ok(functions.len() - 1)
}

/// The function a program starts in that is no function of the source.
fn starter(pos: Pos, body: Block) -> Function {
    Function {
        symbol: PRINTS.to_string(),
        label: None,
        pos,
        locals: Vec::new(),
        names: Vec::new(),
        params: 0,
        changed_params: Vec::new(),
        taking: Vec::new(),
        lent: Vec::new(),
        dropped: Vec::new(),
        result: Type::Unit,
        method_of: None,
        struct_method: false,
        changing: false,
        body: Some(body),
        ready: false,
        shared: false,
        captures: None,
        foreign: None,
        import_c: None,
        asynchronous: false,
        on_use: false,
    }
}

/// The tests of the build in the order of the source, each with the place
/// of its code. A test gives no value.
pub(super) fn tests(tables: &Tables) -> Result<Vec<Test>, Error> {
    let mut tests = Vec::with_capacity(tables.tests.len());
    for &index in &tables.tests {
        let source = tables.sources[index];
        if tables.signatures[index].result != Type::Unit {
            let tail = source.body.code().and_then(|body| body.tail.as_ref());
            let pos = tail.map_or(source.pos, |tail| tail.pos);
            return Err(Error::at(
                pos,
                "a test gives no value, end this line with `;`",
            ));
        }
        tests.push(Test {
            name: source.name.clone(),
            function: index,
        });
    }
    Ok(tests)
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

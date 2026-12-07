use std::collections::{HashMap, HashSet};

use crate::{
    ast::{Expr, ExprKind, Function, Program, Type},
    error::Error,
};

pub const PRINT: &str = "print";

struct Signature {
    params: usize,
    result: Type,
}

pub fn check(program: &Program) -> Result<(), Error> {
    let print = Signature {
        params: 1,
        result: Type::Unit,
    };
    let mut signatures = HashMap::from([(PRINT, print)]);
    for function in &program.functions {
        if function.name == PRINT {
            return Err(Error::at(
                function.pos,
                "`print` is built in and cannot be defined",
            ));
        }
        let signature = Signature {
            params: function.params.len(),
            result: function.result,
        };
        if signatures
            .insert(function.name.as_str(), signature)
            .is_some()
        {
            return Err(Error::at(
                function.pos,
                format!("function `{}` is defined twice", function.name),
            ));
        }
    }
    for function in &program.functions {
        check_function(function, &signatures)?;
    }
    check_main(program)
}

fn check_main(program: &Program) -> Result<(), Error> {
    let Some(main) = program
        .functions
        .iter()
        .find(|function| function.name == "main")
    else {
        return Err(Error::new(
            "no `main` function, a program starts in `fn main()`",
        ));
    };
    if !main.params.is_empty() {
        return Err(Error::at(main.pos, "`main` takes no parameters"));
    }
    if main.result == Type::Real {
        return Err(Error::at(
            main.pos,
            "`main` gives no value, remove `-> Real`",
        ));
    }
    Ok(())
}

fn check_function(function: &Function, signatures: &HashMap<&str, Signature>) -> Result<(), Error> {
    let mut params = HashSet::new();
    for param in &function.params {
        if !params.insert(param.name.as_str()) {
            return Err(Error::at(
                param.pos,
                format!("parameter `{}` is used twice", param.name),
            ));
        }
    }
    let scope = Scope { params, signatures };
    for statement in &function.body.statements {
        scope.type_of(statement)?;
    }
    let name = &function.name;
    let Some(tail) = &function.body.tail else {
        return match function.result {
            Type::Unit => Ok(()),
            Type::Real => Err(Error::at(
                function.body.end,
                format!("`{name}` must give a `Real`, but its body ends without a value"),
            )),
        };
    };
    match (function.result, scope.type_of(tail)?) {
        (Type::Real, Type::Unit) => Err(Error::at(
            tail.pos,
            format!("`{name}` must give a `Real`, but this call gives no value"),
        )),
        (Type::Unit, Type::Real) => Err(Error::at(
            tail.pos,
            format!("`{name}` gives no value, end this line with `;` or add `-> Real`"),
        )),
        (Type::Real, Type::Real) | (Type::Unit, Type::Unit) => Ok(()),
    }
}

struct Scope<'a> {
    params: HashSet<&'a str>,
    signatures: &'a HashMap<&'a str, Signature>,
}

impl Scope<'_> {
    fn type_of(&self, expr: &Expr) -> Result<Type, Error> {
        match &expr.kind {
            ExprKind::Number(_) => Ok(Type::Real),
            ExprKind::Variable(name) => {
                if self.params.contains(name.as_str()) {
                    Ok(Type::Real)
                } else {
                    Err(Error::at(expr.pos, format!("unknown variable `{name}`")))
                }
            }
            ExprKind::Negate(inner) => {
                self.real(inner)?;
                Ok(Type::Real)
            }
            ExprKind::Binary { left, right, .. } => {
                self.real(left)?;
                self.real(right)?;
                Ok(Type::Real)
            }
            ExprKind::Call { name, args } => {
                let Some(signature) = self.signatures.get(name.as_str()) else {
                    return Err(Error::at(expr.pos, format!("unknown function `{name}`")));
                };
                if args.len() != signature.params {
                    return Err(Error::at(
                        expr.pos,
                        format!(
                            "wrong number of arguments for `{name}`: {} needed, {} given",
                            signature.params,
                            args.len()
                        ),
                    ));
                }
                for arg in args {
                    self.real(arg)?;
                }
                Ok(signature.result)
            }
        }
    }

    fn real(&self, expr: &Expr) -> Result<(), Error> {
        match self.type_of(expr)? {
            Type::Real => Ok(()),
            Type::Unit => Err(Error::at(
                expr.pos,
                "this call gives no value, but a number is needed here",
            )),
        }
    }
}

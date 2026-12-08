//! The body of 1 function: its locals and the statements of its blocks.

use super::{Signature, Tables, resolve};
use crate::{
    ast::{self, BinaryOp, Block, ExprKind as Source, Statement},
    error::{Error, Pos},
    typed::{self, Function, Place, Statement as Step, Type},
};

/// How a local came to be, which says if it may change.
#[derive(Clone, Copy)]
pub(super) enum Kind {
    Constant,
    Variable,
    Parameter,
    /// The struct of a method.
    SelfValue,
}

pub(super) struct Local<'a> {
    pub(super) name: &'a str,
    pub(super) ty: Type,
    pub(super) kind: Kind,
}

pub(super) struct Scope<'a> {
    pub(super) tables: &'a Tables<'a>,
    pub(super) signature: &'a Signature<'a>,
    /// Every local of the function: the parameters, then each `let` and
    /// `var` the body has reached. In a method the first one is `self`.
    pub(super) locals: Vec<Local<'a>>,
    /// The locals a name can mean at this point, by their place in
    /// `locals`. The end of a block takes away what the block declared.
    pub(super) visible: Vec<usize>,
    /// Where the body first changes the struct of its method.
    pub(super) changes: Option<Pos>,
    /// The code is the value of a constant. It is put in at every use of
    /// the constant, so it has no locals of its own.
    constant: bool,
}

/// The checked function, and where its body first changes the struct of
/// its method, if it does.
pub(super) fn function<'a>(
    tables: &'a Tables<'a>,
    index: usize,
    source: &'a ast::Function,
) -> Result<(Function, Option<Pos>), Error> {
    let signature = &tables.signatures[index];
    let mut scope = Scope::new(tables, signature, false);
    if let Some(owner) = signature.owner {
        // A number is no place a method can change, so its `self` is like
        // a parameter.
        let kind = match owner {
            Type::Struct(_) => Kind::SelfValue,
            Type::Real | Type::Unit => Kind::Parameter,
        };
        scope.declare("self", owner, kind);
    }
    for (param, ty) in source.params.iter().zip(&signature.params) {
        scope.declare(&param.name, *ty, Kind::Parameter);
    }
    let params = scope.locals.len();
    let body = match &source.body {
        Some(block) => {
            let body = scope.block(block)?;
            scope.result(&body, block)?;
            Some(body)
        }
        None => None,
    };
    let function = Function {
        symbol: symbol(tables, signature, source),
        locals: scope.locals.iter().map(|local| local.ty).collect(),
        params,
        result: signature.result,
        changing: scope.changes.is_some(),
        body,
    };
    Ok((function, scope.changes))
}

/// The type of the value of a constant.
pub(super) fn constant<'a>(
    tables: &'a Tables<'a>,
    signature: &'a Signature<'a>,
    source: &'a ast::Constant,
) -> Result<Type, Error> {
    let mut scope = Scope::new(tables, signature, true);
    let found = scope.value(&source.value)?;
    if let Some(ty) = &source.ty {
        let wanted = resolve(&tables.struct_names, ty)?;
        if wanted != found.ty {
            return Err(scope.declared_as(&source.name, wanted, found.ty, source.value.pos));
        }
    }
    Ok(found.ty)
}

/// The name of a function in the object file.
fn symbol(tables: &Tables, signature: &Signature, source: &ast::Function) -> String {
    let name = &source.name;
    if source.body.is_none() {
        return name.clone();
    }
    let Some(owner) = signature.owner else {
        // The prefix keeps a function named like a C library one, `exit` or `pow`,
        // from taking the place of that one at link time.
        return format!("math_fn_{name}");
    };
    let owner = tables.type_name(owner);
    // No name of a program has a `.`, so no function can take these symbols.
    match (BinaryOp::of_sign(name), signature.params.first()) {
        (Some(op), Some(right)) => {
            format!("math_op_{owner}.{}.{}", op.word(), tables.type_name(*right))
        }
        (Some(_), None) => format!("math_op_{owner}.neg"),
        (None, _) => format!("math_fn_{owner}.{name}"),
    }
}

impl<'a> Scope<'a> {
    pub(super) fn new(
        tables: &'a Tables<'a>,
        signature: &'a Signature<'a>,
        constant: bool,
    ) -> Self {
        Self {
            tables,
            signature,
            locals: Vec::new(),
            visible: Vec::new(),
            changes: None,
            constant,
        }
    }

    /// A new local, which a name can mean from here on.
    fn declare(&mut self, name: &'a str, ty: Type, kind: Kind) -> usize {
        let index = self.locals.len();
        self.locals.push(Local { name, ty, kind });
        self.visible.push(index);
        index
    }

    /// The local a name means at this point.
    pub(super) fn find(&self, name: &str) -> Option<usize> {
        self.visible
            .iter()
            .copied()
            .find(|index| self.locals[*index].name == name)
    }

    /// The statements of a `{ }` and the value it ends with. What the
    /// block declares is known only inside it.
    pub(super) fn block(&mut self, block: &'a Block) -> Result<typed::Block, Error> {
        let outer = self.visible.len();
        let mut steps = Vec::with_capacity(block.statements.len());
        for statement in &block.statements {
            steps.push(self.statement(statement)?);
        }
        let tail = match &block.tail {
            Some(tail) => Some(Box::new(self.expr(tail)?)),
            None => None,
        };
        self.visible.truncate(outer);
        Ok(typed::Block { steps, tail })
    }

    fn statement(&mut self, statement: &'a Statement) -> Result<Step, Error> {
        match statement {
            Statement::Declare {
                mutable,
                name,
                pos,
                ty,
                value,
            } => {
                if self.constant {
                    return Err(Error::at(
                        *pos,
                        "the value of a constant cannot declare a name",
                    ));
                }
                let found = self.value(value)?;
                if let Some(ty) = ty {
                    let wanted = resolve(&self.tables.struct_names, ty)?;
                    if wanted != found.ty {
                        return Err(self.declared_as(name, wanted, found.ty, value.pos));
                    }
                }
                if self.find(name).is_some() {
                    return Err(Error::at(
                        *pos,
                        format!("`{name}` is already defined in this function"),
                    ));
                }
                let kind = if *mutable {
                    Kind::Variable
                } else {
                    Kind::Constant
                };
                let place = Place {
                    local: self.declare(name, found.ty, kind),
                    reals: 0..self.size(found.ty),
                };
                Ok(Step::Set {
                    place,
                    value: found,
                })
            }
            Statement::Assign { target, pos, value } => {
                let old = self.expr(target)?;
                let Some(place) = self.place(&old) else {
                    return Err(Error::at(
                        *pos,
                        "only a `var` or a field of it can get a new value",
                    ));
                };
                if let Some((name, kind)) = self.fixed(&place, target.pos) {
                    let problem = match kind {
                        Kind::Constant => {
                            format!("`{name}` is a constant, declare it with `var` to change it")
                        }
                        Kind::Parameter | Kind::Variable | Kind::SelfValue => {
                            format!("`{name}` is a parameter and cannot change")
                        }
                    };
                    return Err(Error::at(target.pos, problem));
                }
                let value = self.typed(value, old.ty)?;
                Ok(Step::Set { place, value })
            }
            Statement::Expr(expr) => Ok(Step::Run(self.expr(expr)?)),
            Statement::Branch(expr) => {
                let value = self.expr(expr)?;
                if value.ty != Type::Unit {
                    return Err(Error::at(
                        expr.pos,
                        "this `if` gives a value that nothing takes, end it with `;`",
                    ));
                }
                Ok(Step::Run(value))
            }
        }
    }

    /// The value a body ends with has to fit the result of its function.
    fn result(&self, body: &typed::Block, source: &Block) -> Result<(), Error> {
        let name = self.signature.name;
        let wanted = self.signature.result;
        let found = body.ty();
        if wanted == found {
            return Ok(());
        }
        let Some(tail) = &source.tail else {
            return Err(Error::at(
                source.end,
                format!(
                    "`{name}` must give a `{}`, but its body ends without a value",
                    self.type_name(wanted)
                ),
            ));
        };
        let problem = match (wanted, found) {
            (Type::Unit, found) => format!(
                "`{name}` gives no value, end this line with `;` or add `-> {}`",
                self.type_name(found)
            ),
            (wanted, Type::Unit) => {
                let what = match tail.kind {
                    Source::If { .. } => "`if`",
                    _ => "call",
                };
                format!(
                    "`{name}` must give a `{}`, but this {what} gives no value",
                    self.type_name(wanted)
                )
            }
            (wanted, found) => format!(
                "`{name}` must give a `{}`, but this is {}",
                self.type_name(wanted),
                self.a(found)
            ),
        };
        Err(Error::at(tail.pos, problem))
    }

    /// The error for a value that is not of the type its name is declared as.
    fn declared_as(&self, name: &str, wanted: Type, found: Type, pos: Pos) -> Error {
        Error::at(
            pos,
            format!(
                "`{name}` is declared as {}, but this is {}",
                self.a(wanted),
                self.a(found)
            ),
        )
    }
}

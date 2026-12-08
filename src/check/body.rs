//! The body of 1 function: its locals and the type of every value in it.

use std::cell::Cell;

use super::{PRINT, Signature, Tables, resolve};
use crate::{
    ast::{self, Block, ExprKind as Source, FieldInit, REAL, Statement},
    error::{Error, Pos},
    typed::{Expr, ExprKind, Function, Place, Statement as Step, Type, part, size},
};

/// How a local came to be, which says if it may change.
enum Kind {
    Constant,
    Variable,
    Parameter,
    /// The struct of a method.
    SelfValue,
}

struct Local<'a> {
    name: &'a str,
    ty: Type,
    kind: Kind,
}

struct Scope<'a> {
    tables: &'a Tables<'a>,
    signature: &'a Signature<'a>,
    /// The parameters, then each `let` and `var` the body has reached. In
    /// a method the first one is `self`.
    locals: Vec<Local<'a>>,
    /// Where the body first changes the struct of its method.
    changes: Cell<Option<Pos>>,
}

/// The checked function, and where its body first changes the struct of
/// its method, if it does.
pub(super) fn function<'a>(
    tables: &'a Tables<'a>,
    index: usize,
    source: &'a ast::Function,
) -> Result<(Function, Option<Pos>), Error> {
    let signature = &tables.signatures[index];
    let mut locals = Vec::new();
    let symbol = match signature.owner {
        Some(owner) => {
            locals.push(Local {
                name: "self",
                ty: Type::Struct(owner),
                kind: Kind::SelfValue,
            });
            // No name of a program has a `.`, so no function can take this symbol.
            format!("math_fn_{}.{}", tables.structs[owner].name, source.name)
        }
        // The prefix keeps a function named like a C library one, `exit` or `pow`,
        // from taking the place of that one at link time.
        None => format!("math_fn_{}", source.name),
    };
    for (param, ty) in source.params.iter().zip(&signature.params) {
        locals.push(Local {
            name: &param.name,
            ty: *ty,
            kind: Kind::Parameter,
        });
    }
    let params = locals.len();
    let mut scope = Scope {
        tables,
        signature,
        locals,
        changes: Cell::new(None),
    };
    let mut body = Vec::with_capacity(source.body.statements.len());
    for statement in &source.body.statements {
        body.push(scope.statement(statement)?);
    }
    let tail = scope.tail(&source.body)?;
    let changes = scope.changes.get();
    let function = Function {
        symbol,
        locals: scope.locals.iter().map(|local| local.ty).collect(),
        params,
        result: signature.result,
        changing: changes.is_some(),
        body,
        tail,
    };
    Ok((function, changes))
}

fn real(kind: ExprKind) -> Expr {
    Expr {
        kind,
        ty: Type::Real,
    }
}

fn wrong_count(name: &str, needed: usize, given: usize, pos: Pos) -> Error {
    Error::at(
        pos,
        format!("wrong number of arguments for `{name}`: {needed} needed, {given} given"),
    )
}

impl<'a> Scope<'a> {
    fn statement(&mut self, statement: &'a Statement) -> Result<Step, Error> {
        match statement {
            Statement::Declare {
                mutable,
                name,
                pos,
                ty,
                value,
            } => {
                let found = self.value(value)?;
                if let Some(ty) = ty {
                    let wanted = resolve(&self.tables.struct_names, ty)?;
                    if wanted != found.ty {
                        return Err(Error::at(
                            value.pos,
                            format!(
                                "`{name}` is declared as {}, but this is {}",
                                self.a(wanted),
                                self.a(found.ty)
                            ),
                        ));
                    }
                }
                if self.locals.iter().any(|local| local.name == name) {
                    return Err(Error::at(
                        *pos,
                        format!("`{name}` is already defined in this function"),
                    ));
                }
                let place = Place {
                    local: self.locals.len(),
                    reals: 0..self.size(found.ty),
                };
                let kind = if *mutable {
                    Kind::Variable
                } else {
                    Kind::Constant
                };
                self.locals.push(Local {
                    name,
                    ty: found.ty,
                    kind,
                });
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
                if let Some(fixed) = self.fixed(&place, target.pos) {
                    let name = fixed.name;
                    let problem = match fixed.kind {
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
        }
    }

    /// The value a body ends with, which has to fit the result of its function.
    fn tail(&self, body: &Block) -> Result<Option<Expr>, Error> {
        let name = self.signature.name;
        let wanted = self.signature.result;
        let Some(tail) = &body.tail else {
            return match wanted {
                Type::Unit => Ok(None),
                Type::Real | Type::Struct(_) => Err(Error::at(
                    body.end,
                    format!(
                        "`{name}` must give a `{}`, but its body ends without a value",
                        self.type_name(wanted)
                    ),
                )),
            };
        };
        let value = self.expr(tail)?;
        let problem = match (wanted, value.ty) {
            (wanted, found) if wanted == found => return Ok(Some(value)),
            (Type::Unit, found) => format!(
                "`{name}` gives no value, end this line with `;` or add `-> {}`",
                self.type_name(found)
            ),
            (wanted, Type::Unit) => format!(
                "`{name}` must give a `{}`, but this call gives no value",
                self.type_name(wanted)
            ),
            (wanted, found) => format!(
                "`{name}` must give a `{}`, but this is {}",
                self.type_name(wanted),
                self.a(found)
            ),
        };
        Err(Error::at(tail.pos, problem))
    }

    fn expr(&self, source: &ast::Expr) -> Result<Expr, Error> {
        let pos = source.pos;
        match &source.kind {
            Source::Number(number) => Ok(real(ExprKind::Number(*number))),
            Source::Variable(name) => self.variable(name, pos),
            Source::SelfValue => match self.signature.owner {
                Some(_) => Ok(self.local(0)),
                None => Err(Error::at(pos, "`self` is only known inside a method")),
            },
            Source::Negate(inner) => {
                let inner = Box::new(self.typed(inner, Type::Real)?);
                Ok(real(ExprKind::Negate(inner)))
            }
            Source::Binary { op, left, right } => {
                let left = Box::new(self.typed(left, Type::Real)?);
                let right = Box::new(self.typed(right, Type::Real)?);
                Ok(real(ExprKind::Binary {
                    op: *op,
                    left,
                    right,
                }))
            }
            Source::Call { name, args } => self.call(name, args, pos),
            Source::Field { base, name } => self.field(self.expr(base)?, name, pos),
            Source::MethodCall { base, name, args } => {
                let value = self.expr(base)?;
                let owner = match value.ty {
                    Type::Struct(owner) => owner,
                    Type::Real => return Err(Error::at(pos, "a number has no methods")),
                    Type::Unit => {
                        return Err(Error::at(
                            pos,
                            "this call gives no value, so it has no methods",
                        ));
                    }
                };
                let Some(&function) = self.tables.methods.get(&(owner, name.as_str())) else {
                    return Err(Error::at(
                        pos,
                        format!(
                            "`{}` has no method `{name}`",
                            self.tables.structs[owner].name
                        ),
                    ));
                };
                self.invoke(function, Some(value), args, pos)
            }
            Source::Literal { name, fields } => self.literal(name, fields, pos),
        }
    }

    /// A value of 1 given type.
    fn typed(&self, source: &ast::Expr, wanted: Type) -> Result<Expr, Error> {
        let found = self.expr(source)?;
        if found.ty == wanted {
            return Ok(found);
        }
        let wanted = self.a(wanted);
        let problem = match found.ty {
            Type::Unit => format!("this call gives no value, but {wanted} is needed here"),
            Type::Real | Type::Struct(_) => {
                format!("{wanted} is needed here, but this is {}", self.a(found.ty))
            }
        };
        Err(Error::at(source.pos, problem))
    }

    /// A value of any type, where a call that gives none is a mistake.
    fn value(&self, source: &ast::Expr) -> Result<Expr, Error> {
        let found = self.expr(source)?;
        match found.ty {
            Type::Real | Type::Struct(_) => Ok(found),
            Type::Unit => Err(Error::at(
                source.pos,
                "this call gives no value, but a value is needed here",
            )),
        }
    }

    fn local(&self, index: usize) -> Expr {
        Expr {
            kind: ExprKind::Local(index),
            ty: self.locals[index].ty,
        }
    }

    /// A bare name: a local, or inside a method a field of its struct. A
    /// local comes first, like in C++.
    fn variable(&self, name: &str, pos: Pos) -> Result<Expr, Error> {
        if let Some(index) = self.locals.iter().position(|local| local.name == name) {
            return Ok(self.local(index));
        }
        if let Some(owner) = self.signature.owner {
            let fields = &self.tables.structs[owner].fields;
            if fields.iter().any(|field| field.name == name) {
                return self.field(self.local(0), name, pos);
            }
        }
        Err(Error::at(pos, format!("unknown variable `{name}`")))
    }

    fn field(&self, base: Expr, name: &str, pos: Pos) -> Result<Expr, Error> {
        let structs = &self.tables.structs;
        let owner = match base.ty {
            Type::Struct(owner) => owner,
            Type::Real => return Err(Error::at(pos, "a number has no fields")),
            Type::Unit => {
                return Err(Error::at(
                    pos,
                    "this call gives no value, so it has no fields",
                ));
            }
        };
        let fields = &structs[owner].fields;
        let Some(index) = fields.iter().position(|field| field.name == name) else {
            return Err(Error::at(
                pos,
                format!("`{}` has no field `{name}`", structs[owner].name),
            ));
        };
        Ok(Expr {
            kind: ExprKind::Part {
                base: Box::new(base),
                reals: part(structs, owner, index),
            },
            ty: fields[index].ty,
        })
    }

    /// A call with no value in front of it.
    fn call(&self, name: &str, args: &[ast::Expr], pos: Pos) -> Result<Expr, Error> {
        if name == PRINT {
            let [arg] = args else {
                return Err(wrong_count(name, 1, args.len(), pos));
            };
            return Ok(Expr {
                kind: ExprKind::Print(Box::new(self.value(arg)?)),
                ty: Type::Unit,
            });
        }
        // Inside a method a bare call is first a method of the same
        // struct, like in C++.
        if let Some(owner) = self.signature.owner
            && let Some(&function) = self.tables.methods.get(&(owner, name))
        {
            return self.invoke(function, Some(self.local(0)), args, pos);
        }
        match self.tables.functions.get(name) {
            Some(&function) => self.invoke(function, None, args, pos),
            None => Err(Error::at(pos, format!("unknown function `{name}`"))),
        }
    }

    /// A call of a function this program defines. `receiver` is the
    /// struct a method is called on.
    fn invoke(
        &self,
        function: usize,
        receiver: Option<Expr>,
        args: &[ast::Expr],
        pos: Pos,
    ) -> Result<Expr, Error> {
        let signature = &self.tables.signatures[function];
        let name = signature.name;
        if args.len() != signature.params.len() {
            return Err(wrong_count(name, signature.params.len(), args.len(), pos));
        }
        let mut values = Vec::with_capacity(args.len() + 1);
        let mut changed = None;
        if let Some(receiver) = receiver {
            if let Some(change) = signature.changes {
                // The method has no mark that says it changes its struct,
                // so the message names the line that does.
                let why = format!("`{name}` changes its struct in line {}", change.line);
                let Some(place) = self.place(&receiver) else {
                    return Err(Error::at(
                        pos,
                        format!("{why} and can only be called on a `var`"),
                    ));
                };
                if let Some(fixed) = self.fixed(&place, pos) {
                    let fixed_name = fixed.name;
                    let problem = match fixed.kind {
                        Kind::Constant => format!("{why}, so `{fixed_name}` has to be a `var`"),
                        Kind::Parameter | Kind::Variable | Kind::SelfValue => {
                            format!("{why}, and `{fixed_name}` is a parameter, which cannot change")
                        }
                    };
                    return Err(Error::at(pos, problem));
                }
                changed = Some(place);
            }
            values.push(receiver);
        }
        for (arg, wanted) in args.iter().zip(&signature.params) {
            values.push(self.typed(arg, *wanted)?);
        }
        Ok(Expr {
            kind: ExprKind::Call {
                function,
                args: values,
                changed,
            },
            ty: signature.result,
        })
    }

    fn literal(&self, name: &str, inits: &[FieldInit], pos: Pos) -> Result<Expr, Error> {
        let structs = &self.tables.structs;
        let Some(&owner) = self.tables.struct_names.get(name) else {
            return Err(Error::at(pos, format!("unknown struct `{name}`")));
        };
        let fields = &structs[owner].fields;
        let mut given = vec![false; fields.len()];
        let mut values = Vec::with_capacity(inits.len());
        for init in inits {
            let Some(index) = fields.iter().position(|field| field.name == init.name) else {
                return Err(Error::at(
                    init.pos,
                    format!("`{name}` has no field `{}`", init.name),
                ));
            };
            if given[index] {
                return Err(Error::at(
                    init.pos,
                    format!("field `{}` is given twice", init.name),
                ));
            }
            given[index] = true;
            let value = self.typed(&init.value, fields[index].ty)?;
            values.push((part(structs, owner, index).start, value));
        }
        if let Some(missing) = given.iter().position(|given| !given) {
            return Err(Error::at(
                pos,
                format!("missing field `{}` of `{name}`", fields[missing].name),
            ));
        }
        Ok(Expr {
            kind: ExprKind::Literal(values),
            ty: Type::Struct(owner),
        })
    }

    /// Where a value lives, when it is a local or a field inside one.
    fn place(&self, expr: &Expr) -> Option<Place> {
        match &expr.kind {
            ExprKind::Local(local) => Some(Place {
                local: *local,
                reals: 0..self.size(expr.ty),
            }),
            ExprKind::Part { base, reals } => {
                let outer = self.place(base)?;
                let start = outer.reals.start;
                Some(Place {
                    local: outer.local,
                    reals: start + reals.start..start + reals.end,
                })
            }
            _ => None,
        }
    }

    /// The local of a place, when that local must stay as it is. A change
    /// of `self` is allowed and noted: it makes the method a changing one.
    fn fixed(&self, place: &Place, pos: Pos) -> Option<&Local<'a>> {
        let local = &self.locals[place.local];
        match local.kind {
            Kind::Variable => None,
            Kind::SelfValue => {
                if self.changes.get().is_none() {
                    self.changes.set(Some(pos));
                }
                None
            }
            Kind::Constant | Kind::Parameter => Some(local),
        }
    }

    fn size(&self, ty: Type) -> usize {
        size(&self.tables.structs, ty)
    }

    fn type_name(&self, ty: Type) -> &str {
        match ty {
            Type::Real => REAL,
            Type::Struct(index) => &self.tables.structs[index].name,
            Type::Unit => "no value",
        }
    }

    /// A type as a message names a value of it.
    fn a(&self, ty: Type) -> String {
        match ty {
            Type::Real => "a number".to_string(),
            Type::Struct(_) => format!("a `{}`", self.type_name(ty)),
            Type::Unit => "no value".to_string(),
        }
    }
}

//! The calls of a body: a function, a method, and a sign that a method
//! gives its meaning to.

use super::{
    Operator, PRINT,
    body::{Kind, Scope},
    expr::real,
};
use crate::{
    ast::{self, BinaryOp},
    error::{Error, Pos},
    typed::{Expr, ExprKind, Type},
};

fn wrong_count(name: &str, needed: usize, given: usize, pos: Pos) -> Error {
    Error::at(
        pos,
        format!("wrong number of arguments for `{name}`: {needed} needed, {given} given"),
    )
}

impl<'a> Scope<'a> {
    /// A call with no value in front of it.
    pub(super) fn call(
        &mut self,
        name: &str,
        args: &'a [ast::Expr],
        pos: Pos,
    ) -> Result<Expr, Error> {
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
        // struct, like in C++. A function of the same name takes the call
        // when only its count of values fits, so `exp(r)` inside a method
        // `exp()` is the function.
        if let Some(Type::Struct(owner)) = self.signature.owner
            && let Some(&function) = self.tables.methods.get(&(owner, name))
        {
            let fits = self.tables.signatures[function].params.len() == args.len();
            if fits || !self.tables.functions.contains_key(name) {
                let receiver = self.local(0);
                return self.invoke(function, Some(receiver), args, pos);
            }
        }
        match self.tables.functions.get(name) {
            Some(&function) => self.invoke(function, None, args, pos),
            None => Err(Error::at(pos, format!("unknown function `{name}`"))),
        }
    }

    pub(super) fn method_call(
        &mut self,
        base: &'a ast::Expr,
        name: &str,
        args: &'a [ast::Expr],
        pos: Pos,
    ) -> Result<Expr, Error> {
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
        let Some(&function) = self.tables.methods.get(&(owner, name)) else {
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

    /// A sign between 2 values. 2 numbers are computed at once, any other
    /// pair of types calls the method that gives the sign its meaning.
    pub(super) fn binary(
        &mut self,
        op: BinaryOp,
        left: &'a ast::Expr,
        right: &'a ast::Expr,
        pos: Pos,
    ) -> Result<Expr, Error> {
        let left = self.operand(left)?;
        let right = self.operand(right)?;
        if left.ty == Type::Real && right.ty == Type::Real {
            return Ok(real(ExprKind::Binary {
                op,
                left: Box::new(left),
                right: Box::new(right),
            }));
        }
        let key = (left.ty, Operator::Binary(op, right.ty));
        match self.tables.operators.get(&key) {
            Some(&function) => self.invoke_values(function, Some(left), vec![right], pos),
            None => Err(Error::at(
                pos,
                format!(
                    "`{}` is not defined for {} and {}",
                    op.sign(),
                    self.a(left.ty),
                    self.a(right.ty)
                ),
            )),
        }
    }

    /// A minus in front of a value.
    pub(super) fn negate(&mut self, inner: &'a ast::Expr, pos: Pos) -> Result<Expr, Error> {
        let value = self.operand(inner)?;
        if value.ty == Type::Real {
            return Ok(real(ExprKind::Negate(Box::new(value))));
        }
        match self.tables.operators.get(&(value.ty, Operator::Negate)) {
            Some(&function) => self.invoke_values(function, Some(value), Vec::new(), pos),
            None => Err(Error::at(
                pos,
                format!("`-` is not defined for {}", self.a(value.ty)),
            )),
        }
    }

    /// A value a sign works on.
    fn operand(&mut self, source: &'a ast::Expr) -> Result<Expr, Error> {
        let found = self.expr(source)?;
        match found.ty {
            Type::Real | Type::Struct(_) => Ok(found),
            Type::Unit => Err(Error::at(
                source.pos,
                "this call gives no value, but a number is needed here",
            )),
        }
    }

    /// A call of a function this program defines. `receiver` is the
    /// value a method is called on.
    pub(super) fn invoke(
        &mut self,
        function: usize,
        receiver: Option<Expr>,
        args: &'a [ast::Expr],
        pos: Pos,
    ) -> Result<Expr, Error> {
        let signature = &self.tables.signatures[function];
        if args.len() != signature.params.len() {
            return Err(wrong_count(
                signature.name,
                signature.params.len(),
                args.len(),
                pos,
            ));
        }
        let mut values = Vec::with_capacity(args.len());
        for (arg, wanted) in args.iter().zip(&signature.params) {
            values.push(self.typed(arg, *wanted)?);
        }
        self.invoke_values(function, receiver, values, pos)
    }

    /// A call whose values have their types already.
    fn invoke_values(
        &mut self,
        function: usize,
        receiver: Option<Expr>,
        values: Vec<Expr>,
        pos: Pos,
    ) -> Result<Expr, Error> {
        let signature = &self.tables.signatures[function];
        let name = signature.name;
        let mut args = Vec::with_capacity(values.len() + 1);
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
                if let Some((fixed, kind)) = self.fixed(&place, pos) {
                    let problem = match kind {
                        Kind::Constant => format!("{why}, so `{fixed}` has to be a `var`"),
                        Kind::Parameter | Kind::Variable | Kind::SelfValue => {
                            format!("{why}, and `{fixed}` is a parameter, which cannot change")
                        }
                    };
                    return Err(Error::at(pos, problem));
                }
                changed = Some(place);
            }
            args.push(receiver);
        }
        args.extend(values);
        Ok(Expr {
            kind: ExprKind::Call {
                function,
                args,
                changed,
            },
            ty: signature.result,
        })
    }
}

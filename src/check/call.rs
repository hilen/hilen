//! The calls of a body: a function, a method, and a sign that a method
//! gives its meaning to. A call that takes no value and gives one is
//! written with no `()`, like `end.length`. Any other call has them.
//!
//! A call of a template is a call of its copy for the types of the call.

use std::ptr;

use super::{
    EPRINT, Operator, PRINT,
    body::Scope,
    expr::unknown,
    names::Seen,
    random::{RANDOM, SEED},
    template::{Callee, Pattern, Want},
    texts::file_op,
};
use crate::{
    ast::{self, BOOL, BinaryOp, EXPECT},
    builtins::{SystemOp, TimeOp},
    error::{Error, Pos, Unit},
    typed::{Expr, ExprKind, Field, Out, Type},
};

pub(super) fn wrong_count(name: &str, needed: usize, given: usize, pos: Pos) -> Error {
    Error::at(
        pos,
        format!("wrong number of arguments for `{name}`: {needed} needed, {given} given"),
    )
}

impl<'a> Scope<'a> {
    /// A call with `()` and no value in front of it.
    pub(super) fn call(
        &mut self,
        name: &str,
        args: &'a [ast::Expr],
        pos: Pos,
    ) -> Result<Expr, Error> {
        if name == PRINT || name == EPRINT {
            let [arg] = args else {
                return Err(wrong_count(name, 1, args.len(), pos));
            };
            let out = if name == PRINT {
                Out::Stdout
            } else {
                Out::Stderr
            };
            if let ast::ExprKind::Text(text) = &arg.kind {
                return Ok(Expr {
                    kind: ExprKind::PrintText(text.clone(), out),
                    ty: Type::Unit,
                });
            }
            return Ok(Expr {
                kind: ExprKind::Print(Box::new(self.value(arg)?), out),
                ty: Type::Unit,
            });
        }
        // `expect` with 1 value is read by the parser on its own.
        if name == EXPECT {
            return Err(wrong_count(name, 1, args.len(), pos));
        }
        // A local that holds a function comes first, like every local.
        if let Some(local) = self.find(name)
            && matches!(self.locals[local].ty, Type::Function(_))
        {
            return self.call_value(self.local(local), name, args, pos);
        }
        // Inside a method a bare call is first a method of the same
        // struct, like in C++. A function of the same name takes the call
        // when only its count of values fits, so `exp(r)` inside a method
        // `exp` is the function.
        if let Some(Type::Struct(owner)) = self.signature.owner
            && let Some(method) = self.tables.method(owner, name)
        {
            let fits = self.tables.takes(method) == args.len();
            if fits || matches!(self.tables.function(self.unit, name), Seen::None) {
                let receiver = self.local(0);
                return self.invoke(method, Some(receiver), args, pos);
            }
        }
        if let Some(op) = file_op(name) {
            return self.file_call(op, name, args, pos);
        }
        if name == SEED {
            return self.seed(args, pos);
        }
        if name == RANDOM {
            return Err(Error::at(
                pos,
                format!("`{RANDOM}` gives a value, so it is called with no `()`"),
            ));
        }
        if let Some(op) = TimeOp::named(name) {
            return self.time_call(op, args, pos);
        }
        if let Some(op) = SystemOp::named(name) {
            return self.system_call(op, args, pos);
        }
        match self.tables.function(self.unit, name) {
            Seen::One(function) => self.invoke(function, None, args, pos),
            Seen::Many(libraries) => Err(self.tables.in_many(name, &libraries, pos)),
            Seen::None => Err(Error::at(pos, format!("unknown function `{name}`"))),
        }
    }

    /// A call with no `()`: the name of a function alone, or the name of a
    /// method behind a dot. `receiver` is the value a method is called on.
    pub(super) fn read(
        &mut self,
        callee: Callee,
        receiver: Option<Expr>,
        pos: Pos,
    ) -> Result<Expr, Error> {
        let name = self.tables.name_of(callee);
        let needed = self.tables.takes(callee);
        if needed != 0 {
            return Err(wrong_count(name, needed, 0, pos));
        }
        let function = match callee {
            Callee::Function(function) if self.tables.foreign(function) => {
                return self.foreign_call(function, &[], true, pos);
            }
            Callee::Function(function) => function,
            Callee::Template(template) => {
                match self.copy_of(template, receiver.as_ref(), &[], &[], pos)? {
                    Some(function) => function,
                    None => return Ok(unknown()),
                }
            }
        };
        if self.tables.signatures[function].result == Type::Unit {
            return Err(Error::at(
                pos,
                format!("`{name}` gives no value, so it is called with `()`"),
            ));
        }
        self.invoke_values(function, receiver, Vec::new(), pos)
    }

    /// A call of a method with `()`, like `end.move_by(3, 4)`.
    pub(super) fn method_call(
        &mut self,
        base: &'a ast::Expr,
        name: &str,
        args: &'a [ast::Expr],
        pos: Pos,
    ) -> Result<Expr, Error> {
        // A function with its library in front of it, like `geo.area(3, 4)`.
        if let Some(library) = self.library_of(base) {
            let tables = self.tables;
            let Some(function) = tables.functions.of(Unit::Library(library), name) else {
                return Err(Error::at(
                    pos,
                    format!(
                        "the library `{}` has no function `{name}`",
                        tables.world.library_name(library)
                    ),
                ));
            };
            return self.invoke(function, None, args, pos);
        }
        let value = self.expr(base)?;
        let owner = match value.ty {
            Type::Struct(owner) => owner,
            Type::Real | Type::Float32 | Type::Whole(_) | Type::Open(_) => {
                return Err(Error::at(pos, "a number has no methods"));
            }
            Type::Bool => return Err(Error::at(pos, format!("a `{BOOL}` has no methods"))),
            Type::Text => return self.text_method(value, name, args, pos),
            Type::Array(_) | Type::Dict(_) => return self.list_method(value, name, args, pos),
            Type::Function(_) => return Err(Error::at(pos, "a function has no methods")),
            Type::Handle(_) => return Err(Error::at(pos, "a handle of C has no methods")),
            Type::Unit => {
                return Err(Error::at(
                    pos,
                    "this call gives no value, so it has no methods",
                ));
            }
            // The struct is not known yet, so its method is not either.
            Type::Unknown => {
                for arg in args {
                    self.expr(arg)?;
                }
                return Ok(unknown());
            }
        };
        let Some(method) = self.tables.method(owner, name) else {
            // A field that holds a function is called like a method.
            let fields = &self.tables.structs[owner].fields;
            let held = |field: &Field| field.name == name && matches!(field.ty, Type::Function(_));
            if let Some(index) = fields.iter().position(held) {
                let function = self.field_of(value, owner, index);
                return self.call_value(function, name, args, pos);
            }
            return Err(Error::at(
                pos,
                format!("`{}` has no method `{name}`", self.type_name(value.ty)),
            ));
        };
        self.invoke(method, Some(value), args, pos)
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
        let mut left = self.operand(left)?;
        // An array written right of an array has the type of that one.
        if matches!(left.ty, Type::Array(_)) {
            self.hint = Some(left.ty);
        }
        let mut right = self.operand(right)?;
        left.ty = self.now(left.ty);
        right.ty = self.now(right.ty);
        if self.counts(left.ty) && self.counts(right.ty) {
            return self.sum(op, left, right, pos);
        }
        // A written number next to a value that is no number is of the
        // number type that has the sign with it, like the `2` of
        // `2 * point`.
        let tables = self.tables;
        if matches!(left.ty, Type::Open(_))
            && tables.settled(right.ty)
            && let Some(ty) = self.sign_owner(op, right.ty, true)
        {
            self.meet(left.ty, ty);
            left.ty = self.now(left.ty);
        }
        if matches!(right.ty, Type::Open(_))
            && tables.settled(left.ty)
            && let Some(ty) = self.sign_owner(op, left.ty, false)
        {
            self.meet(right.ty, ty);
            right.ty = self.now(right.ty);
        }
        if op == BinaryOp::Add && left.ty == Type::Text && right.ty == Type::Text {
            return Ok(self.join_texts(left, right));
        }
        if op == BinaryOp::Add
            && matches!(left.ty, Type::Array(_))
            && matches!(right.ty, Type::Array(_))
        {
            return self.join(left, right, pos);
        }
        // The method of a sign is found by both types.
        if !tables.settled(left.ty) || !tables.settled(right.ty) {
            return Ok(unknown());
        }
        let key = (left.ty, Operator::Binary(op, right.ty));
        if let Some(&function) = tables.operators.get(&key) {
            return self.invoke_values(function, Some(left), vec![right], pos);
        }
        let types = format!("{} and {}", self.a(left.ty), self.a(right.ty));
        match tables.signs(op, left.ty, Some(right.ty)).as_slice() {
            [] => Err(Error::at(
                pos,
                format!("`{}` is not defined for {types}", op.sign()),
            )),
            [template] => self.sign_copy(*template, left, vec![right], pos),
            _ => Err(Error::at(
                pos,
                format!("`{}` is defined twice for {types}", op.sign()),
            )),
        }
    }

    /// A minus in front of a value.
    pub(super) fn negate(&mut self, inner: &'a ast::Expr, pos: Pos) -> Result<Expr, Error> {
        let mut value = self.operand(inner)?;
        value.ty = self.now(value.ty);
        match value.ty {
            Type::Whole(whole) if !whole.signed => {
                return Err(Error::at(
                    pos,
                    format!(
                        "`-` is not defined for {}, which holds no number below 0",
                        self.a(value.ty)
                    ),
                ));
            }
            Type::Real | Type::Float32 | Type::Whole(_) | Type::Open(_) => {
                let ty = value.ty;
                return Ok(Expr {
                    kind: ExprKind::Negate(Box::new(value)),
                    ty,
                });
            }
            _ => {}
        }
        let tables = self.tables;
        if !tables.settled(value.ty) {
            return Ok(unknown());
        }
        if let Some(&function) = tables.operators.get(&(value.ty, Operator::Negate)) {
            return self.invoke_values(function, Some(value), Vec::new(), pos);
        }
        let ty = self.a(value.ty);
        match tables.signs(BinaryOp::Subtract, value.ty, None).as_slice() {
            [] => Err(Error::at(pos, format!("`-` is not defined for {ty}"))),
            [template] => self.sign_copy(*template, value, Vec::new(), pos),
            _ => Err(Error::at(pos, format!("`-` is defined twice for {ty}"))),
        }
    }

    /// A value a sign works on.
    fn operand(&mut self, source: &'a ast::Expr) -> Result<Expr, Error> {
        let found = self.expr(source)?;
        match found.ty {
            Type::Real
            | Type::Float32
            | Type::Whole(_)
            | Type::Bool
            | Type::Text
            | Type::Struct(_)
            | Type::Array(_)
            | Type::Dict(_)
            | Type::Function(_)
            | Type::Handle(_)
            | Type::Unknown
            | Type::Open(_) => Ok(found),
            Type::Unit => Err(Error::at(
                source.pos,
                "this call gives no value, but a number is needed here",
            )),
        }
    }

    /// A call with `()`. `receiver` is the value a method is called on.
    pub(super) fn invoke(
        &mut self,
        callee: Callee,
        receiver: Option<Expr>,
        args: &'a [ast::Expr],
        pos: Pos,
    ) -> Result<Expr, Error> {
        let tables = self.tables;
        if let Callee::Function(function) = callee
            && tables.foreign(function)
        {
            return self.foreign_call(function, args, false, pos);
        }
        let name = tables.name_of(callee);
        let needed = tables.takes(callee);
        if args.len() != needed {
            return Err(wrong_count(name, needed, args.len(), pos));
        }
        let mut values = Vec::with_capacity(args.len());
        let function = match callee {
            Callee::Function(function) => {
                for (arg, wanted) in args.iter().zip(&tables.signatures[function].params) {
                    values.push(self.typed(arg, *wanted)?);
                }
                function
            }
            Callee::Template(template) => {
                // The place of a value has a type as soon as the values
                // in front of it told what `T` is.
                let found = &tables.templates[template];
                let mut of = None;
                if let (Some(owner), Some(receiver)) = (&found.owner, &receiver) {
                    tables.fits(owner, self.now(receiver.ty), &mut of);
                }
                // A function whose type has a `T` is read last: the values
                // around it say what `T` is, and its own values need that.
                let late =
                    |pattern: &Pattern| matches!(pattern, Pattern::Function(..)) && pattern.any();
                let mut read: Vec<Option<Expr>> = Vec::with_capacity(args.len());
                for (arg, pattern) in args.iter().zip(&found.params) {
                    if late(pattern) {
                        read.push(None);
                        continue;
                    }
                    if of.is_some() || !pattern.any() {
                        self.hint = self.filled(pattern, of, arg.pos);
                    }
                    let value = self.value(arg)?;
                    tables.fits(pattern, self.now(value.ty), &mut of);
                    read.push(Some(value));
                }
                let sources: Vec<(&ast::Expr, &Pattern)> = args.iter().zip(&found.params).collect();
                self.late_functions(&sources, &mut read, &mut of)?;
                values.extend(read.into_iter().flatten());
                let places: Vec<Pos> = args.iter().map(|arg| arg.pos).collect();
                match self.copy_of(template, receiver.as_ref(), &values, &places, pos)? {
                    Some(function) => function,
                    None => return Ok(unknown()),
                }
            }
        };
        let gives = tables.signatures[function].result;
        if args.is_empty() && !matches!(gives, Type::Unit | Type::Unknown) {
            return Err(Error::at(
                pos,
                format!("`{name}` gives a value, so it is called with no `()`"),
            ));
        }
        self.invoke_values(function, receiver, values, pos)
    }

    /// A sign that a template gives its meaning to: a call of its copy for
    /// the types around the sign. `receiver` is the value left of the sign
    /// and `values` the one right of it, if there is one.
    fn sign_copy(
        &mut self,
        template: usize,
        receiver: Expr,
        values: Vec<Expr>,
        pos: Pos,
    ) -> Result<Expr, Error> {
        let places = vec![pos; values.len()];
        match self.copy_of(template, Some(&receiver), &values, &places, pos)? {
            Some(function) => self.invoke_values(function, Some(receiver), values, pos),
            None => Ok(unknown()),
        }
    }

    /// The copy of a template that a call means. `values` are the values
    /// of the call, and `places` where each of them stands. None while the
    /// copy is not made yet, which asks for it, and while no type that
    /// says what `T` is is known.
    fn copy_of(
        &mut self,
        template: usize,
        receiver: Option<&Expr>,
        values: &[Expr],
        places: &[Pos],
        pos: Pos,
    ) -> Result<Option<usize>, Error> {
        let tables = self.tables;
        let found = &tables.templates[template];
        let mut pairs: Vec<(&Pattern, Type)> = Vec::with_capacity(values.len() + 1);
        if let (Some(owner), Some(receiver)) = (&found.owner, receiver) {
            pairs.push((owner, receiver.ty));
        }
        pairs.extend(found.params.iter().zip(values.iter().map(|value| value.ty)));
        self.settle_for(&pairs, None);
        let mut of = None;
        // The method was found by the type of this value, so the value
        // fits. This only takes the `T` from it.
        if let (Some(owner), Some(receiver)) = (&found.owner, receiver)
            && !tables.fits(owner, self.now(receiver.ty), &mut of)
        {
            return Ok(None);
        }
        for ((pattern, value), place) in found.params.iter().zip(values).zip(places) {
            let ty = self.now(value.ty);
            if !tables.fits(pattern, ty, &mut of) {
                if let Some(wanted) = self.filled(pattern, of, *place) {
                    self.wish(value, wanted);
                }
                let problem = self.misfit(pattern, of, ty, "this call");
                return Err(Error::at(*place, problem));
            }
        }
        let Some(of) = of else {
            return Ok(None);
        };
        let made = tables.function_copies.get(&(template, of)).copied();
        if made.is_none() {
            // A copy that the body of a copy asks for is told at the use
            // that started it all.
            let asked = self.signature.copy.map_or(pos, |copy| copy.asked);
            self.wants.push(Want::Function {
                template,
                of,
                asked,
            });
        }
        Ok(made)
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
        let mut gives = signature.result;
        if gives == Type::Unknown {
            self.waits.push(function);
            if ptr::eq(signature, self.signature) {
                gives = self.own_result();
            }
        }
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
                        format!("{why} and can only be called on a variable"),
                    ));
                };
                if let Some(what) = self.fixed(&place, pos) {
                    return Err(Error::at(
                        pos,
                        format!("{why}, and {what}, which cannot change"),
                    ));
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
            ty: gives,
        })
    }
}

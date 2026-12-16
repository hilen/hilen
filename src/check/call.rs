//! The calls of a body: a function, a method, and an operator that a method
//! gives its meaning to. A call that takes no value and gives one is
//! written with no `()`, like `end.length`. Any other call has them.
//!
//! A call of a template is a call of its copy for the types of the call.

mod copies;

use std::ptr;

use super::{
    EPRINT, Operator, PRINT, RECEIVER, REFUSE,
    body::Scope,
    captures::names,
    expr::unknown,
    known::{constant, joined_text, known, known_call},
    lists::list_kind,
    names::Seen,
    template::{Callee, Owner, Pattern},
};
use crate::{
    ast::{self, BOOL, BinaryOp, EXPECT, GET, TypeName},
    error::{Error, Pos, Unit},
    meta::Known,
    typed::{Expr, ExprKind, Field, Out, Type},
};

/// Where the types written in the `< >` of a call start: at the first one
/// that is no `_`, else at the call.
fn first_type(types: &[Option<TypeName>], pos: Pos) -> Pos {
    types.iter().flatten().next().map_or(pos, |ty| ty.pos)
}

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
        types: &'a [Option<TypeName>],
        pos: Pos,
    ) -> Result<Expr, Error> {
        // Types written in the call are only for a function that is a
        // template.
        if !types.is_empty() {
            let expected = self.expected.take();
            let explicit = self.explicit_types(types)?;
            // Inside a method a template method of the same struct comes
            // first, on `self`.
            let own = match self.signature.owner {
                Some(Type::Struct(owner)) => self.tables.method(owner, name),
                _ => None,
            };
            let (found, receiver) = match own {
                Some(method @ Callee::Template(_)) => {
                    self.note_self(pos);
                    (Seen::One(method), Some(self.local(0)))
                }
                _ => (self.tables.function(self.unit, name), None),
            };
            return match found {
                Seen::One(callee @ Callee::Template(template)) => {
                    self.expected = expected;
                    self.explicit = Some(explicit);
                    // A function that takes no value has its `( )` here
                    // only to end the `< >`.
                    if args.is_empty() && self.tables.templates[template].params.is_empty() {
                        return self.read(callee, receiver, pos);
                    }
                    self.invoke(callee, receiver, args, pos)
                }
                Seen::Many(libraries) => Err(self.tables.in_many(name, &libraries, pos)),
                Seen::One(Callee::Function(_)) | Seen::None => Err(Error::at(
                    first_type(types, pos),
                    format!("`{name}` is no template, so no `< >` stands behind it"),
                )),
            };
        }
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
            let value = self.value(arg)?;
            let value = self.printable(value, arg.pos)?;
            return Ok(Expr {
                kind: ExprKind::Print(Box::new(value), out),
                ty: Type::Unit,
            });
        }
        if name == REFUSE {
            return self.refuse(args, pos);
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
                self.note_self(pos);
                let receiver = self.local(0);
                return self.invoke(method, Some(receiver), args, pos);
            }
        }
        match self.tables.function(self.unit, name) {
            Seen::One(function) => self.invoke(function, None, args, pos),
            Seen::Many(libraries) => Err(self.tables.in_many(name, &libraries, pos)),
            Seen::None => Err(Error::at(pos, format!("unknown function `{name}`"))),
        }
    }

    /// `refuse(text)`: stops the build with the text, when the checker
    /// keeps the code it stands in. The try of a template reads every
    /// branch, so it refuses nothing.
    fn refuse(&mut self, args: &'a [ast::Expr], pos: Pos) -> Result<Expr, Error> {
        let [arg] = args else {
            return Err(wrong_count(REFUSE, 1, args.len(), pos));
        };
        let value = self.typed(arg, Type::Text)?;
        if self.trying() {
            return Ok(unknown());
        }
        let Some(Known::Text(reason)) = constant(&value) else {
            return Err(Error::at(
                arg.pos,
                format!("`{REFUSE}` takes a text known while the program is built"),
            ));
        };
        Err(Error::at(pos, reason))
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
        let receiver = receiver.map(|receiver| self.as_owner(callee, receiver));
        let wanted = (self.expected.take(), self.explicit.take());
        let function = match callee {
            Callee::Function(function) if self.tables.foreign(function) => {
                return self.foreign_call(function, &[], pos);
            }
            Callee::Function(function) => function,
            Callee::Template(template) => {
                match self.copy_of(template, receiver.as_ref(), &[], &[], wanted, pos)? {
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
        self.invoke_values(function, receiver, Vec::new(), &[], pos)
    }

    /// A call of a method with `()`, like `end.move_by(3, 4)`. `types`
    /// are the types written in the call of a template method.
    pub(super) fn method_call(
        &mut self,
        base: &'a ast::Expr,
        name: &str,
        args: &'a [ast::Expr],
        types: &'a [Option<TypeName>],
        pos: Pos,
    ) -> Result<Expr, Error> {
        if args.is_empty()
            && types.is_empty()
            && let Some(found) = self.clone_or_drop(base, name, pos)?
        {
            return Ok(found);
        }
        if let Some(function) = self.static_of(base, name, pos)? {
            if !types.is_empty() {
                return self.typed_static_call(function, name, args, types, pos);
            }
            return self.invoke(function, None, args, pos);
        }
        if !types.is_empty() {
            return self.typed_method_call(base, name, args, types, pos);
        }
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
        let expected = self.expected.take();
        let value = self.expr(base)?;
        self.expected = expected;
        let value = self.kept(value, base.pos);
        self.method_of(value, name, args, pos)
    }

    /// A call of the method `name` of a value with `()`.
    fn method_of(
        &mut self,
        value: Expr,
        name: &str,
        args: &'a [ast::Expr],
        pos: Pos,
    ) -> Result<Expr, Error> {
        let owner = match value.ty {
            Type::Struct(owner) => owner,
            // `w.get()` is `w.get`, which reads the value where it is.
            Type::Weak(at) if name == GET && args.is_empty() => {
                return self.weak_get(value, at, pos);
            }
            Type::Heap(_) | Type::Weak(_) => {
                if let Some(method) = self.class_method(value.ty, name) {
                    return self.invoke(Callee::Template(method), Some(value), args, pos);
                }
                let inner = self.through(value);
                return self.method_of(inner, name, args, pos);
            }
            Type::Real | Type::Float32 | Type::Whole(_) | Type::Open(_) => {
                let ty = self.pin(value.ty);
                if let Some(&function) = self.tables.methods.get(&(Owner::Type(ty), name)) {
                    return self.invoke(Callee::Function(function), Some(value), args, pos);
                }
                return Err(Error::at(pos, "a number has no methods"));
            }
            Type::Bool => return Err(Error::at(pos, format!("a `{BOOL}` has no methods"))),
            Type::Text => return self.text_method(value, name, args, pos),
            Type::Array(_) | Type::Dict(_) => {
                if let ExprKind::Known(Known::List(items)) = &value.kind
                    && let Some(found) =
                        self.known_list_method(&value, items.clone(), name, args, pos)?
                {
                    return Ok(found);
                }
                if let Some(found) = self.std_list_method(value.clone(), name, args, pos)? {
                    return Ok(found);
                }
                return Err(Error::at(
                    pos,
                    format!("{} has no method `{name}`", list_kind(self.now(value.ty))),
                ));
            }
            Type::Function(_) => return Err(Error::at(pos, "a function has no methods")),
            Type::Handle(_) => return Err(Error::at(pos, "a handle of C has no methods")),
            Type::Meta(meta) => return self.meta_method(value, meta, name, args, pos),
            Type::Unit => {
                return Err(Error::at(
                    pos,
                    "this call gives no value, so it has no methods",
                ));
            }
            // The struct is not known yet, so its method is not either. A
            // function written in place waits for the type of its values.
            Type::Unknown | Type::Args(_) => {
                for arg in args {
                    if !names(arg, true) {
                        self.expr(arg)?;
                    }
                }
                return Ok(unknown());
            }
        };
        if self.tables.built.contains_key(&owner) {
            return self.builder_method(value, owner, name, args, pos);
        }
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

    /// A call of a template method with its types written in `< >`, like
    /// `reader.next<Point>()`.
    fn typed_method_call(
        &mut self,
        base: &'a ast::Expr,
        name: &str,
        args: &'a [ast::Expr],
        types: &'a [Option<TypeName>],
        pos: Pos,
    ) -> Result<Expr, Error> {
        let expected = self.expected.take();
        let explicit = self.explicit_types(types)?;
        let value = self.expr(base)?;
        let tables = self.tables;
        let method = match value.ty {
            Type::Struct(owner) => tables.method(owner, name),
            Type::Unknown => return Ok(unknown()),
            _ => None,
        };
        let Some(callee @ Callee::Template(template)) = method else {
            return Err(Error::at(
                first_type(types, pos),
                format!("`{name}` is no template method, so no `< >` stands behind it"),
            ));
        };
        self.expected = expected;
        self.explicit = Some(explicit);
        // A method that takes no value has its `( )` here only to end the
        // `< >`.
        if args.is_empty() && tables.templates[template].params.is_empty() {
            return self.read(callee, Some(value), pos);
        }
        self.invoke(callee, Some(value), args, pos)
    }

    /// A call of a template `static` function with its types written in
    /// `< >`, like `Heap.new<Point>(p)`.
    fn typed_static_call(
        &mut self,
        function: Callee,
        name: &str,
        args: &'a [ast::Expr],
        types: &'a [Option<TypeName>],
        pos: Pos,
    ) -> Result<Expr, Error> {
        let Callee::Template(template) = function else {
            return Err(Error::at(
                first_type(types, pos),
                format!("`{name}` is no template, so no `< >` stands behind it"),
            ));
        };
        let expected = self.expected.take();
        let explicit = self.explicit_types(types)?;
        self.expected = expected;
        self.explicit = Some(explicit);
        // A function that takes no value has its `( )` here only to end the
        // `< >`.
        if args.is_empty() && self.tables.templates[template].params.is_empty() {
            return self.read(function, None, pos);
        }
        self.invoke(function, None, args, pos)
    }

    /// An operator between 2 values. 2 numbers are computed at once, any other
    /// pair of types calls the method that gives the operator its meaning.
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
        // number type that has the operator with it, like the `2` of
        // `2 * point`.
        let tables = self.tables;
        if matches!(left.ty, Type::Open(_))
            && tables.settled(right.ty)
            && let Some(ty) = self.operator_owner(op, right.ty, true)
        {
            self.meet(left.ty, ty);
            left.ty = self.now(left.ty);
        }
        if matches!(right.ty, Type::Open(_))
            && tables.settled(left.ty)
            && let Some(ty) = self.operator_owner(op, left.ty, false)
        {
            self.meet(right.ty, ty);
            right.ty = self.now(right.ty);
        }
        // The method of an operator is found by both types.
        if !tables.settled(left.ty) || !tables.settled(right.ty) {
            return Ok(unknown());
        }
        let key = (left.ty, Operator::Binary(op, right.ty));
        if let Some(&function) = tables.operators.get(&key) {
            return self.invoke_values(function, Some(left), vec![right], &[], pos);
        }
        let types = format!("{} and {}", self.a(left.ty), self.a(right.ty));
        match tables
            .operators_for(op.written(), left.ty, Some(right.ty))
            .as_slice()
        {
            [] => Err(Error::at(
                pos,
                format!("`{}` is not defined for {types}", op.written()),
            )),
            [template] => self.operator_copy(*template, left, vec![right], pos),
            _ => Err(Error::at(
                pos,
                format!("`{}` is defined twice for {types}", op.written()),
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
            return self.invoke_values(function, Some(value), Vec::new(), &[], pos);
        }
        let ty = self.a(value.ty);
        match tables
            .operators_for(BinaryOp::Subtract.written(), value.ty, None)
            .as_slice()
        {
            [] => Err(Error::at(pos, format!("`-` is not defined for {ty}"))),
            [template] => self.operator_copy(*template, value, Vec::new(), pos),
            _ => Err(Error::at(pos, format!("`-` is defined twice for {ty}"))),
        }
    }

    /// A value an operator works on.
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
            | Type::Heap(_)
            | Type::Weak(_)
            | Type::Unknown
            | Type::Open(_)
            | Type::Meta(_)
            | Type::Args(_) => Ok(found),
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
        let wanted = (self.expected.take(), self.explicit.take());
        if let Callee::Function(function) = callee
            && tables.foreign(function)
        {
            return self.foreign_call(function, args, pos);
        }
        let name = tables.name_of(callee);
        let needed = tables.takes(callee);
        if args.len() != needed {
            return Err(wrong_count(name, needed, args.len(), pos));
        }
        let receiver = receiver.map(|receiver| self.as_owner(callee, receiver));
        let mut values = Vec::with_capacity(args.len());
        let function = match callee {
            Callee::Function(function) => {
                let signature = &tables.signatures[function];
                for (at, (arg, wanted)) in args.iter().zip(&signature.params).enumerate() {
                    let takes = signature.projection.is_none() && signature.takes.contains(&at);
                    values.push(self.lent(arg, *wanted, takes)?);
                }
                self.lent_args(function, args)?;
                function
            }
            Callee::Template(template) => {
                // The place of a value has a type as soon as the values
                // in front of it told its type names.
                let found = &tables.templates[template];
                let mut told = self.told_for(template, wanted.1.clone(), pos)?;
                if let (Some(owner), Some(receiver)) = (&found.owner, &receiver) {
                    tables.fits(owner, self.now(receiver.ty), &mut told);
                }
                // A function whose type has a type name is read last: the
                // values around it tell the type, and its own values need
                // that.
                let late =
                    |pattern: &Pattern| matches!(pattern, Pattern::Function(..)) && pattern.any();
                let lent_to_c = tables.lent_to_c(found)?;
                let mut read: Vec<Option<Expr>> = Vec::with_capacity(args.len());
                for (at, (arg, pattern)) in args.iter().zip(&found.params).enumerate() {
                    if late(pattern) {
                        read.push(None);
                        continue;
                    }
                    let filled = if told.fills(pattern) {
                        self.filled(pattern, &told, arg.pos)
                    } else {
                        None
                    };
                    if filled.is_some() {
                        self.hint = filled;
                    }
                    let mut value = self.value(arg)?;
                    // A heap gives its value where the type is known.
                    if let Some(wanted) = filled
                        && let Some(fitting) = self.heap_fit(&value, wanted, arg.pos)?
                    {
                        self.note_wrap(arg.pos, self.now(value.ty), &fitting);
                        value = fitting;
                    }
                    // A parameter written as a heap takes it, unless the C of
                    // the function only reads it, and one written as a `Weak`
                    // gets one to it.
                    match (pattern, self.now(value.ty)) {
                        (Pattern::Heap(_), _) if !lent_to_c.contains(&at) => {
                            value = self.taken(value, arg.pos)?;
                        }
                        (Pattern::Weak(_), Type::Heap(_)) => {
                            value = self.weak_to(value, arg.pos)?
                        }
                        _ => {}
                    }
                    tables.fits(pattern, self.now(value.ty), &mut told);
                    read.push(Some(value));
                }
                let sources: Vec<(&ast::Expr, &Pattern)> = args.iter().zip(&found.params).collect();
                self.late_functions(&sources, &mut read, &mut told)?;
                values.extend(read.into_iter().flatten());
                let places: Vec<Pos> = args.iter().map(|arg| arg.pos).collect();
                match self.copy_of(template, receiver.as_ref(), &values, &places, wanted, pos)? {
                    Some(function) => {
                        self.lent_args(function, args)?;
                        function
                    }
                    None => return Ok(unknown()),
                }
            }
        };
        let places: Vec<Pos> = args.iter().map(|arg| arg.pos).collect();
        self.invoke_values(function, receiver, values, &places, pos)
    }

    /// Notes each value of a call of `function` that moves and is lent, so
    /// explicit code writes `&` in front of it, and refuses a `&` in front
    /// of a value the function takes.
    fn lent_args(&mut self, function: usize, args: &[ast::Expr]) -> Result<(), Error> {
        let signature = &self.tables.signatures[function];
        for (at, (arg, ty)) in args.iter().zip(&signature.params).enumerate() {
            let takes = signature.takes.contains(&at);
            if takes && self.tables.written_lent.contains(&arg.pos) {
                return Err(Error::at(
                    arg.pos,
                    format!(
                        "`{}` takes this value, so no `&` stands in front of it",
                        signature.name
                    ),
                ));
            }
            let ty = self.now(*ty);
            if !takes && self.tables.moves(ty) && !matches!(ty, Type::Function(_)) && arg.named() {
                self.found.note_lent(arg.pos);
            }
        }
        Ok(())
    }

    /// An operator that a template gives its meaning to: a call of its copy for
    /// the types around the operator. `receiver` is the value left of the
    /// operator and `values` the one right of it, if there is one.
    fn operator_copy(
        &mut self,
        template: usize,
        receiver: Expr,
        values: Vec<Expr>,
        pos: Pos,
    ) -> Result<Expr, Error> {
        let places = vec![pos; values.len()];
        match self.copy_of(
            template,
            Some(&receiver),
            &values,
            &places,
            (None, None),
            pos,
        )? {
            Some(function) => self.invoke_values(function, Some(receiver), values, &places, pos),
            None => Ok(unknown()),
        }
    }

    /// A call whose values have their types already. `places` are where
    /// the values stand, when the source writes them.
    pub(super) fn invoke_values(
        &mut self,
        function: usize,
        receiver: Option<Expr>,
        values: Vec<Expr>,
        places: &[Pos],
        pos: Pos,
    ) -> Result<Expr, Error> {
        let tables = self.tables;
        let signature = &tables.signatures[function];
        let name = signature.name;
        // A call of known values gives what the body of the function
        // gives, when the checker knows that.
        let all_known = values
            .iter()
            .chain(&receiver)
            .all(|value| constant(value).is_some());
        if let Some(value) = &signature.known
            && all_known
        {
            return Ok(known(value.clone(), signature.result));
        }
        // A joined text is a text in quotes, which a local keeps in its C.
        if let Some(symbol) = &signature.import_c
            && let Some(joined) = joined_text(symbol, receiver.iter().chain(&values))
        {
            return Ok(Expr {
                kind: ExprKind::Text(joined),
                ty: Type::Text,
            });
        }
        if let Some(symbol) = &signature.import_c
            && let Some(value) = known_call(symbol, receiver.iter().chain(&values))
        {
            return Ok(known(value, signature.result));
        }
        if let Some(meta) = tables.meta_in(signature.result)
            && !self.trying()
        {
            let needs = if all_known {
                "its body has to give a value known then"
            } else {
                "each value of this call has to be known then"
            };
            return Err(Error::at(
                pos,
                format!(
                    "`{name}` gives a `{}`, which exists only while the program is built, so {needs}",
                    meta.name()
                ),
            ));
        }
        // The values of reflection of a copy are known in it, so no call
        // passes them.
        let values: Vec<Expr> = if signature.copy.is_some_and(|copy| copy.knowns != 0) {
            values
                .into_iter()
                .zip(&signature.params)
                .filter(|(_, ty)| tables.meta_in(**ty).is_none())
                .map(|(value, _)| value)
                .collect()
        } else {
            values
        };
        if let Some(projection) = &signature.projection
            && let Some(base) = receiver.as_ref().or_else(|| values.first())
            && super::heap::is_place(base)
        {
            return Ok(projection.read(base.clone(), signature.result));
        }
        // A parameter the function takes moves the value of the call.
        let mut taken = Vec::with_capacity(values.len());
        for (at, value) in values.into_iter().enumerate() {
            taken.push(if signature.takes.contains(&at) {
                self.taken(value, places.get(at).copied().unwrap_or(pos))?
            } else {
                value
            });
        }
        let values = taken;
        let mut gives = signature.result;
        if gives == Type::Unknown {
            self.waits.push(function);
            if ptr::eq(signature, self.signature) {
                gives = self.own_result();
            }
        }
        let mut args = Vec::with_capacity(values.len() + 1);
        let mut changed = None;
        // A method that takes its `self` moves the value it is called on.
        let receiver = match receiver {
            Some(receiver) if signature.takes.contains(&RECEIVER) => {
                Some(self.taken(receiver, pos)?)
            }
            receiver => receiver,
        };
        if let Some(receiver) = receiver {
            if let Some(change) = signature.changes {
                // The method has no mark that says it changes its struct,
                // so the message names the line that does. A method in C
                // has no such line.
                let why = match signature.owner {
                    Some(ty @ (Type::Array(_) | Type::Dict(_))) if signature.import_c.is_some() => {
                        format!("`{name}` changes {}", list_kind(ty))
                    }
                    _ => format!("`{name}` changes its struct in line {}", change.line),
                };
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

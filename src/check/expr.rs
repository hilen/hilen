//! The type of every value of a body.

use super::{
    body::{Expected, Scope},
    logic::truth,
    template::{Callee, Named, Owner, Pattern, Want},
    texts::BYTE,
    typing::{FieldContext, FieldRule, TypeProblem, ValueRule, ValueUse},
};
use crate::{
    ast::{self, BOOL, COMPLEX, ExprKind as Source, FieldInit, GET, TypeName},
    error::{Error, Pos, Unit},
    library::shared_type,
    meta::Known,
    number,
    typed::{Expr, ExprKind, Type, part, size},
};

mod bare;
pub(super) mod construct;
mod embed;

/// The 2 fields of the struct that a number like `4i` is.
const REAL_PART: &str = "r";
const IMAGINARY_PART: &str = "i";

pub(super) fn real(kind: ExprKind) -> Expr {
    Expr {
        kind,
        ty: Type::Real,
    }
}

/// The live mark of a new value of a struct with a `drop`.
fn live() -> Expr {
    Expr {
        kind: ExprKind::Number(1.0),
        ty: Type::Bool,
    }
}

/// A value whose type is not known yet, like a call of a function whose
/// body the checker did not read so far.
pub(super) fn unknown() -> Expr {
    Expr {
        kind: ExprKind::Number(0.0),
        ty: Type::Unknown,
    }
}

impl<'a> Scope<'a> {
    pub(super) fn expr(&mut self, source: &'a ast::Expr) -> Result<Expr, Error> {
        let found = self.expr_kind(source)?;
        let found = self.fold(found);
        Ok(self.branch_read(source, found))
    }

    fn expr_kind(&mut self, source: &'a ast::Expr) -> Result<Expr, Error> {
        let pos = source.pos;
        // The hint is for this value alone, not for the values inside it.
        let hint = self.hint.take();
        let wrapped = self.wrapped.take();
        self.expected = match (hint, wrapped) {
            (Some(ty), _) => Some(Expected { ty, wrapped: false }),
            (None, Some(ty)) => Some(Expected { ty, wrapped: true }),
            (None, None) => None,
        };
        if let Some(Type::Function(wanted)) = hint {
            let (takes, gives) = self.tables.callable(wanted);
            // What the function gives can be not known yet, like the `To`
            // of `apply<From, To>`. Its body says it then.
            let gives = Some(gives).filter(|gives| self.tables.settled(*gives));
            if let Some(found) = self.function_value(source, &takes, gives)? {
                return Ok(found);
            }
        }
        match &source.kind {
            Source::Number(_) | Source::Whole(_) => {
                self.number_of(source).unwrap_or_else(|| Ok(unknown()))
            }
            Source::Bool(value) => Ok(truth(*value)),
            Source::Imaginary(number) => self.imaginary(*number, pos),
            Source::Byte(byte) => Ok(Expr {
                kind: ExprKind::Whole(u128::from(*byte)),
                ty: BYTE,
            }),
            Source::Text(text) => Ok(Expr {
                kind: ExprKind::Text(text.clone()),
                ty: Type::Text,
            }),
            Source::Format(pieces) => self.format(pieces),
            Source::TypeOf(ty) => self.type_of(ty, pos),
            Source::Variable(name) => match self.bare_case(name, hint) {
                Some(found) => {
                    let value = self.case_value(found, name, None, pos)?;
                    self.note_prefix(pos, value.ty);
                    Ok(value)
                }
                None if self.later_case(name, hint) => Ok(unknown()),
                None => self.variable(name, pos),
            },
            Source::SelfValue => match self.signature.owner {
                Some(_) => Ok(self.local(0)),
                None => Err(Error::at(pos, "`self` is only known inside a method")),
            },
            Source::Negate(inner) => match self.number_of(source) {
                Some(written) => written,
                None => self.negate(inner, pos),
            },
            Source::Binary { op, left, right } => self.binary(*op, left, right, pos),
            Source::Not(inner) => self.not(inner),
            Source::Logic { op, left, right } => self.logic(*op, left, right, pos),
            Source::Shift { up, value, by } => self.shift(*up, value, by),
            Source::Compare { first, links } => self.compare(first, links),
            Source::Schedule { call, detached } => self.schedule(call, *detached, pos),
            Source::Call { name, args, types }
                if matches!(name.as_str(), "embed_text" | "embed_bytes") =>
            {
                self.embed(name, args, types, pos)
            }
            Source::Call { name, args, types } => self.call(name, args, types, pos),
            Source::Array(elements) => self.array(elements, hint, pos),
            Source::Dict(entries) => self.dict(entries, hint, pos),
            Source::Index { base, index } => self.index(base, index, pos),
            Source::Field { base, name } => {
                if let Some(library) = self.library_of(base) {
                    return self.library_value(library, name, pos);
                }
                if let Some(function) = self.static_of(base, name, pos)? {
                    self.note_bare_call(pos);
                    return self.read(function, None, pos);
                }
                // The place of the whole is for the member, which can be a
                // template method that takes its `T` from it.
                let expected = self.expected.take();
                let outer = std::mem::replace(&mut self.part_read, true);
                self.read_branch(base);
                let whole = self.wait_operand(base, name, pos);
                self.part_read = outer;
                let (whole, direct) = whole?;
                self.expected = expected;
                if direct {
                    self.note_bare_call(pos);
                    return Ok(whole);
                }
                let whole = self.kept(whole, base.pos);
                let found = self.member(whole, name, pos)?;
                // The outermost field of a read says which part it reads.
                if !outer
                    && let Some(place) = self.place(&found)
                    && place.hops.is_empty()
                    && let Some(moved) = self.part_moved(place.local, Some(&place.reals), pos)
                {
                    return Err(moved);
                }
                Ok(found)
            }
            Source::MethodCall {
                base,
                name,
                args,
                types,
            } => self.method_call(base, name, args, types, pos),
            Source::Literal {
                library,
                name,
                types,
                fields,
            } => {
                // The types written behind the name of a template struct
                // tell its types before its values do.
                let hint = if types.is_empty() {
                    hint
                } else {
                    let ty = TypeName {
                        library: library.clone(),
                        name: name.clone(),
                        pos,
                        args: types.clone(),
                        list: None,
                    };
                    Some(self.written(&ty)?)
                };
                let value = self.literal(library.as_deref(), name, fields, pos, hint)?;
                // Explicit code writes the types of a template struct
                // behind its name.
                if types.is_empty()
                    && let Type::Struct(owner) = value.ty
                    && !self.tables.structs[owner].of.is_empty()
                {
                    self.note_prefix(pos, value.ty);
                }
                Ok(value)
            }
            Source::If {
                condition,
                then,
                otherwise,
            } => self.branch(condition, then, otherwise.as_ref(), hint, pos),
            Source::Case { ty, name, args } => {
                // A number type with a value in `()` gives the value as a
                // number of that type, like `I64(x)`.
                if let (None, Some(args), Some(target)) = (ty, args, number::named(name)) {
                    return self.conversion(target, name, args, pos);
                }
                // A type name of a template does the same with the number
                // type it stands for in this copy, like `T(2)`.
                if let (None, Some(args), Some(at)) = (ty, args, self.generics().find(name)) {
                    return match self.tables.told_of(self.signature.copy).get(at) {
                        Some(Type::Unknown) => Ok(unknown()),
                        Some(target) if target.is_number() => {
                            self.conversion(target, name, args, pos)
                        }
                        Some(other) => Err(Error::at(
                            pos,
                            format!(
                                "`{name}(..)` gives a number, but `{name}` is {} here",
                                self.a(other)
                            ),
                        )),
                        None => Err(Error::at(
                            pos,
                            format!(
                                "`{name}` stands for no type here, so `{name}(..)` gives no number"
                            ),
                        )),
                    };
                }
                // A constant that holds a function is called by its name.
                if let (None, Some(args)) = (ty, args)
                    && self.bare_case(name, hint).is_none()
                    && let Some(held) = self.held_function(name, pos)?
                {
                    return self.call_value(held, name, args, pos);
                }
                // The types written behind a template enum tell its types,
                // like the `<F64>` of `Option<F64>.Some(5)`.
                let hint = match ty {
                    Some(ty) if !ty.args.is_empty() => Some(self.written(ty)?),
                    _ => hint,
                };
                match self.find_case(ty.as_ref(), name, pos, hint)? {
                    Some(found) => {
                        let value = self.case_value(found, name, args.as_deref(), pos)?;
                        // A template enum written with no types, like the
                        // `Option` of `Option.Some(5)`, needs its types too.
                        let template = matches!(value.ty, Type::Struct(owner)
                            if !matches!(self.tables.structs[owner].of.as_slice(), [] | [Type::Unit]));
                        let untyped = ty.as_ref().is_some_and(|ty| ty.args.is_empty());
                        if ty.is_none() || (untyped && template) {
                            self.note_prefix(pos, value.ty);
                        }
                        Ok(value)
                    }
                    None => Ok(unknown()),
                }
            }
            Source::Lambda(_) => self.lambda(source, None),
            Source::Fresh { name, .. } => Err(Error::at(
                pos,
                format!(
                    "`let {name}` stands only in a call of a C function that gives a value back through it"
                ),
            )),
            Source::Try(inner) => self.try_value(inner, hint, pos),
            Source::Unwrap(inner) => self.unwrapped(inner, hint, pos),
            Source::Expect { condition, code } => self.expect(condition, code, pos),
            Source::Match { value, arms, open } => self.matching(value, arms, *open, hint),
        }
    }

    /// A value of 1 given type. A value whose type is not known yet
    /// passes, the pass that knows it checks it.
    pub(super) fn typed(&mut self, source: &'a ast::Expr, wanted: Type) -> Result<Expr, Error> {
        self.hint = Some(wanted);
        let found = self.expr(source)?;
        self.fitted(found, wanted, source.pos)
    }

    /// A value that is read already as one of the type `wanted`. `pos`
    /// is where it stands.
    pub(super) fn fitted(&mut self, found: Expr, wanted: Type, pos: Pos) -> Result<Expr, Error> {
        let (found, fits) = self.coerce_at(found, wanted, pos)?;
        let rule = ValueUse {
            expected: true, fits, empty: found.ty == Type::Unit,
            lending: self.lending, literal: matches!(found.kind, ExprKind::Literal(_)),
        }.decide();
        match rule {
            ValueRule::Read => Ok(found),
            ValueRule::Take => self.taken(found, pos),
            ValueRule::VoidCall => Err(TypeProblem::VoidCall.at(pos, "", &self.a(wanted), "")),
            ValueRule::WrongType => Err(TypeProblem::WrongType.at(pos, "", &self.a(wanted), &self.a(found.ty))),
        }
    }

    pub(super) fn value(&mut self, source: &'a ast::Expr) -> Result<Expr, Error> {
        let found = self.expr(source)?;
        let rule = ValueUse {
            expected: false, fits: false, empty: found.ty == Type::Unit, lending: false, literal: false,
        }.decide();
        match rule {
            ValueRule::Read => Ok(found),
            ValueRule::VoidCall => Err(TypeProblem::VoidCall.at(source.pos, "", "a value", "")),
            _ => unreachable!("invalid untyped value rule"),
        }
    }

    pub(super) fn local(&self, index: usize) -> Expr {
        let local = &self.locals[index];
        if let Some(value) = &local.known {
            return Expr {
                kind: ExprKind::Known(value.clone()),
                ty: local.ty,
            };
        }
        Expr {
            kind: ExprKind::Local(index),
            ty: self.now(self.locals[index].ty),
        }
    }

    /// A number like `4i`: the complex number of the standard library
    /// with no real part.
    fn imaginary(&self, number: f64, pos: Pos) -> Result<Expr, Error> {
        let structs = &self.tables.structs;
        let complex = match self.tables.struct_names.of(Unit::Std, COMPLEX) {
            Some(Named::Struct(owner)) => Some(owner),
            Some(Named::Template(_) | Named::Handle(_)) | None => None,
        };
        let found = complex.and_then(|owner| {
            let fields = &structs[owner].fields;
            let at = |name: &str| {
                self.tables.field_index(owner, name).filter(|&at| fields[at].ty == Type::Real)
            };
            let parts = (at(REAL_PART)?, at(IMAGINARY_PART)?);
            (fields.len() == 2).then_some((owner, parts))
        });
        let Some((owner, (real_part, imaginary_part))) = found else {
            return Err(Error::at(
                pos,
                format!("the standard library has no `{COMPLEX}` that holds this number"),
            ));
        };
        Ok(self.structure(owner, vec![
            (real_part, real(ExprKind::Number(0.0))),
            (imaginary_part, real(ExprKind::Number(number))),
        ]))
    }

    /// The name behind a dot with no `(` after it: a field, or a method
    /// that takes no value, which is called here.
    fn member(&mut self, base: Expr, name: &str, pos: Pos) -> Result<Expr, Error> {
        let tables = self.tables;
        let owner = match base.ty {
            Type::Struct(owner) => owner,
            Type::Real | Type::Float32 | Type::Whole(_) | Type::Open(_) => {
                let ty = self.pin(base.ty);
                if let Some(&function) = tables.methods.get(&(Owner::Type(ty), name)) {
                    self.note_bare_call(pos);
                    return self.read(Callee::Function(function), Some(base), pos);
                }
                return Err(Error::at(pos, "a number has no fields"));
            }
            Type::Bool => return Err(Error::at(pos, format!("a `{BOOL}` has no fields"))),
            Type::Text => {
                self.note_bare_call(pos);
                return self.text_member(base, name, pos);
            }
            Type::Function(_) => return Err(Error::at(pos, "a function has no fields")),
            Type::Handle(_) => return Err(Error::at(pos, "a handle of C has no fields")),
            Type::Weak(at) if name == GET => {
                self.note_bare_call(pos);
                return self.weak_get(base, at, pos);
            }
            Type::Heap(_) | Type::Weak(_) => {
                if let Some(method) = self.class_method(base.ty, name) {
                    self.note_bare_call(pos);
                    return self.read(Callee::Template(method), Some(base), pos);
                }
                return self.member(self.through(base), name, pos);
            }
            Type::Meta(meta) => return self.meta_member(base, meta, name, pos),
            Type::Array(_) | Type::Dict(_) => {
                if let ExprKind::Known(Known::List(items)) = &base.kind
                    && let Some(found) = self.known_list_member(&base, items.clone(), name, pos)?
                {
                    self.note_bare_call(pos);
                    return Ok(found);
                }
                self.note_bare_call(pos);
                if let Some(found) = self.std_list_member(base.clone(), name, pos)? {
                    return Ok(found);
                }
                let problem = format!(
                    "{} has no field and no method `{name}` with no `()`",
                    self.a(base.ty)
                );
                return Err(Error::at(pos, problem));
            }
            Type::Unit => {
                return Err(Error::at(
                    pos,
                    "this call gives no value, so it has no fields",
                ));
            }
            // A part of a value that is not known yet. It keeps its place,
            // so a new value for it still finds the local it is in.
            Type::Unknown | Type::Args(_) => {
                return Ok(Expr {
                    kind: ExprKind::Part {
                        base: Box::new(base),
                        reals: 0..0,
                    },
                    ty: Type::Unknown,
                });
            }
        };
        if tables.built.contains_key(&owner) && name == "build" {
            self.note_bare_call(pos);
            return self.build(base, owner, pos);
        }
        if let Some(index) = tables.field_index(owner, name) {
            return Ok(self.field_of(base, owner, index));
        }
        match tables.method(owner, name) {
            Some(method) => {
                self.note_bare_call(pos);
                self.read(method, Some(base), pos)
            }
            None => Err(Error::at(
                pos,
                format!(
                    "`{}` has no field and no method `{name}`",
                    self.type_name(base.ty)
                ),
            )),
        }
    }

    /// The field at `index` of the struct `owner`, read from `base`.
    pub(super) fn field_of(&self, base: Expr, owner: usize, index: usize) -> Expr {
        let structs = &self.tables.structs;
        Expr {
            kind: ExprKind::Part {
                base: Box::new(base),
                reals: part(structs, owner, index),
            },
            ty: structs[owner].fields[index].ty,
        }
    }

    fn literal(
        &mut self,
        library: Option<&str>,
        name: &str,
        inits: &'a [FieldInit],
        pos: Pos,
        hint: Option<Type>,
    ) -> Result<Expr, Error> {
        let structs = &self.tables.structs;
        let owner = match self.tables.named_at(library, name, pos)? {
            Some(Named::Struct(owner)) if !structs[owner].cases.is_empty() => {
                return Err(self.enum_literal(&structs[owner].cases[0].name, name, pos));
            }
            Some(Named::Struct(owner)) => owner,
            Some(Named::Template(template)) => {
                return self.template_literal(template, name, inits, pos, hint);
            }
            Some(Named::Handle(_)) => {
                return Err(Error::at(
                    pos,
                    format!("`{name}` is a handle of C, only a C function gives one"),
                ));
            }
            None => return Err(Error::at(pos, format!("unknown struct `{name}`"))),
        };
        let fields = &structs[owner].fields;
        let names: Vec<_> = fields.iter().map(|field| field.name.as_str()).collect();
        let defaults: Vec<_> = (0..fields.len())
            .map(|at| self.tables.field_at(owner, at).and_then(|(_, default)| default)).collect();
        let supplied: Vec<_> = inits.iter().map(|init| init.name.as_str()).collect();
        let plan = construct::Plan::new(&names, &defaults, &supplied, false);
        let mut values = Vec::with_capacity(fields.len());
        for (at, init) in inits.iter().enumerate() {
            let index = plan.field(at, init, name)?;
            let value = self.typed(&init.value, fields[index].ty)?;
            values.push((index, value));
        }
        for &index in &plan.defaults {
            let value = self.constant_value(defaults[index].unwrap(), pos)?;
            values.push((index, value));
        }
        plan.finish(&names, name, pos)?;
        Ok(self.structure(owner, values))
    }

    /// A value of a template struct, like `Pair { first: 1 second: 2 }`.
    /// Its values tell the types of its type names, and it is a value of
    /// the copy of the struct for those types. `hint` is the type of its
    /// place, when it is known: a copy of the same struct there tells them
    /// first.
    fn template_literal(
        &mut self,
        template: usize,
        name: &str,
        inits: &'a [FieldInit],
        pos: Pos,
        hint: Option<Type>,
    ) -> Result<Expr, Error> {
        let tables = self.tables;
        let found = &tables.struct_templates[template];
        if shared_type(name) {
            return Err(Error::at(pos, format!("use the constructor of `{name}`")));
        }
        let names = found.names();
        let known = match hint {
            Some(Type::Struct(owner)) => tables.copied[owner]
                .filter(|(made, of)| *made == template && tables.settled(*of))
                .map(|(_, of)| tables.told(&names, of)),
            _ => None,
        };
        let known = known.unwrap_or_else(|| tables.struct_told(template));
        if let Some(case) = found.source.cases.first() {
            return Err(self.enum_literal(&case.name, name, pos));
        }
        let fields = &found.source.fields;
        let names: Vec<_> = fields.iter().map(|field| field.name.as_str()).collect();
        let defaults: Vec<_> = fields.iter()
            .map(|field| tables.field_details.get(&field.pos).and_then(|(_, default)| *default)).collect();
        let supplied: Vec<_> = inits.iter().map(|init| init.name.as_str()).collect();
        let plan = construct::Plan::new(&names, &defaults, &supplied, true);
        let mut told = known.clone();
        let mut sources = Vec::with_capacity(inits.len());
        let mut places = Vec::with_capacity(inits.len());
        let mut waiting: Vec<Option<Expr>> = Vec::with_capacity(inits.len());
        for (at, init) in inits.iter().enumerate() {
            let index = plan.field(at, init, name)?;
            let pattern = &found.fields[index];
            sources.push((&init.value, pattern));
            places.push((index, init.value.pos));
            let rule = FieldContext {
                filled: told.fills(pattern),
                callable: matches!(pattern, Pattern::Function(..)),
                unknown: hint == Some(Type::Unknown),
            }.decide();
            match rule {
                FieldRule::Delay => {
                    waiting.push(None);
                    continue;
                }
                FieldRule::Written => {
                    let wanted = self.filled(pattern, &told, init.value.pos);
                    self.hint = Some(wanted.unwrap_or(Type::Unknown));
                }
                FieldRule::Unknown => self.hint = hint,
                FieldRule::Infer => {}
            }
            let value = self.value(&init.value)?;
            tables.fits(pattern, self.now(value.ty), &mut told);
            waiting.push(Some(value));
        }
        self.late_functions(&sources, &mut waiting, &mut told)?;
        let read: Vec<(usize, Expr, Pos)> = places
            .into_iter()
            .zip(waiting)
            .filter_map(|((index, place), value)| Some((index, value?, place)))
            .collect();
        let mut pairs: Vec<(&Pattern, Type)> = read
            .iter()
            .map(|(index, value, _)| (&found.fields[*index], value.ty))
            .collect();
        self.settle_for(&pairs, &known);
        let mut told = known;
        for (_, ty) in &mut pairs {
            *ty = self.now(*ty);
        }
        if let Some(failed) = tables.fit_signature(&pairs, None, &mut told) {
            let (pattern, ty) = pairs[failed];
            let (_, value, place) = &read[failed];
            if let Some(wanted) = self.filled(pattern, &told, *place) {
                self.wish(value, wanted);
            }
            let problem = self.misfit(pattern, &told, ty, &format!("this `{name}`"));
            return Err(Error::at(*place, problem));
        }
        let mut values: Vec<_> = read.into_iter().map(|(index, value, _)| (index, value)).collect();
        for &index in &plan.defaults {
            let value = self.constant_value(defaults[index].unwrap(), pos)?;
            if !tables.fits(&found.fields[index], value.ty, &mut told) {
                return Err(Error::at(fields[index].pos, "the default does not fit this field"));
            }
            values.push((index, value));
        }
        plan.finish(&names, name, pos)?;
        // No value tells a type while the type of each is not known.
        let Some(of) = tables.key(&told) else {
            return Ok(unknown());
        };
        let Some(owner) = tables.struct_copies.find(template, of, 0) else {
            self.wants.push(Want::Struct { template, of, pos });
            return Ok(unknown());
        };
        Ok(self.structure(owner, values))
    }

    pub(super) fn size(&self, ty: Type) -> usize {
        size(&self.tables.structs, ty)
    }

    pub(super) fn type_name(&self, ty: Type) -> String {
        self.tables.type_name(ty)
    }

    /// A type as a message names a value of it.
    pub(super) fn a(&self, ty: Type) -> String {
        let ty = self.now(ty);
        match ty {
            Type::Real | Type::Float32 | Type::Whole(_) => number::a(&self.type_name(ty)),
            Type::Bool
            | Type::Text
            | Type::Struct(_)
            | Type::Array(_)
            | Type::Dict(_)
            | Type::Function(_)
            | Type::Handle(_)
            | Type::Heap(_)
            | Type::Weak(_)
            | Type::Meta(_) => {
                format!("a `{}`", self.type_name(ty))
            }
            Type::Unit => "no value".to_string(),
            Type::Unknown | Type::Args(_) => "a value".to_string(),
            Type::Open(_) => "a number".to_string(),
        }
    }
}

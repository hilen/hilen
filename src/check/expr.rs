//! The type of every value of a body.

use super::{
    body::{Expected, Scope},
    call::wrong_count,
    logic::truth,
    names::Seen,
    numbers::decide,
    random::{RANDOM, SEED, random},
    reflect::type_value,
    template::{Callee, Named, Pattern, Want},
    texts::BYTE,
};
use crate::{
    ast::{self, BOOL, COMPLEX, ExprKind as Source, FieldInit, GET, PARAM, SECOND, TypeName},
    builtins::{SystemOp, TimeOp},
    error::{Error, Pos, Unit},
    layout::live_part,
    meta::Known,
    number,
    typed::{ArrayOp, Expr, ExprKind, Type, part, size},
};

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
pub(super) fn live() -> Expr {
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
        Ok(self.fold(found))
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
            Source::Call { name, args, types } => self.call(name, args, types, pos),
            Source::Array(elements) => self.array(elements, hint, pos),
            Source::Dict(entries) => self.dict(entries, hint, pos),
            Source::Index { base, index } => self.index(base, index, pos),
            Source::Field { base, name } => {
                if let Some(library) = self.library_of(base) {
                    return self.library_value(library, name, pos);
                }
                if let Some(found) = self.heap_static(base, name, None, &[], hint, pos)? {
                    self.note_bare_call(pos);
                    return Ok(found);
                }
                if let Some(function) = self.static_of(base, name, pos)? {
                    self.note_bare_call(pos);
                    return self.read(function, None, pos);
                }
                // The place of the whole is for the member, which can be a
                // template method that takes its `T` from it.
                let expected = self.expected.take();
                let whole = self.expr(base)?;
                self.expected = expected;
                let whole = self.kept(whole, base.pos);
                self.member(whole, name, pos)
            }
            Source::MethodCall {
                base,
                name,
                args,
                types,
            } => match self.heap_static(base, name, Some(args), types, hint, pos)? {
                Some(found) => Ok(found),
                None => self.method_call(base, name, args, types, pos),
            },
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
                // number of that type, like `Z(x)`.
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
                // like the `<R>` of `Option<R>.Some(5)`.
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
        let (found, fits) = self.coerce_at(found, wanted, pos);
        if fits {
            // A value lent to a parameter stays where it is, but a value
            // wrapped for it is new and takes what it holds.
            if self.lending && !matches!(found.kind, ExprKind::Literal(_)) {
                return Ok(found);
            }
            return self.taken(found, pos);
        }
        let wanted = self.a(wanted);
        let problem = match found.ty {
            Type::Unit => format!("this call gives no value, but {wanted} is needed here"),
            _ => format!("{wanted} is needed here, but this is {}", self.a(found.ty)),
        };
        Err(Error::at(pos, problem))
    }

    /// A value of any type, where a call that gives none is a mistake.
    pub(super) fn value(&mut self, source: &'a ast::Expr) -> Result<Expr, Error> {
        let found = self.expr(source)?;
        match found.ty {
            Type::Unit => Err(Error::at(
                source.pos,
                "this call gives no value, but a value is needed here",
            )),
            _ => Ok(found),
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

    /// A bare name: a local, inside a method a field of its struct or a
    /// method of it that takes no value, a constant, or a function that
    /// takes no value. A local comes first, like in C++. A method or a
    /// function is called here, with no `()`.
    fn variable(&mut self, name: &str, pos: Pos) -> Result<Expr, Error> {
        if let Some(index) = self.find(name) {
            if let Some(moved) = self.moved_away(index, pos) {
                return Err(moved);
            }
            return Ok(self.local(index));
        }
        let tables = self.tables;
        if let Some(Type::Struct(owner)) = self.signature.owner {
            let fields = &tables.structs[owner].fields;
            if let Some(index) = fields.iter().position(|field| field.name == name) {
                self.note_self(pos);
                return Ok(self.field_of(self.local(0), owner, index));
            }
            // A function of the same name takes the name when only the
            // function takes no value.
            if let Some(method) = tables.method(owner, name) {
                let fits = tables.takes(method) == 0;
                if fits || matches!(tables.function(self.unit, name), Seen::None) {
                    self.note_self(pos);
                    self.note_bare_call(pos);
                    let receiver = self.local(0);
                    return self.read(method, Some(receiver), pos);
                }
            }
        }
        match tables.constant_names.seen(tables.world, self.unit, name) {
            Seen::One(index) if self.sees(index) => return self.constant_value(index, pos),
            Seen::Many(libraries) => return Err(tables.in_many(name, &libraries, pos)),
            Seen::One(_) | Seen::None => {}
        }
        if name == RANDOM {
            self.note_bare_call(pos);
            return Ok(random());
        }
        if name == SEED {
            return Err(wrong_count(SEED, 1, 0, pos));
        }
        if let Some(op) = TimeOp::named(name) {
            self.note_bare_call(pos);
            return self.time_value(op, pos);
        }
        if let Some(op) = SystemOp::named(name) {
            self.note_bare_call(pos);
            return self.system_value(op, pos);
        }
        match tables.function(self.unit, name) {
            Seen::One(function) => {
                self.note_bare_call(pos);
                self.read(function, None, pos)
            }
            Seen::Many(libraries) => Err(tables.in_many(name, &libraries, pos)),
            Seen::None if name == PARAM || name == SECOND => Err(Error::at(
                pos,
                format!(
                    "`{name}` is a value of a function written in place, and no function is needed here. A name that holds one has its type written, like `f: R -> R = 2 * {PARAM}`"
                ),
            )),
            Seen::None => {
                if let Some(value) = self.type_name_value(name, pos)? {
                    return Ok(value);
                }
                Err(self
                    .unknown_case(name, pos)
                    .unwrap_or_else(|| Error::at(pos, format!("unknown name `{name}`"))))
            }
        }
    }

    /// The library a name in front of a dot means, by its place in the
    /// list: a library the code uses has the name, and the name is no value
    /// here. So a local name comes first.
    pub(super) fn library_of(&self, base: &ast::Expr) -> Option<usize> {
        let Source::Variable(name) = &base.kind else {
            return None;
        };
        if self.names_value(name) {
            return None;
        }
        self.tables.world.library(self.unit, name)
    }

    /// The name means a value here: a local, a field or a method of the
    /// struct of the method, a constant or a function.
    pub(super) fn names_value(&self, name: &str) -> bool {
        if self.find(name).is_some() {
            return true;
        }
        let tables = self.tables;
        if let Some(Type::Struct(owner)) = self.signature.owner {
            let fields = &tables.structs[owner].fields;
            if fields.iter().any(|field| field.name == name) || tables.method(owner, name).is_some()
            {
                return true;
            }
        }
        !matches!(
            tables.constant_names.seen(tables.world, self.unit, name),
            Seen::None
        ) || !matches!(tables.function(self.unit, name), Seen::None)
    }

    /// A name with its library in front of it and no `()`, like `geo.TAU`:
    /// a constant, or a function that takes no value, which is called here.
    fn library_value(&mut self, library: usize, name: &str, pos: Pos) -> Result<Expr, Error> {
        let tables = self.tables;
        let unit = Unit::Library(library);
        if let Some(index) = tables.constant_names.of(unit, name) {
            return self.constant_value(index, pos);
        }
        // A struct of the library as a value is its `Type`, like the name
        // of a struct of the code itself.
        if let Some(Named::Struct(index)) = tables.struct_names.of(unit, name) {
            return Ok(type_value(Type::Struct(index)));
        }
        match tables.functions.of(unit, name) {
            Some(function) => self.read(function, None, pos),
            None => Err(Error::at(
                pos,
                format!(
                    "the library `{}` has no `{name}`",
                    tables.world.library_name(library)
                ),
            )),
        }
    }

    /// The value of a constant, put in where its name stands at `pos`.
    fn constant_value(&mut self, index: usize, pos: Pos) -> Result<Expr, Error> {
        let constants = &self.tables.constants;
        if let Some(start) = self.expanding.iter().position(|known| *known == index) {
            // Each constant of the ring needs the one behind it, and the
            // last one needs the first.
            let ring = &self.expanding[start..];
            let name = |at: usize| constants[at].source.name.as_str();
            let needs: Vec<String> = ring
                .iter()
                .zip(ring.iter().skip(1).chain(ring.first()))
                .map(|(one, next)| format!("`{}` needs `{}`", name(*one), name(*next)))
                .collect();
            return Err(Error::at(
                pos,
                format!(
                    "{}, a constant cannot be defined through itself",
                    needs.join(" and ")
                ),
            ));
        }
        let constant = &constants[index];
        let unit = constant.source.pos.origin.unit();
        let signature = &constant.signature;
        let mut expanding = self.expanding.clone();
        expanding.push(index);
        let tables = self.tables;
        // The value has its own reads. The second one tells a mistake
        // that stops the first one.
        let reading = decide(|reading| {
            let mut first = Scope::new(tables, signature, Some(index), unit, reading);
            first.expanding.clone_from(&expanding);
            drop(first.constant(constant.source));
            first.reading
        });
        let mut scope = Scope::new(tables, signature, Some(index), unit, reading);
        scope.expanding = expanding;
        let value = scope.constant(constant.source);
        self.waits.append(&mut scope.waits);
        self.wants.append(&mut scope.wants);
        self.closures.append(&mut scope.closures);
        value
    }

    /// The value of the constant `name`, when it holds a function.
    fn held_function(&mut self, name: &str, pos: Pos) -> Result<Option<Expr>, Error> {
        let tables = self.tables;
        let Seen::One(index) = tables.constant_names.seen(tables.world, self.unit, name) else {
            return Ok(None);
        };
        if !self.sees(index) {
            return Ok(None);
        }
        let value = self.constant_value(index, pos)?;
        Ok(matches!(value.ty, Type::Function(_)).then_some(value))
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
                fields
                    .iter()
                    .position(|field| field.name == name && field.ty == Type::Real)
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
        let values = vec![
            (
                part(structs, owner, real_part).start,
                real(ExprKind::Number(0.0)),
            ),
            (
                part(structs, owner, imaginary_part).start,
                real(ExprKind::Number(number)),
            ),
        ];
        Ok(Expr {
            kind: ExprKind::Literal(values),
            ty: Type::Struct(owner),
        })
    }

    /// The name behind a dot with no `(` after it: a field, or a method
    /// that takes no value, which is called here.
    fn member(&mut self, base: Expr, name: &str, pos: Pos) -> Result<Expr, Error> {
        let tables = self.tables;
        let owner = match base.ty {
            Type::Struct(owner) => owner,
            Type::Real | Type::Float32 | Type::Whole(_) | Type::Open(_) => {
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
                if let Some(method) = self.heap_method(base.ty, name) {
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
                let array = matches!(base.ty, Type::Array(_));
                self.note_bare_call(pos);
                if array && let Some(op) = ArrayOp::named(&ArrayOp::MEMBERS, name) {
                    return self.array_member(base, op, pos);
                }
                let what = self.a(base.ty);
                let problem = if array && ArrayOp::named(&ArrayOp::METHODS, name).is_some() {
                    format!("`{name}` of an array is called with `()`")
                } else {
                    format!("{what} has no field and no method `{name}` with no `()`")
                };
                return match self.list_member(base, name) {
                    Some(found) => Ok(found),
                    None => Err(Error::at(pos, problem)),
                };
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
        let fields = &tables.structs[owner].fields;
        if let Some(index) = fields.iter().position(|field| field.name == name) {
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
        if structs[owner].live {
            values.push((live_part(structs, owner), live()));
        }
        Ok(Expr {
            kind: ExprKind::Literal(values),
            ty: Type::Struct(owner),
        })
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
        let mut given = vec![false; fields.len()];
        // The types of the type names, as far as the place and the values
        // read so far told them.
        let mut told = known.clone();
        let mut sources = Vec::with_capacity(inits.len());
        let mut places = Vec::with_capacity(inits.len());
        let mut waiting: Vec<Option<Expr>> = Vec::with_capacity(inits.len());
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
            let pattern = &found.fields[index];
            sources.push((&init.value, pattern));
            places.push((index, init.value.pos));
            // A function whose type has a type name that is not known yet
            // is read behind the other values, which tell its type.
            if !told.fills(pattern) && matches!(pattern, Pattern::Function(..)) {
                waiting.push(None);
                continue;
            }
            if told.fills(pattern) {
                // A copy the type needs can be not made yet. The value
                // waits for it then.
                let wanted = self.filled(pattern, &told, init.value.pos);
                self.hint = Some(wanted.unwrap_or(Type::Unknown));
            } else if hint == Some(Type::Unknown) {
                self.hint = hint;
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
        let pairs: Vec<(&Pattern, Type)> = read
            .iter()
            .map(|(index, value, _)| (&found.fields[*index], value.ty))
            .collect();
        self.settle_for(&pairs, &known);
        let mut values = Vec::with_capacity(inits.len());
        let mut told = known;
        for (index, value, place) in read {
            let pattern = &found.fields[index];
            let ty = self.now(value.ty);
            if !tables.fits(pattern, ty, &mut told) {
                if let Some(wanted) = self.filled(pattern, &told, place) {
                    self.wish(&value, wanted);
                }
                let problem = self.misfit(pattern, &told, ty, &format!("this `{name}`"));
                return Err(Error::at(place, problem));
            }
            values.push((index, value));
        }
        if let Some(missing) = given.iter().position(|given| !given) {
            return Err(Error::at(
                pos,
                format!("missing field `{}` of `{name}`", fields[missing].name),
            ));
        }
        // No value tells a type while the type of each is not known.
        let Some(of) = tables.key(&told) else {
            return Ok(unknown());
        };
        let Some(&owner) = tables.struct_copies.get(&(template, of)) else {
            self.wants.push(Want::Struct { template, of, pos });
            return Ok(unknown());
        };
        let mut values: Vec<(usize, Expr)> = values
            .into_iter()
            .map(|(index, value)| (part(&tables.structs, owner, index).start, value))
            .collect();
        if tables.structs[owner].live {
            values.push((live_part(&tables.structs, owner), live()));
        }
        Ok(Expr {
            kind: ExprKind::Literal(values),
            ty: Type::Struct(owner),
        })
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

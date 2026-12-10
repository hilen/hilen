//! The type of every value of a body.

use super::{
    body::{Kind, Scope},
    call::wrong_count,
    logic::truth,
    names::Seen,
    numbers::decide,
    random::{RANDOM, SEED, random},
    template::{Named, Pattern, Want},
};
use crate::{
    ast::{self, ANY, BOOL, COMPLEX, ExprKind as Source, FieldInit, PARAM, SECOND},
    builtins::{SystemOp, TimeOp},
    error::{Error, Pos, Unit},
    number,
    typed::{self, ArrayOp, Expr, ExprKind, Hop, Inside, Place, Type, part, size},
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
        let pos = source.pos;
        // The hint is for this value alone, not for the values inside it.
        let hint = self.hint.take();
        if let Some(Type::Function(wanted)) = hint {
            let (takes, gives) = self.tables.callable(wanted);
            if let Some(found) = self.function_value(source, &takes, Some(gives))? {
                return Ok(found);
            }
        }
        match &source.kind {
            Source::Number(_) | Source::Whole(_) => {
                self.number_of(source).unwrap_or_else(|| Ok(unknown()))
            }
            Source::Bool(value) => Ok(truth(*value)),
            Source::Imaginary(number) => self.imaginary(*number, pos),
            Source::Text(text) => Ok(Expr {
                kind: ExprKind::Text(text.clone()),
                ty: Type::Text,
            }),
            Source::Format(pieces) => self.format(pieces),
            Source::Variable(name) => match self.bare_case(name, hint) {
                Some(found) => self.case_value(found, name, None, pos),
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
            Source::Call { name, args } => self.call(name, args, pos),
            Source::Array(elements) => self.array(elements, hint, pos),
            Source::Dict(entries) => self.dict(entries, hint, pos),
            Source::Index { base, index } => self.index(base, index, pos),
            Source::Field { base, name } => {
                if let Some(library) = self.library_of(base) {
                    return self.library_value(library, name, pos);
                }
                let base = self.expr(base)?;
                self.member(base, name, pos)
            }
            Source::MethodCall { base, name, args } => self.method_call(base, name, args, pos),
            Source::Literal {
                library,
                name,
                fields,
            } => self.literal(library.as_deref(), name, fields, pos, hint),
            Source::If {
                condition,
                then,
                otherwise,
            } => self.branch(condition, then, otherwise.as_ref(), hint),
            Source::Case { ty, name, args } => {
                // A number type with a value in `()` gives the value as a
                // number of that type, like `Z(x)`.
                if let (None, Some(args), Some(target)) = (ty, args, number::named(name)) {
                    return self.conversion(target, name, args, pos);
                }
                // A constant that holds a function is called by its name.
                if let (None, Some(args)) = (ty, args)
                    && self.bare_case(name, hint).is_none()
                    && let Some(held) = self.held_function(name, pos)?
                {
                    return self.call_value(held, name, args, pos);
                }
                match self.find_case(ty.as_ref(), name, pos, hint)? {
                    Some(found) => self.case_value(found, name, args.as_deref(), pos),
                    None => Ok(unknown()),
                }
            }
            Source::Try(inner) => self.try_value(inner, pos),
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
        let (found, fits) = self.coerce(found, wanted);
        if fits {
            return Ok(found);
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
            return Ok(self.local(index));
        }
        let tables = self.tables;
        if let Some(Type::Struct(owner)) = self.signature.owner {
            let fields = &tables.structs[owner].fields;
            if let Some(index) = fields.iter().position(|field| field.name == name) {
                return Ok(self.field_of(self.local(0), owner, index));
            }
            // A function of the same name takes the name when only the
            // function takes no value.
            if let Some(method) = tables.method(owner, name) {
                let fits = tables.takes(method) == 0;
                if fits || matches!(tables.function(self.unit, name), Seen::None) {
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
            return Ok(random());
        }
        if name == SEED {
            return Err(wrong_count(SEED, 1, 0, pos));
        }
        if let Some(op) = TimeOp::named(name) {
            return self.time_value(op, pos);
        }
        if let Some(op) = SystemOp::named(name) {
            return self.system_value(op, pos);
        }
        match tables.function(self.unit, name) {
            Seen::One(function) => self.read(function, None, pos),
            Seen::Many(libraries) => Err(tables.in_many(name, &libraries, pos)),
            Seen::None if name == PARAM || name == SECOND => Err(Error::at(
                pos,
                format!(
                    "`{name}` is a value of a function written in place, and no function is needed here. A name that holds one has its type written, like `f: R -> R = 2 * {PARAM}`"
                ),
            )),
            Seen::None => Err(self
                .unknown_case(name, pos)
                .unwrap_or_else(|| Error::at(pos, format!("unknown name `{name}`")))),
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

    /// An `if`. Both blocks have to give the same, and with no `else` that
    /// is no value. A block whose value is not known yet leaves the value
    /// of the other one, so a function that calls itself gets what it
    /// gives from the block that does not. `hint` is the type the place of
    /// its value has, when it is known, and else the `else` gets the type
    /// of the first block.
    fn branch(
        &mut self,
        condition: &'a ast::Expr,
        then: &'a ast::Block,
        otherwise: Option<&'a ast::Block>,
        hint: Option<Type>,
    ) -> Result<Expr, Error> {
        let condition = Box::new(self.typed(condition, Type::Bool)?);
        let first = self.block(then, hint)?;
        let given = first.ty();
        let (second, ty) = match otherwise {
            Some(block) => {
                let second = self.block(block, hint.or(Some(given)))?;
                let other = second.ty();
                // A block that ends with `return` or leaves its loop gives
                // no value that could differ from the other one.
                if then.leaves() {
                    (second, other)
                } else if block.leaves() {
                    (second, given)
                } else if !self.meet(other, given) {
                    let pos = block.tail.as_ref().map_or(block.end, |tail| tail.pos);
                    return Err(Error::at(
                        pos,
                        format!(
                            "this `else` gives {}, but its `if` gives {}",
                            self.a(other),
                            self.a(given)
                        ),
                    ));
                } else {
                    let ty = if given == Type::Unknown { other } else { given };
                    (second, ty)
                }
            }
            None => {
                if let Some(tail) = &then.tail
                    && !matches!(given, Type::Unit | Type::Unknown)
                {
                    return Err(Error::at(
                        tail.pos,
                        "an `if` with no `else` gives no value, end this line with `;` or add an `else`",
                    ));
                }
                (typed::Block::default(), Type::Unit)
            }
        };
        Ok(Expr {
            kind: ExprKind::If {
                condition,
                then: first,
                otherwise: second,
            },
            ty,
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
            Type::Text => return self.text_member(base, name, pos),
            Type::Function(_) => return Err(Error::at(pos, "a function has no fields")),
            Type::Handle(_) => return Err(Error::at(pos, "a handle of C has no fields")),
            Type::Array(_) | Type::Dict(_) => {
                let array = matches!(base.ty, Type::Array(_));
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
            Type::Unknown => {
                return Ok(Expr {
                    kind: ExprKind::Part {
                        base: Box::new(base),
                        reals: 0..0,
                    },
                    ty: Type::Unknown,
                });
            }
        };
        let fields = &tables.structs[owner].fields;
        if let Some(index) = fields.iter().position(|field| field.name == name) {
            return Ok(self.field_of(base, owner, index));
        }
        match tables.method(owner, name) {
            Some(method) => self.read(method, Some(base), pos),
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
        Ok(Expr {
            kind: ExprKind::Literal(values),
            ty: Type::Struct(owner),
        })
    }

    /// A value of a template struct, like `Pair { first: 1 second: 2 }`.
    /// Its values say what `T` is, and it is a value of the copy of the
    /// struct for that type. `hint` is the type of its place, when it is
    /// known: a copy of the same struct there says what `T` is first.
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
        let known = match hint {
            Some(Type::Struct(owner)) => tables.copied[owner]
                .filter(|(made, of)| *made == template && tables.settled(*of))
                .map(|(_, of)| of),
            _ => None,
        };
        if let Some(case) = found.source.cases.first() {
            return Err(self.enum_literal(&case.name, name, pos));
        }
        let fields = &found.source.fields;
        let mut given = vec![false; fields.len()];
        // What `T` is, as far as the place and the values read so far
        // told it.
        let mut told = known;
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
            // A function whose type has a `T` that is not known yet is
            // read behind the other values, which say what `T` is.
            if told.is_none() && matches!(pattern, Pattern::Function(..)) && pattern.any() {
                waiting.push(None);
                continue;
            }
            if told.is_some() || !pattern.any() {
                // A copy the type needs can be not made yet. The value
                // waits for it then.
                let wanted = self.filled(pattern, told, init.value.pos);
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
        self.settle_for(&pairs, known);
        let mut values = Vec::with_capacity(inits.len());
        let mut of = known;
        for (index, value, place) in read {
            let pattern = &found.fields[index];
            let ty = self.now(value.ty);
            if !tables.fits(pattern, ty, &mut of) {
                if let Some(wanted) = self.filled(pattern, of, place) {
                    self.wish(&value, wanted);
                }
                let problem = self.misfit(pattern, of, ty, &format!("this `{name}`"));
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
        // No value says what `T` is while the type of each is not known.
        let Some(of) = of else {
            return Ok(unknown());
        };
        let Some(&owner) = tables.struct_copies.get(&(template, of)) else {
            self.wants.push(Want::Struct { template, of, pos });
            return Ok(unknown());
        };
        let values = values
            .into_iter()
            .map(|(index, value)| (part(&tables.structs, owner, index).start, value))
            .collect();
        Ok(Expr {
            kind: ExprKind::Literal(values),
            ty: Type::Struct(owner),
        })
    }

    /// The error text for a value that does not fit a type with a `T` in
    /// it. `of` is the `T` the values before gave, and `around` names
    /// what they stand in, like `this call`.
    pub(super) fn misfit(
        &self,
        pattern: &Pattern,
        of: Option<Type>,
        found: Type,
        around: &str,
    ) -> String {
        match (pattern, of) {
            (Pattern::Any, Some(known)) => format!(
                "`{ANY}` is {} in {around}, but this is {}",
                self.a(known),
                self.a(found)
            ),
            _ => format!(
                "{} is needed here, but this is {}",
                self.tables.wanted(pattern, of),
                self.a(found)
            ),
        }
    }

    /// Where a value lives, when it is a local, a field inside one, or an
    /// element or a value of a key of an array or a dictionary there.
    pub(super) fn place(&self, expr: &Expr) -> Option<Place> {
        let (base, into) = match &expr.kind {
            ExprKind::Local(local) => {
                return Some(Place {
                    local: *local,
                    reals: 0..self.size(expr.ty),
                    hops: Vec::new(),
                    ty: expr.ty,
                });
            }
            ExprKind::Part { base, reals } => {
                let mut outer = self.place(base)?;
                let span = match outer.hops.last_mut() {
                    Some(hop) => {
                        hop.whole = false;
                        &mut hop.reals
                    }
                    None => &mut outer.reals,
                };
                let start = span.start;
                *span = start + reals.start..start + reals.end;
                outer.ty = expr.ty;
                return Some(outer);
            }
            ExprKind::Element { base, index } => (base, Inside::Element((**index).clone())),
            ExprKind::Value { base, key } => (base, Inside::Value((**key).clone())),
            _ => return None,
        };
        let mut outer = self.place(base)?;
        outer.hops.push(Hop {
            into,
            reals: 0..self.size(expr.ty),
            whole: true,
        });
        outer.ty = expr.ty;
        Some(outer)
    }

    /// What the local of a place is, like ``` `x` is a parameter ```, when
    /// it must stay as it is: a parameter, or the counter of a loop. A
    /// change of `self` is allowed and noted: it makes the method a
    /// changing one.
    pub(super) fn fixed(&mut self, place: &Place, pos: Pos) -> Option<String> {
        let local = &self.locals[place.local];
        if self.floor.is_some_and(|floor| place.local < floor) {
            return Some(format!(
                "`{}` is a copy of a name of the code around this function",
                local.name
            ));
        }
        match local.kind {
            Kind::Variable => None,
            Kind::SelfValue => {
                if self.changes.is_none() {
                    self.changes = Some(pos);
                }
                None
            }
            Kind::Parameter => Some(format!("`{}` is a parameter", local.name)),
            Kind::Counter => Some(format!("`{}` is the counter of its loop", local.name)),
            Kind::Element => Some(format!("`{}` is the element of its loop", local.name)),
        }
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
            | Type::Handle(_) => {
                format!("a `{}`", self.type_name(ty))
            }
            Type::Unit => "no value".to_string(),
            Type::Unknown => "a value".to_string(),
            Type::Open(_) => "a number".to_string(),
        }
    }
}

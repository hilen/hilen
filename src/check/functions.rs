//! Functions as values. A function written in place is a value that names
//! `a`, like the `2 * a` of `xs.map(2 * a)`, and `b` when it takes a second
//! value. It is read inside the code around it and sees the names there.
//! Then it becomes a function of its own, which gets a copy of each of
//! those names it uses. A named function is passed by its name alone.

use std::{
    collections::HashSet,
    mem::{replace, take},
};

use super::{
    Tables,
    body::{Kind, Scope, symbol},
    call::wrong_count,
    captures::{names, renumber},
    expr::unknown,
    names::Seen,
    template::{Callee, Pattern, Told},
};
use crate::{
    ast::{self, ExprKind as Source, PARAM, SECOND, function_type},
    error::{Error, Pos},
    typed::{Block, Expr, ExprKind, Function, Type, heap::HeapOp},
};

/// The names a function written in place takes its values by.
pub(super) const VALUES: [&str; 2] = [PARAM, SECOND];

/// Refuses `a` and `b` as a name that code declares.
pub(super) fn free_name(name: &str, pos: Pos) -> Result<(), Error> {
    if VALUES.contains(&name) {
        return Err(Error::at(
            pos,
            format!(
                "`{name}` is the name of a value a function takes, so nothing else can have this name"
            ),
        ));
    }
    Ok(())
}

/// Puts the functions made for function values behind the functions of the
/// program, each symbol once: 2 functions can pass the same named function.
pub(super) fn add_values(values: Vec<Function>, functions: &mut Vec<Function>) {
    let mut seen = HashSet::new();
    for function in values {
        if seen.insert(function.symbol.clone()) {
            functions.push(function);
        }
    }
}

impl Tables<'_> {
    /// The type of a function that takes values of the types `takes` and
    /// gives one of the type `gives`.
    pub(super) fn function_of(&self, takes: Vec<Type>, gives: Type) -> Type {
        let mut callables = self.callables.borrow_mut();
        let wanted = (takes, gives);
        let at = match callables.iter().position(|known| *known == wanted) {
            Some(at) => at,
            None => {
                callables.push(wanted);
                callables.len() - 1
            }
        };
        Type::Function(at)
    }

    /// What the function type at `at` takes and gives.
    pub(super) fn callable(&self, at: usize) -> (Vec<Type>, Type) {
        self.callables.borrow()[at].clone()
    }

    /// The function type at `at` as the source writes it.
    pub(super) fn function_name(&self, at: usize) -> String {
        let (takes, gives) = self.callable(at);
        let one = matches!(takes.as_slice(), [only] if !matches!(only, Type::Function(_)));
        let taken: Vec<String> = takes.iter().map(|ty| self.type_name(*ty)).collect();
        function_type(&taken, one, &self.type_name(gives))
    }
}

impl<'a> Scope<'a> {
    /// The value at a place that wants a function which takes values of
    /// the types `takes`. `gives` is what the function has to give, None
    /// where its body says that. A bare name of a named function is that
    /// function, and a value that names `a` or `b` is the body of a new
    /// one. None for any other value: it is a function already and is
    /// read like every value.
    pub(super) fn function_value(
        &mut self,
        source: &'a ast::Expr,
        takes: &[Type],
        gives: Option<Type>,
    ) -> Result<Option<Expr>, Error> {
        if let Some(found) = self.by_name(source)? {
            return Ok(Some(found));
        }
        if !names(source, takes.len() > 1) {
            return Ok(None);
        }
        self.in_place(source, takes, gives).map(Some)
    }

    /// A value of a call that has to be a function which takes values of
    /// the types `takes`. `gives` is what it has to give, None where the
    /// function itself says that.
    pub(super) fn function_arg(
        &mut self,
        source: &'a ast::Expr,
        takes: &[Type],
        gives: Option<Type>,
    ) -> Result<Expr, Error> {
        let found = match self.function_value(source, takes, gives)? {
            Some(found) => found,
            None => self.value(source)?,
        };
        let ty = self.now(found.ty);
        let mut fits = !self.tables.settled(ty);
        if let Type::Function(at) = ty {
            let (taken, given) = self.tables.callable(at);
            fits = taken.len() == takes.len();
            for (one, other) in taken.iter().zip(takes) {
                fits = fits && self.meet(*one, *other);
            }
            if let Some(gives) = gives {
                fits = fits && self.meet(given, gives);
            }
        }
        if fits {
            return Ok(found);
        }
        let wanted: Vec<String> = takes.iter().map(|ty| self.a(*ty)).collect();
        Err(Error::at(
            source.pos,
            format!(
                "a function that takes {} is needed here, but this is {}",
                wanted.join(" and "),
                self.a(ty)
            ),
        ))
    }

    /// Reads the values of a call or of a struct value that wait in
    /// `read` with no value yet: the functions whose type is written with
    /// a type name. Each of `sources` is a value with the type its place is
    /// written with. A named function has its types, so it tells the types
    /// first. Then the values that are read tell them, and a function
    /// written in place gets the types of its values from that. `told`
    /// holds the types as far as they are known.
    pub(super) fn late_functions(
        &mut self,
        sources: &[(&'a ast::Expr, &Pattern)],
        read: &mut [Option<Expr>],
        told: &mut Told<'a>,
    ) -> Result<(), Error> {
        let tables = self.tables;
        if read.iter().all(Option::is_some) {
            return Ok(());
        }
        for ((source, pattern), slot) in sources.iter().zip(read.iter_mut()) {
            if slot.is_none()
                && let Some(value) = self.by_name(source)?
            {
                tables.fits(pattern, self.now(value.ty), told);
                *slot = Some(value);
            }
        }
        if !told.all() {
            let known = sources.iter().zip(read.iter());
            let pairs: Vec<(&Pattern, Type)> = known
                .filter_map(|((_, pattern), value)| Some((*pattern, value.as_ref()?.ty)))
                .collect();
            self.settle_for(&pairs, told);
            for (pattern, ty) in pairs {
                tables.fits(pattern, self.now(ty), told);
            }
        }
        for ((source, pattern), slot) in sources.iter().zip(read.iter_mut()) {
            if slot.is_some() {
                continue;
            }
            // A function written in place needs the types of its values.
            // What it gives can come from its body.
            let untold = match pattern {
                Pattern::Function(takes, _) => takes.iter().find_map(|ty| told.untold_in(ty)),
                _ => told.untold_in(pattern),
            };
            match untold {
                Some(missing) if names(source, true) => {
                    return Err(Error::at(
                        source.pos,
                        format!(
                            "nothing here says what `{}` is, so the `{PARAM}` of this function has no type. Give the function a place whose type is written, like `f: R -> R = 2 * {PARAM}`",
                            told.name(missing)
                        ),
                    ));
                }
                Some(_) => {}
                None => self.hint = self.filled(pattern, told, source.pos),
            }
            let value = self.value(source)?;
            tables.fits(pattern, self.now(value.ty), told);
            *slot = Some(value);
        }
        Ok(())
    }

    /// A named function as a value, when the source is the bare name of
    /// one that takes values. The value is a small function that calls it.
    pub(super) fn by_name(&mut self, source: &'a ast::Expr) -> Result<Option<Expr>, Error> {
        let Source::Variable(name) = &source.kind else {
            return Ok(None);
        };
        let tables = self.tables;
        let function = match self.named_function(name) {
            Some(Callee::Function(function)) => function,
            Some(Callee::Template(_)) => {
                return Err(Error::at(
                    source.pos,
                    format!(
                        "`{name}` is a template, so its name alone is no value. Write the call, like `{name}({PARAM})`"
                    ),
                ));
            }
            None => return Ok(None),
        };
        let signature = &tables.signatures[function];
        let gives = signature.result;
        if gives == Type::Unknown {
            self.waits.push(function);
            return Ok(Some(unknown()));
        }
        if gives == Type::Unit {
            return Err(Error::at(
                source.pos,
                format!("`{name}` gives no value, so it is no function value"),
            ));
        }
        let source_body = &tables.sources[function].body;
        if let ast::Body::Foreign(foreign) = source_body
            && foreign.outs.contains(&true)
        {
            return Err(Error::at(
                source.pos,
                format!(
                    "C gives a value back through a parameter of `{name}`, so it is no function value"
                ),
            ));
        }
        let ty = tables.function_of(signature.params.clone(), gives);
        let mut locals = vec![ty];
        locals.extend(signature.params.iter().copied());
        // A heap the function takes moves on to it.
        let args = locals
            .iter()
            .enumerate()
            .skip(1)
            .map(|(local, ty)| Expr {
                kind: match ty {
                    Type::Heap(_) => ExprKind::Heap(HeapOp::Move { local, reals: 0..1 }),
                    _ => ExprKind::Local(local),
                },
                ty: *ty,
            })
            .collect();
        let taking = locals
            .iter()
            .enumerate()
            .filter(|(_, ty)| matches!(ty, Type::Heap(_)))
            .map(|(local, _)| local)
            .collect();
        let kind = if matches!(source_body, ast::Body::Foreign(_)) {
            ExprKind::Foreign {
                function,
                args,
                outs: Vec::new(),
            }
        } else {
            ExprKind::Call {
                function,
                args,
                changed: None,
            }
        };
        let call = Expr { kind, ty: gives };
        let called = symbol(tables, signature, tables.sources[function]);
        let symbol = format!("{called}.value");
        self.closures.push(Function {
            symbol: symbol.clone(),
            pos: source.pos,
            params: locals.len(),
            changed_params: Vec::new(),
            taking,
            locals,
            result: gives,
            changing: false,
            body: Some(Block {
                steps: Vec::new(),
                tail: Some(Box::new(call)),
            }),
            ready: false,
            shared: false,
            captures: Some(Vec::new()),
            foreign: None,
            on_use: false,
        });
        Ok(Some(Expr {
            kind: ExprKind::Closure {
                symbol,
                captures: Vec::new(),
            },
            ty,
        }))
    }

    /// The named function a bare name means where a function is wanted:
    /// one that takes values, when no local, no field or method of the
    /// struct of the method and no constant has the name.
    fn named_function(&self, name: &str) -> Option<Callee> {
        let tables = self.tables;
        if self.find(name).is_some() {
            return None;
        }
        if let Some(Type::Struct(owner)) = self.signature.owner {
            let fields = &tables.structs[owner].fields;
            if fields.iter().any(|field| field.name == name) || tables.method(owner, name).is_some()
            {
                return None;
            }
        }
        let constant = tables.constant_names.seen(tables.world, self.unit, name);
        if !matches!(constant, Seen::None) {
            return None;
        }
        match tables.function(self.unit, name) {
            Seen::One(callee) if tables.takes(callee) > 0 => Some(callee),
            Seen::One(_) | Seen::None | Seen::Many(_) => None,
        }
    }

    /// A function written in place: the source is its body, where `a` is
    /// its first value and `b` its second.
    fn in_place(
        &mut self,
        source: &'a ast::Expr,
        takes: &[Type],
        gives: Option<Type>,
    ) -> Result<Expr, Error> {
        if takes.len() > VALUES.len() {
            return Err(Error::at(
                source.pos,
                format!(
                    "a function written in place takes 1 or 2 values, `{PARAM}` and `{SECOND}`, but one of {} values is needed here. Write a named function and pass its name",
                    takes.len()
                ),
            ));
        }
        // Each local from here on is one of the new function.
        let floor = self.locals.len();
        let outer = self.visible.clone();
        // The `a` and the `b` of the code around it are not seen inside.
        let locals = &self.locals;
        self.visible
            .retain(|local| !VALUES.contains(&locals[*local].name));
        // A function value takes the heap of a parameter of a heap type.
        for (name, ty) in VALUES.into_iter().zip(takes) {
            let kind = if matches!(ty, Type::Heap(_)) {
                Kind::Taken
            } else {
                Kind::Parameter
            };
            self.declare(name, *ty, kind);
        }
        let loops = replace(&mut self.loops, 0);
        let around = self.floor.replace(floor);
        let weakened = self.weaken_around(floor);
        let read = self.body_value(source, gives);
        self.loops = loops;
        self.floor = around;
        self.visible = outer;
        let own: Vec<Type> = self.locals.drain(floor..).map(|local| local.ty).collect();
        let (inside, around): (Vec<usize>, Vec<usize>) = take(&mut self.changed_params)
            .into_iter()
            .partition(|local| *local >= floor);
        self.changed_params = around;
        let changed_params = inside.iter().map(|local| 1 + local - floor).collect();
        let mut body = read?;
        // The new function has the value itself as its first local, then
        // its own locals, then a copy of each name of the code around it
        // that the body uses.
        let mut taken: Vec<usize> = Vec::new();
        renumber(&mut body, &mut |local| {
            if local >= floor {
                return 1 + local - floor;
            }
            let at = match taken.iter().position(|known| *known == local) {
                Some(at) => at,
                None => {
                    taken.push(local);
                    taken.len() - 1
                }
            };
            1 + own.len() + at
        });
        let gives = gives.unwrap_or(body.ty);
        let ty = self.tables.function_of(takes.to_vec(), gives);
        let mut locals = vec![ty];
        locals.extend(own);
        let first = locals.len();
        locals.extend(taken.iter().map(|local| self.now(self.locals[*local].ty)));
        self.unweaken(&weakened);
        let mut captures = Vec::with_capacity(taken.len());
        for local in &taken {
            captures.push(self.captured(*local, source.pos)?);
        }
        let symbol = format!("{}.fn{}", self.symbol, self.numbered);
        self.numbered += 1;
        self.closures.push(Function {
            symbol: symbol.clone(),
            pos: source.pos,
            locals,
            params: 1 + takes.len(),
            changed_params,
            taking: (1..1 + takes.len())
                .filter(|at| matches!(takes[at - 1], Type::Heap(_)))
                .collect(),
            result: gives,
            changing: false,
            body: Some(Block {
                steps: Vec::new(),
                tail: Some(Box::new(body)),
            }),
            ready: false,
            shared: false,
            captures: Some((first..first + taken.len()).collect()),
            foreign: None,
            on_use: false,
        });
        Ok(Expr {
            kind: ExprKind::Closure { symbol, captures },
            ty,
        })
    }

    /// The body of a function written in place, as a value of the type
    /// `gives` when that is known.
    fn body_value(&mut self, source: &'a ast::Expr, gives: Option<Type>) -> Result<Expr, Error> {
        self.hint = gives;
        let mut found = self.value(source)?;
        match gives {
            Some(gives) => self.fitted(found, gives, source.pos),
            None => {
                found.ty = self.pin(found.ty);
                Ok(found)
            }
        }
    }

    /// A call of a function that a value holds, like `f(2)`. `name` is
    /// what the source calls it by.
    pub(super) fn call_value(
        &mut self,
        function: Expr,
        name: &str,
        args: &'a [ast::Expr],
        pos: Pos,
    ) -> Result<Expr, Error> {
        let Type::Function(at) = function.ty else {
            return Ok(unknown());
        };
        let (takes, gives) = self.tables.callable(at);
        if args.len() != takes.len() {
            return Err(wrong_count(name, takes.len(), args.len(), pos));
        }
        let mut values = Vec::with_capacity(args.len());
        for (arg, wanted) in args.iter().zip(takes) {
            values.push(self.lent(arg, wanted)?);
        }
        Ok(Expr {
            kind: ExprKind::CallValue {
                function: Box::new(function),
                args: values,
            },
            ty: gives,
        })
    }
}

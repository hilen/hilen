//! Functions as values. A function written in place is a value that names
//! `a`, like the `2 * a` of `xs.map(2 * a)`, and `b` when it takes a second
//! value. It is read inside the code around it and sees the names there.
//! Then it becomes a function of its own, which gets a copy of each of
//! those names it uses. A named function is passed by its name alone.

use std::{
    collections::HashSet,
    iter::once,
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
    ast::{self, ExprKind as Source, Named, PARAM, SECOND, function_type},
    error::{Error, Pos},
    typed::{Block, Expr, ExprKind, Function, Type, heap::HeapOp},
};

/// The names a function written in place takes its values by.
pub(super) const VALUES: [&str; 2] = [PARAM, SECOND];

/// The name C mode gives the first local of a function value, the value
/// itself.
const ITSELF: &str = "itself";

/// The body of a function made in place: a value that names `a` or `b`,
/// or the block of one with its head written.
#[derive(Clone, Copy)]
enum Body<'a> {
    Value(&'a ast::Expr),
    Block(&'a ast::Block),
}

/// Refuses `a` and `b` as a name that code declares in a function that
/// takes a value by one of them with no name written.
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
        if matches!(source.kind, Source::Lambda(_)) {
            return self.lambda(source, Some((takes, gives))).map(Some);
        }
        if !names(source, takes.len() > 1) {
            return Ok(None);
        }
        self.in_place(source, takes, gives).map(Some)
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
        // A written number whose type name a function written in place
        // takes stays open for it, so the body of the function tells its
        // type, like the `0` of `xs.fold(0, a + b)` of an array of `F64`.
        for ((_, pattern), value) in sources.iter().zip(read.iter()) {
            let Some(value) = value else {
                continue;
            };
            let ty = self.now(value.ty);
            if let Pattern::Param(at) = pattern
                && matches!(ty, Type::Open(_))
                && told.get(*at).is_none()
                && sources.iter().any(|(_, other)| {
                    matches!(other, Pattern::Function(takes, _) if takes.iter().any(|taken| taken.holds(*at)))
                })
            {
                told.set(*at, ty);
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
                // A try of a template reads the function in its copies.
                Some(_) if self.trying() => {
                    *slot = Some(unknown());
                    continue;
                }
                Some(missing) if names(source, true) => {
                    return Err(Error::at(
                        source.pos,
                        format!(
                            "nothing here says what `{}` is, so the `{PARAM}` of this function has no type. Give the function a place whose type is written, like `f: F64 -> F64 = 2 * {PARAM}`",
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
        if tables.sources[function].asynchronous {
            return Err(Error::at(
                source.pos,
                "call the async function to create a future",
            ));
        }
        if !signature.mutates.is_empty() {
            return Err(Error::at(
                source.pos,
                format!("`{name}` changes an argument, so call it directly"),
            ));
        }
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
        // Function values borrow their arguments except for heaps.
        for (index, &ty) in signature.params.iter().enumerate() {
            if signature.takes.contains(&index)
                && !matches!(ty, Type::Heap(_))
                && let Some(why) = tables.not_cloned(ty)
            {
                return Err(Error::at(
                    source.pos,
                    format!("the argument of `{name}` cannot be cloned, {why}"),
                ));
            }
        }
        let args = locals
            .iter()
            .enumerate()
            .skip(1)
            .map(|(local, ty)| Expr {
                kind: match ty {
                    Type::Heap(_) => ExprKind::Heap(HeapOp::Move { local, reals: 0..1 }),
                    _ if signature.takes.contains(&(local - 1)) => {
                        ExprKind::Cloned(Box::new(Expr {
                            kind: ExprKind::Local(local),
                            ty: *ty,
                        }))
                    }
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
        let written = &tables.sources[function].params;
        let names = once(ITSELF.to_string())
            .chain((0..signature.params.len()).map(|at| {
                written
                    .get(at)
                    .map_or_else(|| format!("value{at}"), |param| param.name.clone())
            }))
            .collect();
        self.closures.push(Function {
            symbol: symbol.clone(),
            label: None,
            pos: source.pos,
            names,
            params: locals.len(),
            changed_params: Vec::new(),
            taking,
            lent: Vec::new(),
            dropped: Vec::new(),
            locals,
            result: gives,
            method_of: None,
            struct_method: false,
            changing: false,
            body: Some(Block {
                drops: Vec::new(),
                lines: None,
                steps: Vec::new(),
                tail: Some(Box::new(call)),
            }),
            ready: false,
            shared: false,
            captures: Some(Vec::new()),
            foreign: None,
            import_c: None,
            asynchronous: false,
            on_use: false,
        });
        Ok(Some(Expr {
            kind: ExprKind::Closure {
                symbol,
                captures: Vec::new(),
                lent: Vec::new(),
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
        let (made, _) = self.made(source.pos, &VALUES, takes, gives, Body::Value(source))?;
        Ok(made)
    }

    /// A function made in place with its head written, like
    /// `fn[step](a: F64) -> F64 { return a + step }`. `wanted` is what the
    /// place of the value takes and gives, when it wants a function.
    pub(super) fn lambda(
        &mut self,
        source: &'a ast::Expr,
        wanted: Option<(&[Type], Option<Type>)>,
    ) -> Result<Expr, Error> {
        let Source::Lambda(lambda) = &source.kind else {
            return Ok(unknown());
        };
        let ast::Lambda {
            captures,
            params,
            result,
            body,
        } = lambda.as_ref();
        let mut takes = Vec::with_capacity(params.len());
        for param in params {
            takes.push(self.written(&param.ty)?);
        }
        if let Some((wanted, _)) = wanted {
            let fits = wanted.len() == takes.len()
                && takes
                    .iter()
                    .zip(wanted)
                    .all(|(one, other)| self.meet(*one, *other));
            if !fits {
                let wanted: Vec<String> = wanted.iter().map(|ty| self.a(*ty)).collect();
                let found: Vec<String> = takes.iter().map(|ty| self.a(*ty)).collect();
                return Err(Error::at(
                    source.pos,
                    format!(
                        "a function that takes {} is needed here, but this one takes {}",
                        wanted.join(" and "),
                        found.join(" and ")
                    ),
                ));
            }
        }
        let written = match result {
            Some(result) => Some(self.written(result)?),
            None => None,
        };
        let gives = written.or_else(|| wanted.and_then(|(_, gives)| gives));
        let names: Vec<&str> = params.iter().map(|param| param.name.as_str()).collect();
        let (made, taken) = self.made(source.pos, &names, &takes, gives, Body::Block(body))?;
        if let Some(listed) = captures {
            self.copies_fit(&taken, listed, source.pos)?;
        }
        Ok(made)
    }

    /// The names a function made in place copies, `listed` in its `[ ]`,
    /// are the ones of the code around it that its body uses, `taken`.
    fn copies_fit(&mut self, taken: &[usize], listed: &[Named], pos: Pos) -> Result<(), Error> {
        for named in listed {
            let Some(&local) = taken
                .iter()
                .find(|local| self.locals[**local].name == named.name)
            else {
                continue;
            };
            if self.reads_in_place(local) {
                self.found.note_lent(named.pos);
            } else if self.tables.written_lent.contains(&named.pos) {
                return Err(Error::at(
                    named.pos,
                    format!(
                        "the function keeps `{}`, so no `&` stands in front of it",
                        named.name
                    ),
                ));
            }
        }
        let used: Vec<&str> = taken.iter().map(|local| self.locals[*local].name).collect();
        if let Some(extra) = listed
            .iter()
            .find(|named| !used.contains(&named.name.as_str()))
        {
            return Err(Error::at(
                extra.pos,
                format!(
                    "the function does not use `{}` of the code around it, so `{}` does not stand in its `[ ]`",
                    extra.name, extra.name
                ),
            ));
        }
        if let Some(missing) = used
            .iter()
            .find(|name| !listed.iter().any(|named| named.name == **name))
        {
            let pos = listed.first().map_or(pos, |named| named.pos);
            return Err(Error::at(
                pos,
                format!(
                    "the function uses `{missing}` of the code around it, so `{missing}` stands in its `[ ]`"
                ),
            ));
        }
        Ok(())
    }

    /// The function made in place at `pos`, which takes values named
    /// `names` of the types `takes`, with its body. `gives` is what it has
    /// to give, None where its body says that. The locals of the code
    /// around it that the body uses come back too.
    fn made(
        &mut self,
        pos: Pos,
        names: &[&'a str],
        takes: &[Type],
        gives: Option<Type>,
        source: Body<'a>,
    ) -> Result<(Expr, Vec<usize>), Error> {
        // Each local from here on is one of the new function.
        let floor = self.locals.len();
        let outer = self.visible.clone();
        // The names of its values in the code around it are not seen
        // inside.
        let own = &names[..takes.len().min(names.len())];
        let locals = &self.locals;
        self.visible
            .retain(|local| !own.contains(&locals[*local].name));
        // A function value takes the heap of a parameter of a heap type.
        for (name, ty) in names.iter().zip(takes) {
            let kind = if matches!(ty, Type::Heap(_)) {
                Kind::Taken
            } else {
                Kind::Parameter
            };
            self.declare(name, *ty, kind);
        }
        let loops = replace(&mut self.loops, 0);
        let unnamed = matches!(source, Body::Value(_));
        let unnamed_around = replace(&mut self.unnamed_values, unnamed);
        let around = self.floor.replace(floor);
        let weakened = self.weaken_around(floor);
        // A temporary in a closure belongs to the call, never to the enclosing line.
        let outer_lines = take(&mut self.lines);
        let outer_waiting = take(&mut self.waiting);
        self.open_line(None);
        let read = match source {
            Body::Value(value) => self.body_value(value, gives),
            Body::Block(block) => self.body_block(block, gives, pos),
        };
        let pending = self.close_line();
        self.lines = outer_lines;
        self.waiting = outer_waiting;
        self.dropped.extend_from_slice(&pending);
        let drops = pending.into_iter().map(|local| 1 + local - floor).collect();
        self.loops = loops;
        self.unnamed_values = unnamed_around;
        self.floor = around;
        self.visible = outer;
        self.loans.leave_closure(floor);
        let lent: Vec<usize> = self
            .lent_locals(floor..self.locals.len())
            .into_iter()
            .map(|local| 1 + local - floor)
            .collect();
        let (own, own_names): (Vec<Type>, Vec<String>) = self
            .locals
            .drain(floor..)
            .map(|local| (local.ty, local.name.to_string()))
            .unzip();
        let (inside, around): (Vec<usize>, Vec<usize>) = take(&mut self.changed_params)
            .into_iter()
            .partition(|local| *local >= floor);
        self.changed_params = around;
        let changed_params = inside.iter().map(|local| 1 + local - floor).collect();
        let (inside, around): (Vec<usize>, Vec<usize>) = take(&mut self.dropped)
            .into_iter()
            .partition(|local| *local >= floor);
        self.dropped = around;
        let dropped = inside.iter().map(|local| 1 + local - floor).collect();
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
        let names = once(ITSELF.to_string())
            .chain(own_names)
            .chain(
                taken
                    .iter()
                    .map(|local| self.locals[*local].name.to_string()),
            )
            .collect();
        self.unweaken(&weakened);
        let mut captures = Vec::with_capacity(taken.len());
        let mut in_place = Vec::with_capacity(taken.len());
        for local in &taken {
            in_place.push(self.reads_in_place(*local));
            captures.push(self.captured(*local, pos)?);
        }
        if let Body::Value(_) = source {
            let copies = taken
                .iter()
                .map(|local| {
                    let lent = if self.reads_in_place(*local) { "&" } else { "" };
                    format!("{lent}{}", self.locals[*local].name)
                })
                .collect();
            self.note_lambda(pos, takes.to_vec(), gives, copies);
        }
        let symbol = format!("{}.fn{}", self.symbol, self.numbered);
        self.numbered += 1;
        self.closures.push(Function {
            symbol: symbol.clone(),
            label: None,
            pos,
            locals,
            names,
            params: 1 + takes.len(),
            changed_params,
            taking: (1..1 + takes.len())
                .filter(|at| matches!(takes[at - 1], Type::Heap(_)))
                .collect(),
            // A call reads the copies in the block of the value.
            lent: lent.into_iter().chain(first..first + taken.len()).collect(),
            dropped,
            result: gives,
            method_of: None,
            struct_method: false,
            changing: false,
            body: Some(Block {
                drops,
                lines: None,
                steps: Vec::new(),
                tail: Some(Box::new(body)),
            }),
            ready: false,
            shared: false,
            captures: Some((first..first + taken.len()).collect()),
            foreign: None,
            import_c: None,
            asynchronous: false,
            on_use: false,
        });
        Ok((
            Expr {
                kind: ExprKind::Closure {
                    symbol,
                    captures,
                    lent: in_place,
                },
                ty,
            },
            taken,
        ))
    }

    /// The block of a function made in place with its head written, as a
    /// value of the type `gives` when that is known. A `return` in it
    /// leaves that function.
    fn body_block(
        &mut self,
        block: &'a ast::Block,
        gives: Option<Type>,
        pos: Pos,
    ) -> Result<Expr, Error> {
        let around = self.lambda.replace((gives, None));
        let read = self.block(block, gives);
        let head = replace(&mut self.lambda, around);
        let mut read = read?;
        let returned = head.and_then(|(_, returns)| returns);
        let ty = match (gives, &read.tail, returned) {
            (Some(gives), _, _) => gives,
            (None, Some(tail), _) => self.pin(tail.ty),
            (None, None, Some(returned)) => returned,
            (None, None, None) => Type::Unit,
        };
        if let (Some(gives), Some(tail)) = (gives, read.tail.take()) {
            let at = block.tail.as_ref().map_or(pos, |tail| tail.pos);
            read.tail = Some(Box::new(self.fitted(*tail, gives, at)?));
        }
        Ok(Expr {
            kind: ExprKind::Block(read),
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
            values.push(self.lent(arg, wanted, false)?);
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

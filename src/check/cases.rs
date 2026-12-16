//! The enums of a body: a case as a value, and a match, which runs the arm
//! of the case a value is.
//!
//! A match reads a local or a field of one where it is. It keeps any
//! other value in a local no name can mean, and runs the arm of its case.

use std::{iter::repeat_n, mem::take};

use super::{
    RECEIVER,
    body::{Kind, Local, Scope},
    expr::unknown,
    heap::{is_named, is_place},
    template::{Generics, Named, Pattern, Want},
};
use crate::{
    ast::{self, BOOL, Bind, TypeName},
    error::{Error, Pos},
    layout::case_parts,
    names::starts_capital,
    number::Whole,
    typed::{self, Expr, ExprKind, Place, Statement as Step, Type, heap::HeapOp},
};

/// The case a value names.
#[derive(Clone, Copy)]
pub(super) enum Found {
    /// A case of an enum that is no template, or of a copy of a template.
    Case { owner: usize, case: usize },
    /// A case of a template enum, whose values say what `T` is.
    Template { template: usize, case: usize },
}

impl<'a> Scope<'a> {
    /// The case a capital name with no enum in front of it means: one of
    /// the type the place of the value has, or inside a method of an enum
    /// one of that enum.
    pub(super) fn bare_case(&self, name: &str, hint: Option<Type>) -> Option<Found> {
        if !starts_capital(name) {
            return None;
        }
        let tables = self.tables;
        let case_of = |ty: Option<Type>| {
            let Some(Type::Struct(owner)) = ty else {
                return None;
            };
            let cases = &tables.structs[owner].cases;
            let case = cases.iter().position(|case| case.name == name)?;
            Some(Found::Case { owner, case })
        };
        case_of(hint).or_else(|| case_of(self.signature.owner))
    }

    /// The case a value names, with its enum in front of it, like `Ip.V4`,
    /// or with none. None while the type of its place is not known yet,
    /// which a later pass knows.
    pub(super) fn find_case(
        &self,
        ty: Option<&TypeName>,
        name: &str,
        pos: Pos,
        hint: Option<Type>,
    ) -> Result<Option<Found>, Error> {
        let tables = self.tables;
        let Some(ty) = ty else {
            if let Some(found) = self.bare_case(name, hint) {
                return Ok(Some(found));
            }
            if self.later_case(name, hint) {
                return Ok(None);
            }
            return Err(self
                .unknown_case(name, pos)
                .unwrap_or_else(|| Error::at(pos, format!("unknown case `{name}`"))));
        };
        let no_case = || Error::at(pos, format!("`{}` has no case `{name}`", ty.name));
        let no_enum = || {
            Error::at(
                ty.pos,
                format!("`{}` is a struct, only an enum has cases", ty.name),
            )
        };
        match tables.named(ty)? {
            Some(Named::Handle(_)) => Err(Error::at(
                ty.pos,
                format!("`{}` is a handle of C, only an enum has cases", ty.name),
            )),
            Some(Named::Struct(owner)) => {
                let cases = &tables.structs[owner].cases;
                if cases.is_empty() {
                    return Err(no_enum());
                }
                let case = cases
                    .iter()
                    .position(|case| case.name == name)
                    .ok_or_else(no_case)?;
                Ok(Some(Found::Case { owner, case }))
            }
            Some(Named::Template(template)) => {
                let cases = &tables.struct_templates[template].source.cases;
                if cases.is_empty() {
                    return Err(no_enum());
                }
                let case = cases
                    .iter()
                    .position(|case| case.name == name)
                    .ok_or_else(no_case)?;
                // A place whose type is known says what `T` is.
                match hint {
                    Some(Type::Struct(owner))
                        if tables.copied[owner].is_some_and(|(made, _)| made == template) =>
                    {
                        Ok(Some(Found::Case { owner, case }))
                    }
                    Some(Type::Unknown) => Ok(None),
                    _ => Ok(Some(Found::Template { template, case })),
                }
            }
            None => Err(Error::at(ty.pos, format!("unknown enum `{}`", ty.name))),
        }
    }

    /// The enum written in front of the case of an arm is the type of the
    /// value of the match. A template enum with no types written, like
    /// `Option`, fits each of its copies.
    pub(super) fn arm_owner(&self, written: &TypeName, value: Type) -> Result<(), Error> {
        let tables = self.tables;
        let fits = match (tables.named(written)?, value) {
            (Some(Named::Struct(owner)), Type::Struct(of)) => owner == of,
            (Some(Named::Template(template)), Type::Struct(of)) => {
                tables.copied[of].is_some_and(|(made, _)| made == template)
            }
            _ => false,
        };
        if fits {
            return Ok(());
        }
        Err(Error::at(
            written.pos,
            format!(
                "the value of this match is `{}`, so its arms have no case of `{}`",
                self.type_name(value),
                written.name
            ),
        ))
    }

    /// A name that is a case of some enum stands where the type is not
    /// known yet: the copy of a template enum its place names is not made
    /// so far. The pass after the copy is made reads it.
    pub(super) fn later_case(&self, name: &str, hint: Option<Type>) -> bool {
        hint == Some(Type::Unknown) && !self.names_value(name) && !self.case_owners(name).is_empty()
    }

    /// The error for a capital name that no value has, when it is a case
    /// of an enum: the case needs its enum in front of it there.
    pub(super) fn unknown_case(&self, name: &str, pos: Pos) -> Option<Error> {
        let message = match self.case_owners(name).as_slice() {
            [] => return None,
            [owner] => format!(
                "`{name}` is a case of `{owner}`, write `{owner}.{name}` where the type is not known"
            ),
            many => {
                let quoted: Vec<String> = many.iter().map(|owner| format!("`{owner}`")).collect();
                format!(
                    "`{name}` is a case of {}, write its enum in front of it",
                    quoted.join(" and ")
                )
            }
        };
        Some(Error::at(pos, message))
    }

    /// The enums with a case of this name, as a message names them.
    fn case_owners(&self, name: &str) -> Vec<&'a str> {
        if !starts_capital(name) {
            return Vec::new();
        }
        let tables = self.tables;
        // A template enum is named by its copy with a `T` that is not
        // known, which has the name of the template.
        tables
            .structs
            .iter()
            .enumerate()
            .filter(|(at, item)| {
                let template = tables.copied[*at].is_none_or(|(_, of)| of == Type::Unknown);
                template && item.cases.iter().any(|case| case.name == name)
            })
            .map(|(at, _)| tables.labels[at].as_str())
            .collect()
    }

    /// The error for a value of an enum written like the value of a
    /// struct, with its name and `{ }`.
    pub(super) fn enum_literal(&self, case: &str, name: &str, pos: Pos) -> Error {
        Error::at(
            pos,
            format!("`{name}` is an enum, a value of it is 1 of its cases, like `{name}.{case}`"),
        )
    }

    /// A case as a value. `args` are its values in `()`, None with no `()`.
    pub(super) fn case_value(
        &mut self,
        found: Found,
        name: &str,
        args: Option<&'a [ast::Expr]>,
        pos: Pos,
    ) -> Result<Expr, Error> {
        let tables = self.tables;
        match found {
            Found::Case { owner, case } => {
                let data = &tables.structs[owner].cases[case].data;
                let args = given(name, data.len(), args, pos)?;
                let mut values = Vec::with_capacity(args.len());
                for (arg, ty) in args.iter().zip(data) {
                    values.push(self.typed(arg, *ty)?);
                }
                self.tagged(owner, case, values, pos)
            }
            Found::Template { template, case } => {
                let patterns = &tables.struct_templates[template].cases[case];
                let args = given(name, patterns.len(), args, pos)?;
                let mut values = Vec::with_capacity(args.len());
                for arg in args {
                    values.push(self.value(arg)?);
                }
                let pairs: Vec<(&Pattern, Type)> = patterns
                    .iter()
                    .zip(values.iter().map(|value| value.ty))
                    .collect();
                let mut told = tables.struct_told(template);
                self.settle_for(&pairs, &told);
                for ((arg, pattern), value) in args.iter().zip(patterns).zip(&values) {
                    let ty = self.now(value.ty);
                    if !tables.fits(pattern, ty, &mut told) {
                        if let Some(wanted) = self.filled(pattern, &told, arg.pos) {
                            self.wish(value, wanted);
                        }
                        let problem = self.misfit(pattern, &told, ty, &format!("this `{name}`"));
                        return Err(Error::at(arg.pos, problem));
                    }
                }
                let found = &tables.struct_templates[template];
                for (at, param) in found.source.types.iter().enumerate() {
                    if told.get(at).is_none()
                        && let Some(default) = &param.default
                    {
                        let mut earlier = Generics::of_struct(&found.names[..at], true);
                        let pattern = tables.pattern(default, &mut earlier)?;
                        if told.fills(&pattern) {
                            let Some(ty) = self.filled(&pattern, &told, pos) else {
                                return Ok(unknown());
                            };
                            told.set(at, ty);
                        }
                    }
                }
                let Some(of) = tables.key(&told) else {
                    // A value whose type is not known yet can tell it later.
                    if values.iter().any(|value| !tables.settled(value.ty)) {
                        return Ok(unknown());
                    }
                    let source = tables.struct_templates[template].source;
                    return Err(Error::at(
                        pos,
                        format!(
                            "nothing here says what `{}` of `{}` is for `{name}`. It needs a place whose type is known, like a parameter or a name with its type written",
                            told.name(told.missing().unwrap_or(0)),
                            source.name
                        ),
                    ));
                };
                let Some(&owner) = tables.struct_copies.get(&(template, of)) else {
                    self.wants.push(Want::Struct { template, of, pos });
                    return Ok(unknown());
                };
                self.tagged(owner, case, values, pos)
            }
        }
    }

    /// The value of the case at `case` of the enum `owner`, with its
    /// values.
    pub(super) fn tagged(
        &self,
        owner: usize,
        case: usize,
        values: Vec<Expr>,
        pos: Pos,
    ) -> Result<Expr, Error> {
        number(case, pos)?;
        Ok(variant(owner, case, values))
    }

    /// Reads each arm of a match on a value that is not known, with a
    /// value that is not known for each name an arm gives.
    fn unknown_arms(&mut self, arms: &'a [ast::Arm], hint: Option<Type>) -> Result<(), Error> {
        // Only 1 arm runs, so each starts from the moves before the match.
        let before = self.moved.clone();
        for arm in arms {
            self.moved.clone_from(&before);
            let outer = self.visible.len();
            for bind in &arm.binds {
                if let Some(name) = &bind.name {
                    self.can_declare(name, bind.pos)?;
                    self.declare(name, Type::Unknown, Kind::Variable);
                }
            }
            self.block(&arm.body, hint)?;
            self.visible.truncate(outer);
        }
        Ok(())
    }

    /// A match: the value, and an arm for each case of it, or `_` for the
    /// cases that have none. `open` is the place of its `{` and `hint` the
    /// type the place of its value has, when it is known.
    pub(super) fn matching(
        &mut self,
        source: &'a ast::Expr,
        arms: &'a [ast::Arm],
        open: Pos,
        hint: Option<Type>,
    ) -> Result<Expr, Error> {
        if self.valued.is_some() {
            return Err(Error::at(
                open,
                "the value of a constant has no arms, a function can have them",
            ));
        }
        let value = self.value(source)?;
        let value = self.through(value);
        if let Some(found) = self.known_match(&value, arms, open, hint)? {
            return Ok(found);
        }
        let tables = self.tables;
        let owner = match value.ty {
            Type::Struct(owner) if !tables.structs[owner].cases.is_empty() => owner,
            // Its case is not known yet, the pass that knows it reads the
            // arms. The try of a template reads each of them here, with
            // values that are not known.
            Type::Unknown | Type::Args(_) => {
                if self.trying() {
                    self.unknown_arms(arms, hint)?;
                }
                return Ok(unknown());
            }
            Type::Meta(_) => {
                return Err(Error::at(
                    open,
                    format!(
                        "{} has no cases, only the value of an enum has arms",
                        self.a(value.ty)
                    ),
                ));
            }
            Type::Real | Type::Float32 | Type::Whole(_) | Type::Open(_) => {
                return Err(Error::at(
                    open,
                    "a number has no cases, only the value of an enum has arms",
                ));
            }
            Type::Bool => {
                return Err(Error::at(
                    open,
                    format!(
                        "a `{BOOL}` has no cases, only the value of an enum has arms, an `if` asks a `{BOOL}`"
                    ),
                ));
            }
            Type::Struct(_) => {
                return Err(Error::at(
                    open,
                    format!(
                        "`{}` is a struct and has no cases, only the value of an enum has arms",
                        self.type_name(value.ty)
                    ),
                ));
            }
            Type::Text
            | Type::Array(_)
            | Type::Dict(_)
            | Type::Function(_)
            | Type::Handle(_)
            | Type::Heap(_)
            | Type::Weak(_) => {
                return Err(Error::at(
                    open,
                    format!(
                        "{} has no cases, only the value of an enum has arms",
                        self.a(value.ty)
                    ),
                ));
            }
            Type::Unit => {
                return Err(Error::at(
                    source.pos,
                    "this call gives no value, so it has no case",
                ));
            }
        };
        let cases = &tables.structs[owner].cases;
        // A value that holds a heap is never copied, a place of it is read
        // where it is. A local or a field of one needs no copy either, each
        // arm copies its parts before its code can change them.
        let loan = match value.kind {
            ExprKind::Local(local) => self.loans.source(local),
            _ => self
                .loan_source(&value, source.pos)
                .map(|root| (root, source.pos)),
        };
        let value = if loan.is_none() && self.loans.owned.contains(&source.pos) {
            self.taken(value, source.pos)?
        } else {
            value
        };
        let moving = tables.moves(value.ty);
        let in_place = is_named(&value) || moving && is_place(&value);
        // A value with no name that runs a `drop` waits for the end of its
        // line, like one a dot reads.
        let held = if in_place {
            None
        } else if loan.is_some() {
            self.locals.push(Local {
                name: "",
                ty: value.ty,
                kind: Kind::Lent(None),
                declared: None,
                known: None,
            });
            Some(self.locals.len() - 1)
        } else if !is_place(&value) && tables.holds_drop(value.ty) {
            Some(self.wait(value.ty, source.pos))
        } else {
            self.locals.push(Local {
                name: "",
                ty: value.ty,
                kind: Kind::Variable,
                declared: None,
                known: None,
            });
            Some(self.locals.len() - 1)
        };
        let base = match held {
            Some(held) => self.local(held),
            None => value.clone(),
        };
        // The local an arm moves the parts that move out of: one the
        // function owns, or the one of a value of its own. None for a
        // place that is lent, whose parts an arm reads where they are, and
        // whose heaps it gets as a `Weak`.
        let mover = match value.kind {
            _ if !moving || loan.is_some() => None,
            ExprKind::Local(local)
                if matches!(self.locals[local].kind, Kind::Variable | Kind::Taken) =>
            {
                Some(local)
            }
            ExprKind::Local(local)
                if matches!(self.locals[local].kind, Kind::SelfValue)
                    && self.signature.takes.contains(&RECEIVER) =>
            {
                Some(local)
            }
            _ => held,
        };
        // The local of a lent value whose parts an arm reads in place.
        let lender = match value.kind {
            ExprKind::Local(local) if mover.is_none() => Some(local),
            _ => None,
        };
        let mut seen = vec![false; cases.len()];
        let mut rest = false;
        let mut branches = Vec::with_capacity(arms.len());
        let before = self.moved.clone();
        let declared = self.locals.len();
        let mut ends = Vec::new();
        // The moves at the end of each arm the code goes on after.
        let mut arm_ends = Vec::with_capacity(arms.len());
        // What the arms give, as far as it is known.
        let mut given: Option<Type> = None;
        for arm in arms {
            if rest {
                return Err(Error::at(
                    arm.pos,
                    "`_` stands for every case that is left, so no arm stands behind it",
                ));
            }
            let case = match &arm.case {
                None => {
                    rest = true;
                    None
                }
                Some(name) => {
                    match &arm.owner {
                        Some(written) => self.arm_owner(written, value.ty)?,
                        None => self.note_prefix(arm.pos, value.ty),
                    }
                    let Some(at) = cases.iter().position(|case| case.name == *name) else {
                        return Err(Error::at(
                            arm.pos,
                            format!("`{}` has no case `{name}`", self.type_name(value.ty)),
                        ));
                    };
                    if seen[at] {
                        return Err(Error::at(arm.pos, format!("`{name}` has an arm already")));
                    }
                    seen[at] = true;
                    Some(at)
                }
            };
            let outer = self.visible.len();
            let mut steps = Vec::new();
            let mut bound = Vec::new();
            if let Some(at) = case {
                let data = &cases[at].data;
                fits_binds(&cases[at].name, data.len(), &arm.binds, arm.pos)?;
                let mut start = case_parts(&tables.structs, owner, at).start;
                for (bind, ty) in arm.binds.iter().zip(data) {
                    let reals = start..start + self.size(*ty);
                    start = reals.end;
                    let Some(name) = &bind.name else {
                        continue;
                    };
                    if bind.ty.is_none() {
                        self.note_name(bind.pos, *ty);
                    }
                    if let Some(written) = &bind.ty {
                        let wanted = self.written(written)?;
                        if !self.meet(*ty, wanted) {
                            return Err(Error::at(
                                written.pos,
                                format!(
                                    "`{name}` is {}, but it is written as {}",
                                    self.a(*ty),
                                    self.a(wanted)
                                ),
                            ));
                        }
                    }
                    self.can_declare(name, bind.pos)?;
                    if self.find(name).is_some() {
                        return Err(Error::at(
                            bind.pos,
                            format!("`{name}` is already defined in this function"),
                        ));
                    }
                    let mut kind = Kind::Variable;
                    let part = match mover {
                        Some(local) if tables.moves(*ty) => {
                            if held != Some(local) || self.waits(local) {
                                self.moved.push((local, bind.pos));
                            }
                            Expr {
                                kind: ExprKind::Heap(HeapOp::Move {
                                    local,
                                    reals: reals.clone(),
                                }),
                                ty: *ty,
                            }
                        }
                        _ => {
                            let part = Expr {
                                kind: ExprKind::Part {
                                    base: Box::new(base.clone()),
                                    reals: reals.clone(),
                                },
                                ty: *ty,
                            };
                            if tables.moves(*ty) && !matches!(ty, Type::Heap(_)) {
                                kind = Kind::Lent(lender);
                            }
                            if loan.is_some() && matches!(kind, Kind::Lent(_)) {
                                part
                            } else {
                                self.bound(name, part, bind.pos)?
                            }
                        }
                    };
                    let local = self.declare(name, part.ty, kind);
                    if let Some((root, origin)) = loan
                        && matches!(kind, Kind::Lent(_))
                    {
                        self.loans.bind(local, root, origin);
                    }
                    bound.push(local);
                    let place = Place {
                        local,
                        reals: 0..reals.len(),
                        hops: Vec::new(),
                        ty: part.ty,
                    };
                    steps.push(Step::Set {
                        place,
                        value: part,
                        first: true,
                    });
                }
            }
            let leaves = arm.body.leaves();
            let saved = leaves.then(|| self.parted.clone());
            let mut block = self.block(&arm.body, hint.or(given))?;
            if let Some(before) = saved {
                self.parted = before;
            }
            // The names the arm gives drop at its end, but for the ones
            // that read a part where it stays.
            bound.retain(|local| !matches!(self.locals[*local].kind, Kind::Lent(_)));
            self.drop_after(&arm.body, &mut block, &bound);
            self.dropped.extend(&bound);
            self.visible.truncate(outer);
            let ty = block.ty();
            // An arm that ends with `return` or leaves its loop gives no
            // value that could differ from the other arms.
            let ended = self.branch_ends(&before);
            arm_ends.push((!leaves).then(|| ended.clone()));
            if !leaves {
                ends.push(ended);
            }
            if let Some(known) = given
                && !leaves
                && !self.meet(known, ty)
            {
                let pos = arm.body.tail.as_ref().map_or(arm.pos, |tail| tail.pos);
                return Err(Error::at(
                    pos,
                    format!(
                        "this arm gives {}, but the arm before it gives {}",
                        self.a(ty),
                        self.a(known)
                    ),
                ));
            }
            if !leaves && given.is_none_or(|known| known == Type::Unknown) {
                given = Some(ty);
            }
            // The names the arm binds stand on the line of the arm, in
            // front of the lines of its own steps.
            let binds = steps.len();
            steps.append(&mut block.steps);
            block.steps = steps;
            if binds > 0 {
                let lines = block.lines.get_or_insert_default();
                lines.steps.splice(0..0, repeat_n(arm.pos.line, binds));
            }
            branches.push((case, block));
        }
        if !rest && let Some(missing) = seen.iter().position(|seen| !seen) {
            return Err(Error::at(
                open,
                format!(
                    "this match has no arm for `{}`, add one, or `_` for every case that is left",
                    cases[missing].name
                ),
            ));
        }
        // A local that moved in some arms drops at the end of the others.
        for ((arm, (_, block)), end) in arms.iter().zip(&mut branches).zip(&arm_ends) {
            if let Some(end) = end {
                let missing = self.moved_elsewhere(&before, declared, &ends, end);
                self.drop_after(&arm.body, block, &missing);
            }
        }
        self.joined(&before, ends);
        let ty = given.unwrap_or(Type::Unit);
        let kind = if let [(_, block)] = branches.as_mut_slice() {
            // 1 arm runs whatever the case is.
            ExprKind::Block(take(block))
        } else {
            ExprKind::Match {
                value: Box::new(base),
                arms: branches,
            }
        };
        let chain = Some(Expr { kind, ty });
        let steps = match held {
            Some(held) => {
                let place = Place {
                    local: held,
                    reals: 0..self.size(value.ty),
                    hops: Vec::new(),
                    ty: value.ty,
                };
                vec![Step::Set {
                    place,
                    value,
                    first: false,
                }]
            }
            None => Vec::new(),
        };
        Ok(Expr {
            kind: ExprKind::Block(typed::Block {
                drops: Vec::new(),
                lines: None,
                steps,
                tail: chain.map(Box::new),
            }),
            ty,
        })
    }
}

/// The values a case is given in `()`, when they are as many as it holds.
fn given<'e>(
    name: &str,
    holds: usize,
    args: Option<&'e [ast::Expr]>,
    pos: Pos,
) -> Result<&'e [ast::Expr], Error> {
    match args {
        None if holds == 0 => Ok(&[]),
        None => Err(Error::at(
            pos,
            format!(
                "`{name}` holds {}, write {} in `()` behind it, like `{name}(..)`",
                values(holds),
                if holds == 1 { "it" } else { "them" }
            ),
        )),
        Some(_) if holds == 0 => Err(Error::at(
            pos,
            format!("`{name}` holds no value, so it has no `()`"),
        )),
        Some(args) if args.len() == holds => Ok(args),
        Some(args) => Err(Error::at(
            pos,
            format!(
                "`{name}` holds {}, but {} given",
                values(holds),
                match args.len() {
                    1 => "1 is".to_string(),
                    count => format!("{count} are"),
                }
            ),
        )),
    }
}

/// Refuses an arm that does not name as many values as its case holds.
pub(super) fn fits_binds(name: &str, holds: usize, binds: &[Bind], pos: Pos) -> Result<(), Error> {
    if binds.len() == holds {
        return Ok(());
    }
    let message = if holds == 0 {
        format!("`{name}` holds no value, so its arm has no `()`")
    } else if binds.is_empty() {
        format!(
            "`{name}` holds {}, so its arm has a name for each right behind it, like `{name}({})`, with `_` for one it does not use",
            values(holds),
            vec!["x"; holds].join(" ")
        )
    } else {
        format!(
            "`{name}` holds {}, but this arm names {}",
            values(holds),
            binds.len()
        )
    };
    Err(Error::at(pos, message))
}

/// The type of the number of a case.
pub(super) const CASE_NUMBER: Type = Type::Whole(Whole {
    bits: 32,
    signed: false,
});

/// The number of the case at `case` of its enum, to compare the number of
/// the case of a value with.
pub(super) fn number(case: usize, pos: Pos) -> Result<Expr, Error> {
    let number = u32::try_from(case)
        .map_err(|_| Error::at(pos, "an enum has more cases than a value can tell apart"))?;
    Ok(Expr {
        kind: ExprKind::Whole(u128::from(number)),
        ty: CASE_NUMBER,
    })
}

/// The number of the case of a value of an enum.
pub(super) fn case_of(value: Expr) -> Expr {
    Expr {
        kind: ExprKind::CaseOf(Box::new(value)),
        ty: CASE_NUMBER,
    }
}

/// The value of the case at `case` of the enum `owner`, with its values.
pub(super) fn variant(owner: usize, case: usize, values: Vec<Expr>) -> Expr {
    Expr {
        kind: ExprKind::Variant { case, values },
        ty: Type::Struct(owner),
    }
}

/// A count of values as a message says it.
fn values(count: usize) -> String {
    match count {
        1 => "1 value".to_string(),
        count => format!("{count} values"),
    }
}

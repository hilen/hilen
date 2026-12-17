//! The numbers a body writes, like `0` and `2.5`, and their types. A
//! written number has no type of its own: the code around it says which
//! one it is, a later line of its function too. So a body is read 2
//! times. The first read finds the type of each written number. There
//! each one is open, 2 open numbers that meet become one, and the first
//! use that needs a type settles it. A number that no use settles is a
//! `I64`, or an `F64` when it has a `.`. The second read knows each type and
//! makes the program.
//!
//! A written number inside a value, like the ones of `[1 2 3]` or of
//! `Pair { first: 1 second: 2 }`, gets its type with that value. When a
//! later line needs the name of such a value as another type, the first
//! read notes that as a wish for the name and is done again, with the
//! wish as the type of the place the value stands in.

use std::collections::HashMap;

use super::{
    Operator,
    body::Scope,
    call::wrong_count,
    template::{Pattern, Told},
    typing::{ExpressionRule as Rule, Operation, TreeRule, operator_tree},
};
use crate::{
    ast::{self, BinaryOp, ExprKind as Source},
    error::{Error, Pos},
    number,
    typed::{Expr, ExprKind, Type},
};

/// The type of each written number of a body, by its place.
pub(super) type Decided = HashMap<Pos, Type>;

/// The type a later line needs a name as, by the place the name is
/// declared at.
pub(super) type Wishes = HashMap<Pos, Type>;

/// How many times the first read of a body is done at most. Each time it
/// is done again it has a wish for 1 more name, so it ends by itself, and
/// the limit only stops a fault of the checker.
const TRIES: usize = 16;

/// What a read of a body does with the numbers the body writes.
pub(super) enum Reading {
    /// The first read, which finds their types.
    Finds(Open),
    /// The second read, which knows them.
    Knows(Decided),
}

#[cfg(any(test, bootstrap))]
mod reference;
#[cfg(not(bootstrap))]
mod native;
#[cfg(bootstrap)]
use reference::{Slots, alone};
#[cfg(not(bootstrap))]
use native::{Slots, alone};

/// The open numbers of the first read.
#[derive(Default)]
pub(super) struct Open {
    slots: Slots,
    /// The open number of each written number, with its place.
    written: Vec<(Pos, u32)>,
    /// What the function that is read gives, as an open number, when a
    /// call of the function to itself needed it.
    own: Option<u32>,
    /// The wishes this read knows from the reads before it and the ones
    /// it found.
    wishes: Wishes,
}

impl Reading {
    /// The second read that goes after this one, with the types it found.
    fn second(&self) -> Self {
        match self {
            Self::Finds(open) => Self::Knows(open.decided()),
            Self::Knows(decided) => Self::Knows(decided.clone()),
        }
    }

    /// The type of each written number, for a read that knows them.
    pub(super) fn known(&self) -> Vec<(Pos, Type)> {
        match self {
            Self::Finds(_) => Vec::new(),
            Self::Knows(decided) => decided.iter().map(|(pos, ty)| (*pos, *ty)).collect(),
        }
    }

    fn wishes(&self) -> Wishes {
        match self {
            Self::Finds(open) => open.wishes.clone(),
            Self::Knows(_) => Wishes::new(),
        }
    }
}

/// Finds the types of the written numbers of some code. `first` does a
/// first read of the code and gives back what the read found. It is done
/// again while a read finds a new wish. What comes out is for the second
/// read.
pub(super) fn decide(mut first: impl FnMut(Reading) -> Reading) -> Reading {
    let start = |wishes: &Wishes| {
        Reading::Finds(Open {
            wishes: wishes.clone(),
            ..Open::default()
        })
    };
    let mut wishes = Wishes::new();
    let mut found = first(start(&wishes));
    for _ in 0..TRIES {
        let wished = found.wishes();
        if wished.len() == wishes.len() {
            break;
        }
        wishes = wished;
        found = first(start(&wishes));
    }
    found.second()
}

impl Open {
    fn fresh(&mut self, pos: Pos, dotted: bool) -> u32 {
        let number = self.slots.free(dotted);
        self.written.push((pos, number));
        number
    }

    fn decided(&self) -> Decided {
        let mut found: HashMap<Pos, (Type, bool)> = HashMap::new();
        for (pos, number) in &self.written {
            let (ty, dotted) = self.slots.resolve(*number);
            let settled = !matches!(ty, Type::Open(_));
            let ty = if settled { ty } else { alone(dotted) };
            // A statement like `xs[0] += 1` reads its `0` 2 times. The
            // read that a use settled tells the type.
            let known = found.get(pos).is_some_and(|(_, settled)| *settled);
            if !known {
                found.insert(*pos, (ty, settled));
            }
        }
        found.into_iter().map(|(pos, (ty, _))| (pos, ty)).collect()
    }
}

impl<'a> Scope<'a> {
    /// A type as far as the read knows it now: an open number that a use
    /// settled is of that type.
    pub(super) fn now(&self, ty: Type) -> Type {
        let (Type::Open(number), Reading::Finds(open)) = (ty, &self.reading) else {
            return ty;
        };
        open.slots.resolve(number).0
    }

    /// 2 types that have to be the same are. An open number takes the
    /// type it meets. A type that is not known yet passes, the read that
    /// knows it checks it.
    pub(super) fn meet(&mut self, one: Type, other: Type) -> bool {
        let (one, other) = (self.now(one), self.now(other));
        let Reading::Finds(open) = &mut self.reading else {
            return self.tables.same(one, other);
        };
        match (one, other) {
            (Type::Open(first), Type::Open(second)) => {
                open.slots.join(first, second);
                true
            }
            (Type::Open(number), ty) | (ty, Type::Open(number)) => {
                if ty.is_number() {
                    open.slots.settle(number, ty);
                }
                true
            }
            _ => self.tables.same(one, other),
        }
    }

    /// An open number gets the type it has when no use settles it, as
    /// its place needs a type now.
    pub(super) fn pin(&mut self, ty: Type) -> Type {
        let ty = self.now(ty);
        let (Type::Open(number), Reading::Finds(open)) = (ty, &mut self.reading) else {
            return ty;
        };
        open.slots.pin(number)
    }

    /// What a call of the function to itself gives while no read told
    /// what the function gives. In the first read that is an open number,
    /// which the code around the call can settle: the `1` of a factorial
    /// is a real number when the other block multiplies a real with the
    /// factorial.
    pub(super) fn own_result(&mut self) -> Type {
        let Reading::Finds(open) = &mut self.reading else {
            return Type::Unknown;
        };
        let number = match open.own {
            Some(number) => number,
            None => open.slots.free(false),
        };
        open.own = Some(number);
        Type::Open(number)
    }

    /// What the body gives is what a call of the function to itself gave.
    pub(super) fn close_own(&mut self, gives: Type) {
        if let Reading::Finds(open) = &self.reading
            && let Some(own) = open.own
        {
            self.meet(gives, Type::Open(own));
        }
    }

    /// `coerce` of the value at `pos`, which notes how the value changed
    /// for explicit code.
    pub(super) fn coerce_at(
        &mut self,
        found: Expr,
        wanted: Type,
        pos: Pos,
    ) -> Result<(Expr, bool), Error> {
        let before = self.now(found.ty);
        let (found, fits) = self.coerce(found, wanted, pos)?;
        if fits {
            self.note_wrap(pos, before, &found);
        }
        Ok((found, fits))
    }

    /// A value where one of the type `wanted` is needed: the value as it
    /// is, or changed to the type when every value of its own type fits
    /// there. The flag says the value is one of the type now. `pos` is the
    /// place of the value.
    pub(super) fn coerce(
        &mut self,
        found: Expr,
        wanted: Type,
        pos: Pos,
    ) -> Result<(Expr, bool), Error> {
        // An open number meets any type, so it is wrapped before it meets
        // an `Option`, which settles it as the type the `Some` holds.
        let open = matches!(self.now(found.ty), Type::Open(_));
        let found = if open {
            let (found, wrapped) = self.wrap_some(found, wanted);
            if wrapped {
                return Ok((found, true));
            }
            found
        } else {
            found
        };
        let (from, to) = (self.now(found.ty), self.now(wanted));
        match self.tables.expression_rule(Operation::Assign, from, to) {
            Rule::Infer => {
                self.meet(from, to);
                return Ok((found, true));
            }
            Rule::Accept => return Ok((found, true)),
            Rule::Widen => return Ok((changed(found, to), true)),
            Rule::Reject => {}
            _ => unreachable!("invalid assignment rule"),
        }
        if let Some(fitting) = self.heap_fit(&found, wanted, pos)? {
            return Ok((fitting, true));
        }
        let (found, wrapped) = self.wrap_some(found, wanted);
        if wrapped {
            return Ok((found, true));
        }
        self.wish(&found, wanted);
        Ok((found, false))
    }

    /// Notes that a line needs a name as the type `wanted`, when the
    /// value is a name that got its type from its first value. The first
    /// read is done again then, and the first value of the name is read
    /// as a value of that type.
    pub(super) fn wish(&mut self, value: &Expr, wanted: Type) {
        let ExprKind::Local(index) = value.kind else {
            return;
        };
        let Some(declared) = self.locals.get(index).and_then(|local| local.declared) else {
            return;
        };
        if !self.tables.settled(wanted) {
            return;
        }
        if let Reading::Finds(open) = &mut self.reading {
            open.wishes.entry(declared).or_insert(wanted);
        }
    }

    /// The type a later line needs the name declared at `pos` as, when a
    /// read before this one found such a line.
    pub(super) fn wished(&self, pos: Pos) -> Option<Type> {
        match &self.reading {
            Reading::Finds(open) => open.wishes.get(&pos).copied(),
            Reading::Knows(_) => None,
        }
    }

    /// A written number. `whole` is its value when it has no `.`, and
    /// `real` its value as a real number. `negative` says a `-` stands
    /// in front of it.
    pub(super) fn written_number(
        &mut self,
        whole: Option<u128>,
        real: f64,
        negative: bool,
        pos: Pos,
    ) -> Result<Expr, Error> {
        let dotted = whole.is_none();
        if dotted {
            self.note_dotted(pos);
        }
        let ty = match &mut self.reading {
            Reading::Finds(open) => {
                return Ok(Expr {
                    kind: ExprKind::Number(real),
                    ty: Type::Open(open.fresh(pos, dotted)),
                });
            }
            Reading::Knows(decided) => decided.get(&pos).copied().unwrap_or(alone(dotted)),
        };
        let (Type::Whole(kind), Some(size)) = (ty, whole) else {
            let real = if negative { -real } else { real };
            let ty = if ty == Type::Float32 { ty } else { Type::Real };
            return Ok(Expr {
                kind: ExprKind::Number(real),
                ty,
            });
        };
        let Some(bits) = kind.bits_of(size, negative) else {
            let sign = if negative { "-" } else { "" };
            return Err(Error::at(
                pos,
                format!(
                    "`{sign}{size}` does not fit {}, which holds {} to {}",
                    number::a(&kind.name()),
                    kind.least(),
                    kind.most()
                ),
            ));
        };
        Ok(Expr {
            kind: ExprKind::Whole(bits),
            ty,
        })
    }

    /// A value as a written number, when it is one: `42`, `2.5`, or one
    /// of them with a `-` in front of it.
    pub(super) fn number_of(&mut self, source: &ast::Expr) -> Option<Result<Expr, Error>> {
        let (inner, negative) = match &source.kind {
            Source::Negate(inner) => (&**inner, true),
            _ => (source, false),
        };
        match inner.kind {
            Source::Whole(size) => {
                // A whole number with more digits than a real number
                // holds has the nearest one as its real value.
                let real = size as f64;
                Some(self.written_number(Some(size), real, negative, inner.pos))
            }
            Source::Number(real) => Some(self.written_number(None, real, negative, inner.pos)),
            _ => None,
        }
    }

    /// A number type with a value in `()`, like `I64(x)` or `U8(200)`: the
    /// same number in that type. `name` is the name of the type `target`.
    pub(super) fn conversion(
        &mut self,
        target: Type,
        name: &str,
        args: &'a [ast::Expr],
        pos: Pos,
    ) -> Result<Expr, Error> {
        let [arg] = args else {
            return Err(wrong_count(name, 1, args.len(), pos));
        };
        // A written number in the `()` is of the type at once.
        let written = self.number_of(arg);
        let value = match written {
            Some(found) => {
                let literal = match &arg.kind {
                    Source::Negate(inner) => inner.pos,
                    _ => arg.pos,
                };
                self.note_converted(literal);
                let found = found?;
                self.meet(found.ty, target);
                found
            }
            None => self.value(arg)?,
        };
        let from = self.now(value.ty);
        let rule = self.tables.expression_rule(Operation::Convert, from, target);
        if rule == Rule::Accept {
            return Ok(Expr {
                kind: value.kind,
                ty: target,
            });
        }
        if rule == Rule::Reject {
            return Err(Error::at(
                arg.pos,
                format!(
                    "`{name}(..)` gives a number as {}, but this is {}",
                    number::a(name),
                    self.a(from)
                ),
            ));
        }
        Ok(changed(value, target))
    }

    /// An operator between 2 numbers. Both sides are of 1 type then: 2 open
    /// numbers become one, an open number takes the type of the other
    /// side, and of 2 types the one that holds every value of both.
    pub(super) fn sum(
        &mut self,
        rule: Rule,
        op: BinaryOp,
        left: Expr,
        right: Expr,
        pos: Pos,
    ) -> Result<Expr, Error> {
        let (first, second) = (self.now(left.ty), self.now(right.ty));
        if rule == Rule::Infer {
            self.meet(first, second);
        }
        let tree = operator_tree(
            TreeRule::Binary, rule, (left.ty, self.now(first)), (right.ty, self.now(second)),
        );
        if tree.root == TreeRule::Incompatible {
            return Err(Error::at(pos, format!(
                "`{}` works on 2 numbers of 1 type, but these are {} and {}. Change 1 of them, like `{}(..)`",
                op.written(), self.a(first), self.a(second), self.type_name(first)
            )));
        }
        Ok(tree.pair(left, right, Some(op)))
    }

    /// An open number next to a value that is no number, like the `2` of
    /// `2 * point`, is of the number type that has the operator with that
    /// value. `open_left` says the open number stands left of the operator.
    pub(super) fn operator_owner(
        &self,
        op: BinaryOp,
        other: Type,
        open_left: bool,
    ) -> Option<Type> {
        let tables = self.tables;
        number::all().into_iter().find(|ty| {
            let (left, right) = if open_left {
                (*ty, other)
            } else {
                (other, *ty)
            };
            tables.dispatch(left, Operator::Binary(op, right)) != super::template::Dispatch::Missing
        })
    }

    /// Before the values of a template tell the types of its type names,
    /// the open numbers among them get their types. One at the place of a
    /// type name takes the type the other values give it, and its own type
    /// when they give none. Each pair is the type a place is written with
    /// and the type of its value. `known` holds the types the call or the
    /// place of the whole value tells.
    pub(super) fn settle_for(&mut self, pairs: &[(&Pattern, Type)], known: &Told) {
        if !matches!(self.reading, Reading::Finds(_)) {
            return;
        }
        let tables = self.tables;
        let mut told = known.clone();
        for (pattern, ty) in pairs {
            let ty = self.now(*ty);
            if !matches!(ty, Type::Open(_)) {
                tables.fits(pattern, ty, &mut told);
            }
        }
        for (pattern, ty) in pairs {
            let ty = self.now(*ty);
            if !matches!(ty, Type::Open(_)) {
                continue;
            }
            match pattern {
                Pattern::Param(at) => match told.get(*at) {
                    Some(known) if known.is_number() => {
                        self.meet(ty, known);
                    }
                    Some(_) => {}
                    None => {
                        let pinned = self.pin(ty);
                        told.set(*at, pinned);
                    }
                },
                Pattern::Number(number) => {
                    self.meet(ty, *number);
                }
                _ => {}
            }
        }
    }
}

/// The value as one of the number type `ty`.
pub(super) fn changed(value: Expr, ty: Type) -> Expr {
    Expr {
        kind: ExprKind::Convert(Box::new(value)),
        ty,
    }
}

/// The value as one of the number type `ty`, when it is a number of
/// another type.
pub(super) fn to(value: Expr, ty: Type) -> Expr {
    if value.ty == ty || !value.ty.is_number() || !ty.is_number() {
        value
    } else {
        changed(value, ty)
    }
}

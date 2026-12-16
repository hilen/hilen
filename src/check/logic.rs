//! The values that are `true` or `false`: a comparison, `not`, `and` and
//! `or`.

use super::{body::Scope, expr::unknown, numbers::to, overload::Overloaded};
use crate::{
    ast::{self, Comparison, Link, Logic, Overload},
    error::{Error, Pos},
    number::common,
    typed::{BitOp, Expr, ExprKind, Type},
};

/// `true` or `false` as a value.
pub(super) fn truth(value: bool) -> Expr {
    Expr {
        kind: ExprKind::Number(if value { 1.0 } else { 0.0 }),
        ty: Type::Bool,
    }
}

impl<'a> Scope<'a> {
    /// A chain of comparisons, like `a < b` or `0 <= x < 1`.
    pub(super) fn compare(
        &mut self,
        first: &'a ast::Expr,
        links: &'a [Link],
    ) -> Result<Expr, Error> {
        let held = self.loans.arguments.len();
        self.read_branch(first);
        let head = self.value(first)?;
        let head = self.compare_operand(head, first.pos);
        // The type and the place of the value left of the next operator.
        let mut left = (head.ty, first.pos);
        let mut typed = Vec::with_capacity(links.len());
        for link in links {
            self.read_branch(&link.right);
            let right = self.value(&link.right)?;
            let right = self.compare_operand(right, link.right.pos);
            let here = (right.ty, link.right.pos);
            self.comparable(link.op, left, here)?;
            left = here;
            typed.push((link.op, right));
        }
        self.loans.arguments.truncate(held);
        let mut calls = Vec::with_capacity(typed.len());
        for (at, link) in links.iter().enumerate() {
            let left = if at == 0 { &head } else { &typed[at - 1].1 };
            let (op, right) = &typed[at];
            match self.compared_by(*op, left, right, link.right.pos)? {
                Some(call) => calls.push(call),
                None => return Ok(unknown()),
            }
        }
        if calls.iter().all(Option::is_none) {
            calls.clear();
        }
        Ok(Expr {
            kind: ExprKind::Compare {
                first: Box::new(head),
                links: typed,
                calls,
            },
            ty: Type::Bool,
        })
    }

    /// The function of the `==` or the `<` that compares 2 neighbors of a
    /// chain, which a method gives its meaning. Inside it is None for 2
    /// values C compares, and for 2 structs with no `==` of their own,
    /// which are compared field by field. None when a copy of a template is
    /// not made yet.
    fn compared_by(
        &mut self,
        op: Comparison,
        left: &Expr,
        right: &Expr,
        pos: Pos,
    ) -> Result<Option<Option<usize>>, Error> {
        let ty = self.now(left.ty);
        if !matches!(ty, Type::Text | Type::Struct(_)) {
            return Ok(Some(None));
        }
        // A value whose type is not known yet waits for a later read.
        if !self.tables.settled(self.now(right.ty)) {
            return Ok(None);
        }
        let overload = if op.equality() {
            Overload::Equal
        } else {
            Overload::Less
        };
        let function = match self.overload_of(overload, left, right, pos)? {
            Overloaded::Function(function) => function,
            Overloaded::Waits => return Ok(None),
            Overloaded::Missing if op.equality() => {
                if self.tables.holds_list(ty) {
                    return Err(Error::at(
                        pos,
                        format!(
                            "`{}` compares {} field by field, and a field that holds an array, a dictionary or a function cannot be compared",
                            op.written(),
                            self.a(ty)
                        ),
                    ));
                }
                return Ok(Some(None));
            }
            Overloaded::Missing => {
                return Err(Error::at(
                    pos,
                    format!(
                        "`{}` puts in order 2 numbers, 2 texts or 2 values whose type has its own `<`, but this is {}",
                        op.written(),
                        self.a(ty)
                    ),
                ));
            }
        };
        let gives = self.now(self.tables.signatures[function].result);
        if self.tables.settled(gives) && gives != Type::Bool {
            return Err(Error::at(
                pos,
                format!(
                    "`{}` of {} gives {}, but a comparison needs a `Bool`",
                    overload.written(),
                    self.a(ty),
                    self.a(gives)
                ),
            ));
        }
        Ok(Some(Some(function)))
    }

    /// Refuses 2 neighbors of a chain that the operator cannot compare. An
    /// operator like `<` compares 2 numbers of 1 type or 2 texts, and `==` and
    /// `!=` also 2 `Bool` values. A number that fits the type of the other one
    /// with nothing lost is compared as that type. A value whose type is not
    /// known yet passes.
    fn comparable(
        &mut self,
        op: Comparison,
        (left, left_pos): (Type, Pos),
        (right, right_pos): (Type, Pos),
    ) -> Result<(), Error> {
        let (left, right) = (self.now(left), self.now(right));
        if self.counts(left) && self.counts(right) {
            if self.paired(left, right) {
                return Ok(());
            }
            return Err(Error::at(
                right_pos,
                format!(
                    "`{}` compares 2 numbers of 1 type, but these are {} and {}. Change 1 of them, like `{}(..)`",
                    op.written(),
                    self.a(left),
                    self.a(right),
                    self.type_name(left)
                ),
            ));
        }
        let tables = self.tables;
        let wrong = |ty: Type| tables.settled(ty) && !ty.is_number();
        if !op.equality() {
            if matches!(left, Type::Struct(_)) && !tables.has_overload(Overload::Less, left) {
                return Err(Error::at(
                    left_pos,
                    format!(
                        "`{}` puts in order 2 numbers, 2 texts or 2 values whose type has its own `<`, but this is {}",
                        op.written(),
                        self.a(left)
                    ),
                ));
            }
            // 2 texts and 2 structs with their own `<` have an order too.
            if matches!(left, Type::Text | Type::Struct(_)) {
                if tables.same(left, right) {
                    return Ok(());
                }
                return Err(self.needs(left, right, right_pos));
            }
            if right == Type::Text && !tables.settled(left) {
                return Ok(());
            }
            for (ty, pos) in [(left, left_pos), (right, right_pos)] {
                if wrong(ty) {
                    return Err(Error::at(
                        pos,
                        format!("a number is needed here, but this is {}", self.a(ty)),
                    ));
                }
            }
            return Ok(());
        }
        let equal = |ty: Type| {
            !tables.settled(ty)
                || ty.is_number()
                || matches!(
                    ty,
                    Type::Bool | Type::Text | Type::Meta(_) | Type::Struct(_)
                )
        };
        if !equal(left) {
            return Err(Error::at(
                left_pos,
                format!(
                    "`{}` compares 2 numbers, 2 `Bool` values, 2 texts or 2 structs, but this is {}",
                    op.written(),
                    self.a(left)
                ),
            ));
        }
        if tables.settled(left) && !tables.same(left, right) {
            return Err(self.needs(left, right, right_pos));
        }
        Ok(())
    }

    /// The error for a value of the type `found` where one of `wanted` is
    /// needed.
    fn needs(&self, wanted: Type, found: Type, pos: Pos) -> Error {
        Error::at(
            pos,
            format!(
                "{} is needed here, but this is {}",
                self.a(wanted),
                self.a(found)
            ),
        )
    }

    /// `not`: the other value of a `Bool`, or a whole number with each of
    /// its bits turned around.
    pub(super) fn not(&mut self, inner: &'a ast::Expr) -> Result<Expr, Error> {
        self.hint = Some(Type::Bool);
        let found = self.expr(inner)?;
        if self.bits(found.ty) {
            let ty = self.now(found.ty);
            return Ok(Expr {
                kind: ExprKind::Flip(Box::new(found)),
                ty,
            });
        }
        let inner = self.fitted(found, Type::Bool, inner.pos)?;
        Ok(Expr {
            kind: ExprKind::Not(Box::new(inner)),
            ty: Type::Bool,
        })
    }

    /// The type is a whole number, or a written number no use settled.
    fn bits(&self, ty: Type) -> bool {
        matches!(self.now(ty), Type::Whole(_) | Type::Open(_))
    }

    /// `and`, `or` or `xor`. Between 2 whole numbers it works bit by bit
    /// and gives a number of their type. Else both sides are `Bool`
    /// values. `pos` is the place of the word.
    pub(super) fn logic(
        &mut self,
        op: Logic,
        left: &'a ast::Expr,
        right: &'a ast::Expr,
        pos: Pos,
    ) -> Result<Expr, Error> {
        self.hint = Some(Type::Bool);
        let first = self.expr(left)?;
        self.hint = Some(Type::Bool);
        let second = self.expr(right)?;
        if self.bits(first.ty) && self.bits(second.ty) {
            if !self.paired(first.ty, second.ty) {
                return Err(Error::at(
                    pos,
                    format!(
                        "`{}` works bit by bit on 2 whole numbers of 1 type, but these are {} and {}",
                        op.word(),
                        self.a(first.ty),
                        self.a(second.ty)
                    ),
                ));
            }
            let ty = match (self.now(first.ty), self.now(second.ty)) {
                (Type::Open(_), other) => other,
                (found, other) => common(found, other).unwrap_or(found),
            };
            let op = match op {
                Logic::And => BitOp::And,
                Logic::Or => BitOp::Or,
                Logic::Xor => BitOp::Xor,
            };
            return Ok(Expr {
                kind: ExprKind::Bits {
                    op,
                    left: Box::new(to(first, ty)),
                    right: Box::new(to(second, ty)),
                },
                ty,
            });
        }
        let first = self.fitted(first, Type::Bool, left.pos)?;
        let second = self.fitted(second, Type::Bool, right.pos)?;
        let kind = match op {
            // 1 of 2 `Bool` values holds and not both when they differ.
            Logic::Xor => ExprKind::Compare {
                first: Box::new(first),
                links: vec![(Comparison::NotEqual, second)],
                calls: Vec::new(),
            },
            Logic::And | Logic::Or => ExprKind::Logic {
                op,
                left: Box::new(first),
                right: Box::new(second),
            },
        };
        Ok(Expr {
            kind,
            ty: Type::Bool,
        })
    }

    /// `value shl by` or `value shr by`: a whole number with its bits
    /// moved up or down. The count of bits is a whole number of any type.
    pub(super) fn shift(
        &mut self,
        up: bool,
        value: &'a ast::Expr,
        by: &'a ast::Expr,
    ) -> Result<Expr, Error> {
        let moved = self.value(value)?;
        let count = self.value(by)?;
        for (found, source) in [(&moved, value), (&count, by)] {
            if !self.bits(found.ty) && self.tables.settled(found.ty) {
                return Err(Error::at(
                    source.pos,
                    format!(
                        "a shift works on whole numbers, but this is {}",
                        self.a(found.ty)
                    ),
                ));
            }
        }
        let ty = self.now(moved.ty);
        let op = if up {
            BitOp::ShiftLeft
        } else {
            BitOp::ShiftRight
        };
        Ok(Expr {
            kind: ExprKind::Bits {
                op,
                left: Box::new(moved),
                right: Box::new(count),
            },
            ty,
        })
    }
}

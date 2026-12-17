//! The values that are `true` or `false`: a comparison, `not`, `and` and
//! `or`.

use super::{
    body::Scope, expr::unknown, overload::Overloaded,
    typing::{ComparisonRule, ComparisonUse, ExpressionRule as Rule, Operation, TreeRule, operator_tree},
};
use crate::{
    ast::{self, Comparison, Link, Logic, Overload},
    error::{Error, Pos},
    typed::{Expr, ExprKind, Type},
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
        let resolution = self.overload_of(overload, left, right, pos)?;
        let function = match resolution {
            Overloaded::Function(index) => Some(index),
            Overloaded::Waits | Overloaded::Missing => None,
        };
        let gives = function.map(|index| self.now(self.tables.signatures[index].result));
        let rule = ComparisonUse {
            equality: op.equality(),
            pending: matches!(resolution, Overloaded::Waits),
            missing: matches!(resolution, Overloaded::Missing),
            holds_list: matches!(resolution, Overloaded::Missing) && op.equality() && self.tables.holds_list(ty),
            wrong_result: gives.is_some_and(|ty| self.tables.settled(ty) && ty != Type::Bool),
        }.decide();
        match rule {
            ComparisonRule::Wait => Ok(None),
            ComparisonRule::BuiltIn => Ok(Some(None)),
            ComparisonRule::Call => Ok(Some(function)),
            ComparisonRule::ListField => Err(Error::at(pos, format!(
                "`{}` compares {} field by field, and a field that holds an array, a dictionary or a function cannot be compared",
                op.written(), self.a(ty)
            ))),
            ComparisonRule::NoOrder => Err(Error::at(pos, format!(
                "`{}` puts in order 2 numbers, 2 texts or 2 values whose type has its own `<`, but this is {}",
                op.written(), self.a(ty)
            ))),
            ComparisonRule::WrongResult => Err(Error::at(pos, format!(
                "`{}` of {} gives {}, but a comparison needs a `Bool`",
                overload.written(), self.a(ty), self.a(gives.unwrap())
            ))),
        }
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
        let operation = if op.equality() { Operation::Equality } else { Operation::Ordering };
        match self.tables.expression_rule(operation, left, right) {
            Rule::Infer => {
                self.meet(left, right);
                Ok(())
            }
            Rule::UseLeft | Rule::UseRight | Rule::Accept => Ok(()),
            Rule::NumbersDiffer => Err(Error::at(
                right_pos,
                format!(
                    "`{}` compares 2 numbers of 1 type, but these are {} and {}. Change 1 of them, like `{}(..)`",
                    op.written(), self.a(left), self.a(right), self.type_name(left)
                ),
            )),
            Rule::NoOrder => Err(Error::at(
                left_pos,
                format!(
                    "`{}` puts in order 2 numbers, 2 texts or 2 values whose type has its own `<`, but this is {}",
                    op.written(), self.a(left)
                ),
            )),
            Rule::NoEquality => Err(Error::at(
                left_pos,
                format!(
                    "`{}` compares 2 numbers, 2 `Bool` values, 2 texts or 2 structs, but this is {}",
                    op.written(), self.a(left)
                ),
            )),
            Rule::TypesDiffer => Err(self.needs(left, right, right_pos)),
            side @ (Rule::InvalidLeft | Rule::InvalidRight) => {
                let (ty, pos) = if side == Rule::InvalidLeft { (left, left_pos) } else { (right, right_pos) };
                Err(Error::at(pos, format!("a number is needed here, but this is {}", self.a(ty))))
            }
            _ => unreachable!("invalid comparison rule"),
        }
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
        let ty = self.now(found.ty);
        let rule = self.tables.expression_rule(Operation::Complement, ty, ty);
        let input = (found.ty, ty);
        let tree = operator_tree(TreeRule::Complement, rule, input, input);
        let value = if tree.ty == Type::Bool {
            self.fitted(found, Type::Bool, inner.pos)?
        } else {
            found
        };
        Ok(tree.unary(value))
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
        let (a, b) = (self.now(first.ty), self.now(second.ty));
        let rule = self.tables.expression_rule(Operation::Logic, a, b);
        if rule == Rule::Bitwise && (matches!(a, Type::Open(_)) || matches!(b, Type::Open(_))) {
            self.meet(a, b);
        }
        let operation = match op {
            Logic::And => TreeRule::Conjunction,
            Logic::Or => TreeRule::Disjunction,
            Logic::Xor => TreeRule::Exclusive,
        };
        let tree = operator_tree(operation, rule, (first.ty, self.now(a)), (second.ty, self.now(b)));
        if tree.root == TreeRule::Incompatible {
            return Err(Error::at(pos, format!(
                "`{}` works bit by bit on 2 whole numbers of 1 type, but these are {} and {}",
                op.word(), self.a(first.ty), self.a(second.ty)
            )));
        }
        let (first, second) = if tree.ty == Type::Bool {
            (self.fitted(first, Type::Bool, left.pos)?, self.fitted(second, Type::Bool, right.pos)?)
        } else {
            (first, second)
        };
        Ok(tree.pair(first, second, None))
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
        let rule = self.tables.expression_rule(Operation::Shift, self.now(moved.ty), self.now(count.ty));
        if matches!(rule, Rule::InvalidLeft | Rule::InvalidRight) {
            let (found, source) = if rule == Rule::InvalidLeft { (&moved, value) } else { (&count, by) };
            return Err(Error::at(
                source.pos,
                format!("a shift works on whole numbers, but this is {}", self.a(found.ty)),
            ));
        }
        let op = if up { TreeRule::ShiftLeft } else { TreeRule::ShiftRight };
        let tree = operator_tree(op, rule, (moved.ty, self.now(moved.ty)), (count.ty, self.now(count.ty)));
        Ok(tree.pair(moved, count, None))
    }
}

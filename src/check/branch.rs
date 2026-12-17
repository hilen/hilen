//! An `if` as a value. A condition the checker knows keeps 1 block, and
//! the other one is not even read.

use super::{body::Scope, typing::{ExpressionRule as Rule, Operation}};
use crate::{
    ast,
    error::{Error, Pos},
    meta::Known,
    typed::{self, Expr, ExprKind, Place, Statement, Type},
};

impl<'a> Scope<'a> {
    /// An `if`. Both blocks have to give the same, and with no `else` that
    /// is no value. A block whose value is not known yet leaves the value
    /// of the other one, so a function that calls itself gets what it
    /// gives from the block that does not. `hint` is the type the place of
    /// its value has, when it is known, and else the `else` gets the type
    /// of the first block.
    pub(super) fn branch(
        &mut self,
        condition: &'a ast::Expr,
        then: &'a ast::Block,
        otherwise: Option<&'a ast::Block>,
        hint: Option<Type>,
        pos: Pos,
    ) -> Result<Expr, Error> {
        let condition = Box::new(self.typed(condition, Type::Bool)?);
        // A condition the checker knows keeps 1 block, and the other one
        // is not even read.
        if let ExprKind::Known(Known::Bool(holds)) = condition.kind {
            return self.kept_branch(holds, then, otherwise, hint);
        }
        let before = self.moved.clone();
        let declared = self.locals.len();
        let mut first = self.block(then, hint)?;
        let given = first.ty();
        let then_end = (!then.leaves()).then_some(self.branch_ends(&before));
        let else_end;
        let (mut second, ty) = match otherwise {
            Some(block) => {
                let second = self.block(block, hint.or(Some(given)))?;
                else_end = (!block.leaves()).then_some(self.branch_ends(&before));
                let other = second.ty();
                let rule = self.tables.branch_rule(
                    self.now(given), self.now(other), then_end.is_none(), else_end.is_none(), self.trying(),
                );
                let result = match rule {
                    Rule::UseLeft => given,
                    Rule::UseRight => other,
                    Rule::Wait => Type::Unknown,
                    Rule::Infer => {
                        self.meet(other, given);
                        if given == Type::Unknown { other } else { given }
                    }
                    Rule::TypesDiffer => {
                        let pos = block.tail.as_ref().map_or(block.end, |tail| tail.pos);
                        return Err(Error::at(pos, format!(
                            "this `else` gives {}, but its `if` gives {}", self.a(other), self.a(given)
                        )));
                    }
                    _ => unreachable!("invalid branch rule"),
                };
                (second, result)
            }
            None => {
                if let Some(tail) = &then.tail
                    && self.tables.expression_rule(Operation::WithoutElse, given, given) == Rule::Reject
                {
                    return Err(Error::at(
                        tail.pos,
                        "an `if` with no `else` gives no value, end this line with `;` or add an `else`",
                    ));
                }
                else_end = Some(before.clone());
                (typed::Block::default(), Type::Unit)
            }
        };
        let ends: Vec<Vec<(usize, Pos)>> = then_end.iter().chain(&else_end).cloned().collect();
        let missing = |end: &[(usize, Pos)]| self.moved_elsewhere(&before, declared, &ends, end);
        let then_drops = then_end.as_deref().map(missing).unwrap_or_default();
        let else_drops = else_end.as_deref().map(missing).unwrap_or_default();
        self.drop_after(then, &mut first, &then_drops);
        match otherwise {
            Some(block) => self.drop_after(block, &mut second, &else_drops),
            None => {
                let names = else_drops
                    .iter()
                    .filter(|local| self.drops_own(**local))
                    .map(|local| self.dropped_of(*local))
                    .collect();
                self.found.note_else(pos, names);
                second.drops.extend(else_drops);
            }
        }
        self.joined(&before, ends);
        Ok(Expr {
            kind: ExprKind::If {
                condition,
                then: first,
                otherwise: second,
            },
            ty,
        })
    }

    /// The 1 block of an `if` whose condition the checker knows.
    fn kept_branch(
        &mut self,
        holds: bool,
        then: &'a ast::Block,
        otherwise: Option<&'a ast::Block>,
        hint: Option<Type>,
    ) -> Result<Expr, Error> {
        let block = match (holds, otherwise) {
            (true, _) => {
                let block = self.block(then, hint)?;
                if otherwise.is_none()
                    && let Some(tail) = &then.tail
                    && self.tables.expression_rule(Operation::WithoutElse, block.ty(), block.ty()) == Rule::Reject
                {
                    return Err(Error::at(
                        tail.pos,
                        "an `if` with no `else` gives no value, end this line with `;` or add an `else`",
                    ));
                }
                block
            }
            (false, Some(block)) => self.block(block, hint)?,
            (false, None) => typed::Block::default(),
        };
        let ty = if otherwise.is_some() {
            block.ty()
        } else {
            Type::Unit
        };
        Ok(Expr {
            kind: ExprKind::Block(block),
            ty,
        })
    }

    pub(super) fn read_branch(&mut self, source: &ast::Expr) {
        if !self.loans.owned.contains(&source.pos)
            && let Some(line) = self.lines.len().checked_sub(1)
            && matches!(
                source.kind,
                ast::ExprKind::If { .. } | ast::ExprKind::Match { .. }
            )
        {
            let read = BranchRead {
                origin: source.pos,
                outer: self.locals.len(),
                line,
            };
            self.read_tails(source, read);
        }
    }

    fn read_tails(&mut self, source: &ast::Expr, context: BranchRead) {
        self.loans.branches.insert(source.pos, context);
        let mut read = |block: &ast::Block| {
            if let Some(tail) = &block.tail {
                self.read_tails(tail, context);
            }
        };
        match &source.kind {
            ast::ExprKind::If {
                then, otherwise, ..
            } => {
                read(then);
                if let Some(block) = otherwise {
                    read(block);
                }
            }
            ast::ExprKind::Match { arms, .. } => {
                for arm in arms {
                    read(&arm.body);
                }
            }
            _ => {}
        }
    }

    pub(super) fn branch_read(&mut self, source: &ast::Expr, found: Expr) -> Expr {
        if matches!(
            source.kind,
            ast::ExprKind::If { .. } | ast::ExprKind::Match { .. }
        ) && self.tables.moves(self.now(found.ty))
            && let Some(&BranchRead { origin, .. }) = self.loans.branches.get(&source.pos)
        {
            if self.loans.branch_roots.iter().any(|&(branch, local)| {
                branch == origin && self.moved.iter().any(|&(at, _)| at == local)
            }) {
                self.loans.retry = Some(origin);
            }
            borrowed(found, origin)
        } else {
            found
        }
    }

    pub(super) fn branch_result(&mut self, found: Expr, pos: Pos) -> Result<Expr, Error> {
        let Some(&BranchRead {
            origin,
            outer,
            line,
        }) = self.loans.branches.get(&pos)
        else {
            return self.taken(found, pos);
        };
        let ty = self.now(found.ty);
        if !self.tables.moves(ty) || found.borrowed_branch() {
            return Ok(found);
        }
        if let Some(place) = self.slice_source(&found)
            && place.local < outer
        {
            self.loans.branch_roots.push((origin, place.local));
            return Ok(borrowed(found, origin));
        }
        if let Some(place) = self.place(&found)
            && place.local < outer
            && place.hops.is_empty()
        {
            let local = self
                .loans
                .source(place.local)
                .map_or(place.local, |loan| loan.0);
            self.loans.branch_roots.push((origin, local));
            return Ok(borrowed(found, origin));
        }
        // A temporary in the selected arm must live through the call.
        let value = self.taken(found, pos)?;
        let local = self.wait_at(ty, pos, Some(line));
        let place = Place {
            local,
            reals: 0..self.size(ty),
            hops: Vec::new(),
            ty,
        };
        let held = Expr {
            kind: ExprKind::Block(typed::Block {
                steps: vec![Statement::Set {
                    place,
                    value,
                    first: true,
                }],
                tail: Some(Box::new(self.local(local))),
                ..typed::Block::default()
            }),
            ty,
        };
        Ok(borrowed(held, origin))
    }
}

#[derive(Clone, Copy)]
pub(super) struct BranchRead {
    origin: Pos,
    outer: usize,
    line: usize,
}

fn borrowed(value: Expr, origin: Pos) -> Expr {
    Expr {
        ty: value.ty,
        kind: ExprKind::Borrowed(Box::new(value), origin),
    }
}

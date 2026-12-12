//! An `if` as a value. A condition the checker knows keeps 1 block, and
//! the other one is not even read.

use super::body::Scope;
use crate::{
    ast,
    error::{Error, Pos},
    meta::Known,
    typed::{self, Expr, ExprKind, Type},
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
        let then_end = self.branch_ends(&before);
        let mut else_end = None;
        let (mut second, ty) = match otherwise {
            Some(block) => {
                let second = self.block(block, hint.or(Some(given)))?;
                let ended = self.branch_ends(&before);
                if !block.leaves() {
                    else_end = Some(ended);
                }
                let other = second.ty();
                // A block that ends with `return` or leaves its loop gives
                // no value that could differ from the other one.
                if then.leaves() {
                    (second, other)
                } else if block.leaves() {
                    (second, given)
                } else if self.trying() && !self.meet(other, given) {
                    // A condition on `T`, like `T == F32`, is known in each
                    // copy, which keeps only 1 block.
                    (second, Type::Unknown)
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
                else_end = Some(before.clone());
                (typed::Block::default(), Type::Unit)
            }
        };
        let then_end = (!then.leaves()).then_some(then_end);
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
                    && !matches!(block.ty(), Type::Unit | Type::Unknown)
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
}

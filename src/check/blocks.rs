//! The blocks of a body, and the values that drop when the code leaves a
//! block: at its end, and at a `break`, a `continue`, a `return` or a `?`.
//! Explicit code writes each of those drops as a call of `drop`.

use super::{
    body::{Kind, Scope},
    captures::read_names,
    facts::Dropped,
};
use crate::{
    ast::{self, Block, Statement},
    error::{Error, Pos},
    typed::{self, Expr, ExprKind, StepLines, Type},
};

impl<'a> Scope<'a> {
    /// The statements of a `{ }` and the value it ends with. What the
    /// block declares is known only inside it, and drops at its end.
    /// `hint` is the type the place of its value has, when it is known.
    pub(super) fn block(
        &mut self,
        block: &'a Block,
        hint: Option<Type>,
    ) -> Result<typed::Block, Error> {
        self.block_with_element(block, hint, false)
    }

    fn block_with_element(
        &mut self,
        block: &'a Block,
        hint: Option<Type>,
        owns_element: bool,
    ) -> Result<typed::Block, Error> {
        let outer = self.visible.len() - usize::from(owns_element);
        self.depth += 1;
        self.blocks.push(outer);
        let mut steps = Vec::with_capacity(block.statements.len());
        let mut lines = Vec::with_capacity(block.statements.len());
        self.loans.blocks.push((block, 0));
        for (index, statement) in block.statements.iter().enumerate() {
            if let Some((_, at)) = self.loans.blocks.last_mut() {
                *at = index;
            }
            let pos = statement.pos();
            self.open_line(Some(pos));
            let step = self.statement(statement);
            let values = self.close_line();
            steps.push(step?);
            lines.push(pos.line);
            // A way out drops the values of its line itself.
            let leaves = matches!(
                statement,
                Statement::Return { .. } | Statement::Break(_) | Statement::Continue(_)
            );
            if !leaves && !values.is_empty() {
                steps.extend(values.iter().map(|local| self.drop_step(*local)));
                lines.resize(steps.len(), pos.line);
                self.dropped.extend(&values);
                let dropped = values.iter().map(|local| self.dropped_of(*local)).collect();
                self.found.note_drops(pos, dropped);
            }
        }
        if let Some((_, at)) = self.loans.blocks.last_mut() {
            *at = block.statements.len();
        }
        let mut waiting = Vec::new();
        let tail = match &block.tail {
            Some(tail) => {
                self.hint = hint;
                self.open_line(Some(tail.pos));
                let found = self.expr(tail);
                waiting = self.close_line();
                let found = found?;
                let before = self.now(found.ty);
                let found = match hint {
                    Some(wanted) => match self.heap_fit(&found, wanted, tail.pos)? {
                        Some(fitting) => fitting,
                        None => self.wrap_some(found, wanted).0,
                    },
                    None => found,
                };
                self.note_wrap(tail.pos, before, &found);
                Some(Box::new(self.branch_result(found, tail.pos)?))
            }
            None => None,
        };
        self.depth -= 1;
        self.blocks.pop();
        self.loans.blocks.pop();
        let own = self.visible[outer..]
            .iter()
            .copied()
            .filter(|local| matches!(self.locals[*local].kind, Kind::Variable));
        let drops: Vec<usize> = waiting.iter().copied().chain(own).collect();
        self.dropped.extend(&drops);
        // A block that ends with a way out drops there and never reaches
        // its end. The body of a named function drops its parameters last.
        if !block.leaves() {
            let body = self.depth == 0 && self.floor.is_none();
            let value = block.tail.as_deref().zip(tail.as_deref());
            self.note_leave(block.end, &drops, body, value);
        }
        self.visible.truncate(outer);
        Ok(typed::Block {
            steps,
            tail,
            drops,
            lines: Some(Box::new(StepLines {
                steps: lines,
                tail: block.tail.as_ref().map(|tail| tail.pos.line),
                end: Some(block.end.line),
            })),
        })
    }

    /// The body of a loop. A loop gives no value, so its body gives none.
    pub(super) fn looped(&mut self, body: &'a Block) -> Result<typed::Block, Error> {
        self.loop_body(body, false)
    }

    pub(super) fn loop_body(
        &mut self,
        body: &'a Block,
        owns_element: bool,
    ) -> Result<typed::Block, Error> {
        let outer = self.locals.len() - usize::from(owns_element);
        let before = self.moved.clone();
        let parted = self.parted.len();
        self.loops += 1;
        self.loop_blocks.push(self.blocks.len());
        let block = self.block_with_element(body, None, owns_element);
        self.loop_blocks.pop();
        let block = block?;
        self.loops -= 1;
        self.loop_moves(outer, before, body.leaves())?;
        if let Some((local, _, pos)) = self.parted[parted.min(self.parted.len())..]
            .iter()
            .find(|(local, _, _)| *local < outer)
            && !body.leaves()
        {
            return Err(Error::at(
                *pos,
                format!(
                    "a part of `{}` moves in a loop, so the next round has no value for it",
                    self.locals[*local].name
                ),
            ));
        }
        if let Some(tail) = &body.tail
            && !matches!(block.ty(), Type::Unit | Type::Unknown)
        {
            return Err(Error::at(
                tail.pos,
                "a loop gives no value, end this line with `;`",
            ));
        }
        Ok(block)
    }

    /// The condition of a `while`. It is made again for each round, so its
    /// values with no name drop right after it in each round.
    pub(super) fn condition(&mut self, condition: &'a ast::Expr) -> Result<Expr, Error> {
        self.open_line(None);
        let found = self.typed(condition, Type::Bool);
        let values = self.close_line();
        let found = found?;
        if values.is_empty() {
            return Ok(found);
        }
        self.dropped.extend(&values);
        Ok(Expr {
            kind: ExprKind::Block(typed::Block {
                steps: Vec::new(),
                tail: Some(Box::new(found)),
                drops: values,
                lines: None,
            }),
            ty: Type::Bool,
        })
    }

    /// `break` or `continue`, the word, at `pos`, with the locals of the
    /// blocks it leaves. Refused with no loop around it.
    pub(super) fn left_loop(&mut self, word: &str, pos: Pos) -> Result<Vec<usize>, Error> {
        let Some(&from) = self.loop_blocks.last().filter(|_| self.loops > 0) else {
            return Err(Error::at(
                pos,
                format!("`{word}` stands only inside a loop"),
            ));
        };
        let drops = self.leaving(from);
        self.note_leave(pos, &drops, false, None);
        Ok(drops)
    }

    /// The locals a `return` or a `?` at `pos` drops: each one of the
    /// blocks around, from the inside out. `value` is the value it gives
    /// the caller.
    pub(super) fn left_function(
        &mut self,
        pos: Pos,
        value: Option<(&ast::Expr, &Expr)>,
    ) -> Vec<usize> {
        let drops = self.leaving(0);
        self.note_leave(pos, &drops, self.floor.is_none(), value);
        drops
    }

    /// Drops `locals`, which `block` did not declare, at its end behind
    /// its own: the names an arm gives, or the locals that moved in
    /// another branch of an `if` or a match. `source` is the block as the
    /// code writes it.
    pub(super) fn drop_after(
        &mut self,
        source: &'a Block,
        block: &mut typed::Block,
        locals: &[usize],
    ) {
        block.drops.extend(locals);
        if source.leaves() {
            return;
        }
        let dropped = locals
            .iter()
            .filter(|local| self.drops_own(**local))
            .map(|local| self.dropped_of(*local))
            .collect();
        let value = source.tail.as_deref().zip(block.tail.as_deref());
        self.note_dropped(source.end, dropped, value);
    }

    /// The locals declared so far in the blocks from the one at `from` in
    /// `blocks` on, the innermost block first, each block behind the
    /// values with no name of its line that is read now. A function
    /// written in place leaves only its own blocks.
    fn leaving(&self, from: usize) -> Vec<usize> {
        let floor = self.floor.unwrap_or(0);
        let mut found = Vec::new();
        for at in (from..self.blocks.len()).rev() {
            let start = self.blocks[at];
            let end = self
                .blocks
                .get(at + 1)
                .copied()
                .unwrap_or(self.visible.len());
            let values = self.line_values(at).into_iter();
            let declared = self.visible[start..end]
                .iter()
                .copied()
                .filter(|local| matches!(self.locals[*local].kind, Kind::Variable));
            found.extend(values.chain(declared).filter(|local| *local >= floor));
        }
        found
    }

    /// Notes for explicit code which of the locals `drops` run their
    /// `drop` where the code leaves at `pos`, with the parameters of a
    /// named function when `params`.
    fn note_leave(
        &mut self,
        pos: Pos,
        drops: &[usize],
        params: bool,
        value: Option<(&ast::Expr, &Expr)>,
    ) {
        let mut dropped: Vec<Dropped> = drops
            .iter()
            .filter(|local| self.drops_own(**local))
            .map(|local| self.dropped_of(*local))
            .collect();
        if params {
            let first = usize::from(self.signature.owner.is_some());
            let owned = (first..first + self.signature.params.len()).filter(|local| {
                let owned = matches!(self.locals[*local].kind, Kind::Taken);
                owned && self.drops_own(*local)
            });
            let names: Vec<Dropped> = owned
                .map(|local| Dropped::Name(self.locals[local].name.to_string()))
                .collect();
            dropped.extend(names);
        }
        self.note_dropped(pos, dropped, value);
    }

    /// Notes the values `dropped` that drop where the code leaves at
    /// `pos`. A value that waits for the drops is noted with its type: one
    /// that reads a local that drops, or that runs code, since the drops
    /// run after it. A last line that gives no value is noted as `Void`,
    /// the drops stand behind it.
    fn note_dropped(
        &mut self,
        pos: Pos,
        dropped: Vec<Dropped>,
        value: Option<(&ast::Expr, &Expr)>,
    ) {
        if dropped.is_empty() {
            return;
        }
        if let Some((source, value)) = value {
            let ty = self.now(value.ty);
            let reads = || {
                read_names(source)
                    .iter()
                    .any(|name| dropped.contains(&Dropped::Name(name.to_string())))
            };
            match ty {
                Type::Unknown => {}
                Type::Unit => self.found.note_held(pos, ty),
                _ if !quiet(value) || reads() => self.found.note_held(pos, ty),
                _ => {}
            }
        }
        self.found.note_drops(pos, dropped);
    }

    /// The local holds a value whose `drop` runs when it goes.
    pub(super) fn drops_own(&self, local: usize) -> bool {
        !self.moved.iter().any(|(moved, _)| *moved == local)
            && self.tables.holds_drop(self.now(self.locals[local].ty))
    }
}

/// The value runs no code of the program: it only reads locals and
/// written values, and counts with numbers.
fn quiet(value: &Expr) -> bool {
    match &value.kind {
        ExprKind::Number(_)
        | ExprKind::Whole(_)
        | ExprKind::Text(_)
        | ExprKind::Known(_)
        | ExprKind::Local(_) => true,
        ExprKind::Part { base, .. } | ExprKind::CaseOf(base) => quiet(base),
        ExprKind::Negate(inner)
        | ExprKind::Not(inner)
        | ExprKind::Convert(inner)
        | ExprKind::Constant { value: inner, .. } => quiet(inner),
        ExprKind::Binary { left, right, .. } | ExprKind::Logic { left, right, .. } => {
            quiet(left) && quiet(right)
        }
        ExprKind::Compare {
            first,
            links,
            calls,
        } => {
            calls.iter().all(Option::is_none)
                && quiet(first)
                && links.iter().all(|(_, value)| quiet(value))
        }
        ExprKind::Literal(fields) => fields.iter().all(|(_, value)| quiet(value)),
        ExprKind::Variant { values, .. } => values.iter().all(quiet),
        _ => false,
    }
}

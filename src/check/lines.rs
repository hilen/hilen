//! The values with no name that run a `drop` when they go, like the `File`
//! of `print(File { name: "a" }.name)`. Each one waits in a local of its
//! own from where it is made to the end of its line, and drops there, or
//! where the code leaves the line before its end. Explicit code gives it a
//! name with `let`.

use super::{
    body::{Kind, Local, Scope},
    facts::Dropped,
    heap::is_place,
};
use crate::{
    ast,
    error::Pos,
    typed::{self, Expr, ExprKind, Place, Statement as Step, Type, heap::HeapOp},
};

/// A line that is read now: a statement, or the last value of a block.
pub(super) struct Line {
    /// None for a line explicit code cannot give a `let` in front, the
    /// condition of a `while`.
    pub(super) pos: Option<Pos>,
    /// How many blocks stood around the line when it started.
    depth: usize,
    /// The locals of its values with no name, in the order they are made.
    values: Vec<usize>,
}

impl Scope<'_> {
    pub(super) fn open_line(&mut self, pos: Option<Pos>) {
        self.lines.push(Line {
            pos,
            depth: self.blocks.len(),
            values: Vec::new(),
        });
    }

    /// The line read last ends. Gives its values that still hold one, the
    /// last made first.
    pub(super) fn close_line(&mut self) -> Vec<usize> {
        let Some(line) = self.lines.pop() else {
            return Vec::new();
        };
        line.values
            .into_iter()
            .rev()
            .filter(|local| !self.moved.iter().any(|(moved, _)| moved == local))
            .collect()
    }

    /// `value` kept in a local of its own when it is a value with no name
    /// that runs a `drop`, so it drops at the end of its line. A heap, a
    /// `Weak` and a value outside a line stay as they are.
    pub(super) fn kept(&mut self, value: Expr, pos: Pos) -> Expr {
        let ty = self.now(value.ty);
        let waits = matches!(ty, Type::Struct(_) | Type::Array(_) | Type::Dict(_))
            && !self.lines.is_empty()
            && !value.borrowed_branch()
            && !self.is_slice(&value)
            && !is_place(&value)
            && !self.is_waiting(&value)
            && self.tables.holds_drop(ty);
        if !waits {
            return value;
        }
        self.keep_for_line(value, pos)
    }

    pub(super) fn keep_for_line(&mut self, value: Expr, pos: Pos) -> Expr {
        let ty = self.now(value.ty);
        let local = self.wait(ty, pos);
        let place = Place {
            local,
            reals: 0..self.size(ty),
            hops: Vec::new(),
            ty,
        };
        Expr {
            kind: ExprKind::Block(typed::Block {
                steps: vec![Step::Set {
                    place,
                    value,
                    first: true,
                }],
                tail: Some(Box::new(self.local(local))),
                drops: Vec::new(),
                lines: None,
            }),
            ty,
        }
    }

    /// A new local for the value with no name of the type `ty` at `pos`,
    /// which waits for the end of the line read now.
    pub(super) fn wait(&mut self, ty: Type, pos: Pos) -> usize {
        self.wait_at(ty, pos, self.lines.len().checked_sub(1))
    }

    pub(super) fn wait_at(&mut self, ty: Type, pos: Pos, line: Option<usize>) -> usize {
        let local = self.locals.len();
        self.locals.push(Local {
            name: "",
            ty,
            kind: Kind::Variable,
            declared: None,
            known: None,
        });
        if let Some(line) = line.and_then(|at| self.lines.get_mut(at)) {
            line.values.push(local);
            if let Some(at) = line.pos {
                self.found.note_temp(at, pos, ty);
            }
        }
        self.waiting.push((local, pos));
        local
    }

    /// A value nothing takes drops at once. Explicit code writes that
    /// with `.drop()` behind a call or a value made in place, like
    /// `make("a").drop()`.
    pub(super) fn unused(&mut self, source: &ast::Expr, value: &Expr) {
        let written = matches!(
            source.kind,
            ast::ExprKind::Call { .. }
                | ast::ExprKind::MethodCall { .. }
                | ast::ExprKind::Literal { .. }
                | ast::ExprKind::Case { .. }
        );
        if written && !is_place(value) && self.tables.holds_drop(self.now(value.ty)) {
            self.found.note_dropped_now(source.pos);
        }
    }

    /// The local holds a value with no name that waits for its line.
    pub(super) fn waits(&self, local: usize) -> bool {
        self.waiting.iter().any(|(waiting, _)| *waiting == local)
    }

    pub(super) fn keep_until_block_end(&mut self, local: usize) {
        if let Some(line) = self.lines.last_mut()
            && let Some(at) = line.values.iter().position(|&value| value == local)
        {
            line.values.remove(at);
            self.visible.push(local);
        }
    }

    pub(super) fn is_waiting(&self, value: &Expr) -> bool {
        let ExprKind::Block(block) = &value.kind else {
            return false;
        };
        matches!(
            block.tail.as_deref(),
            Some(Expr { kind: ExprKind::Local(local), .. }) if self.waits(*local)
        )
    }

    /// The local as explicit code names it where it drops.
    pub(super) fn dropped_of(&self, local: usize) -> Dropped {
        match self.waiting.iter().find(|(waiting, _)| *waiting == local) {
            Some((_, pos)) => Dropped::Value(*pos),
            None => Dropped::Name(self.locals[local].name.to_string()),
        }
    }

    /// The values of the lines read now in the block at `at` in `blocks`,
    /// the last made first.
    pub(super) fn line_values(&self, at: usize) -> Vec<usize> {
        self.lines
            .iter()
            .rev()
            .filter(|line| line.depth == at + 1)
            .flat_map(|line| line.values.iter().rev().copied())
            .collect()
    }

    /// A step that drops the value of `local` at once.
    pub(super) fn drop_step(&self, local: usize) -> Step {
        let ty = self.now(self.locals[local].ty);
        Step::Run(Expr {
            kind: ExprKind::Heap(HeapOp::Move {
                local,
                reals: 0..self.size(ty),
            }),
            ty,
        })
    }
}

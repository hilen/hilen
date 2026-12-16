//! The text locals that hold a text in quotes their whole life: set once,
//! from the quotes, and never changed or moved. Such a local is a
//! `TextView` in C, with no block and no drop. The same walk tells whether
//! code changes a local that a view points into.

use super::numbers::letters_of;
use crate::typed::{Block, Expr, ExprKind, Inside, Piece, Place, Statement, Type, heap::HeapOp};

pub(super) fn local_kinds(body: &Block, types: &[Type], params: usize) -> (Vec<bool>, Vec<usize>) {
    let mut tally = Tally {
        counters: Vec::new(),
        sets: vec![0; types.len()],
        quoted: vec![true; types.len()],
    };
    tally.block(body);
    let quoted = (0..types.len())
        .map(|local| {
            local >= params
                && types[local] == Type::Text
                && tally.sets[local] == 1
                && tally.quoted[local]
        })
        .collect();
    (quoted, tally.counters)
}

/// Whether the code of `exprs` and `blocks` sets, changes or moves any of
/// `locals`, of the `count` locals of the function.
pub(super) fn changes<'e>(
    exprs: impl IntoIterator<Item = &'e Expr>,
    blocks: &[&Block],
    locals: &[usize],
    count: usize,
) -> bool {
    let mut tally = Tally {
        counters: Vec::new(),
        sets: vec![0; count],
        quoted: vec![true; count],
    };
    for expr in exprs {
        tally.expr(expr);
    }
    for block in blocks {
        tally.block(block);
    }
    locals.iter().any(|local| {
        tally.sets.get(*local).is_some_and(|sets| *sets > 0)
            || !tally.quoted.get(*local).copied().unwrap_or(true)
    })
}

struct Tally {
    counters: Vec<usize>,
    /// How many `Set` statements give each local a whole new value.
    sets: Vec<u32>,
    /// No code but a `Set` from a text in quotes writes the local.
    quoted: Vec<bool>,
}

impl Tally {
    fn changed(&mut self, local: usize) {
        if let Some(quoted) = self.quoted.get_mut(local) {
            *quoted = false;
        }
    }

    fn place(&mut self, place: &Place) {
        self.changed(place.local);
        self.hops(place);
    }

    fn hops(&mut self, place: &Place) {
        for hop in &place.hops {
            if let Inside::Element(inner) | Inside::Value(inner) = &hop.into {
                self.expr(inner);
            }
        }
    }

    fn block(&mut self, block: &Block) {
        for step in &block.steps {
            self.statement(step);
        }
        if let Some(tail) = &block.tail {
            self.expr(tail);
        }
    }

    fn statement(&mut self, statement: &Statement) {
        match statement {
            Statement::Set { place, value, .. } => {
                if place.hops.is_empty() && place.ty == Type::Text {
                    if let Some(sets) = self.sets.get_mut(place.local) {
                        *sets += 1;
                    }
                    if letters_of(value).is_none() {
                        self.changed(place.local);
                    }
                    self.hops(place);
                } else {
                    self.place(place);
                }
                self.expr(value);
            }
            Statement::Run(value) => self.expr(value),
            Statement::While { condition, body } => {
                self.expr(condition);
                self.block(body);
            }
            Statement::For {
                counter,
                from,
                to,
                body,
                ..
            } => {
                self.counters.push(*counter);
                self.changed(*counter);
                self.expr(from);
                self.expr(to);
                self.block(body);
            }
            Statement::Each {
                element,
                list,
                body,
            } => {
                self.changed(*element);
                self.expr(list);
                self.block(body);
            }
            Statement::Unrolled(bodies) => {
                for body in bodies {
                    self.block(body);
                }
            }
            Statement::Return(value, _) => {
                if let Some(value) = value {
                    self.expr(value);
                }
            }
            Statement::Bail { held, .. } => self.changed(*held),
            Statement::Break(_) | Statement::Continue(_) => {}
        }
    }

    fn all(&mut self, values: &[Expr]) {
        for value in values {
            self.expr(value);
        }
    }

    fn expr(&mut self, expr: &Expr) {
        match &expr.kind {
            ExprKind::Number(_)
            | ExprKind::Whole(_)
            | ExprKind::PrintText(..)
            | ExprKind::Text(_)
            | ExprKind::Known(_)
            | ExprKind::Local(_) => {}
            ExprKind::Heap(HeapOp::Move { local, .. }) => self.changed(*local),
            ExprKind::MovedOut { local, part, place } => {
                self.changed(*local);
                self.expr(part);
                if let Some(place) = place {
                    self.place(place);
                }
            }
            ExprKind::Heap(HeapOp::Get(inner) | HeapOp::Deref { base: inner, .. })
            | ExprKind::Convert(inner)
            | ExprKind::Cloned(inner)
            | ExprKind::Flip(inner)
            | ExprKind::Negate(inner)
            | ExprKind::Print(inner, _)
            | ExprKind::Expect {
                condition: inner, ..
            }
            | ExprKind::Not(inner)
            | ExprKind::CaseOf(inner)
            | ExprKind::Unwrap { value: inner, .. }
            | ExprKind::Constant { value: inner, .. }
            | ExprKind::Part { base: inner, .. } => self.expr(inner),
            ExprKind::Bits { left, right, .. }
            | ExprKind::Binary { left, right, .. }
            | ExprKind::Logic { left, right, .. }
            | ExprKind::Element {
                base: left,
                index: right,
            }
            | ExprKind::Value {
                base: left,
                key: right,
            } => {
                self.expr(left);
                self.expr(right);
            }
            ExprKind::Closure { captures, .. } => self.all(captures),
            ExprKind::CallValue { function, args } => {
                self.expr(function);
                self.all(args);
            }
            ExprKind::Literal(fields) => {
                for (_, field) in fields {
                    self.expr(field);
                }
            }
            ExprKind::Variant { values, .. } | ExprKind::Array(values) => self.all(values),
            ExprKind::Call { args, changed, .. } => {
                self.all(args);
                if let Some(place) = changed {
                    self.place(place);
                }
            }
            ExprKind::Foreign { args, outs, .. } => {
                self.all(args);
                for place in outs {
                    self.place(place);
                }
            }
            ExprKind::Format(pieces) => {
                for piece in pieces {
                    if let Piece::Value(value) = piece {
                        self.expr(value);
                    }
                }
            }
            ExprKind::Block(block) => self.block(block),
            ExprKind::If {
                condition,
                then,
                otherwise,
            } => {
                self.expr(condition);
                self.block(then);
                self.block(otherwise);
            }
            ExprKind::Match { value, arms } => {
                self.expr(value);
                for (_, block) in arms {
                    self.block(block);
                }
            }
            ExprKind::Compare { first, links, .. } => {
                self.expr(first);
                for (_, right) in links {
                    self.expr(right);
                }
            }
            ExprKind::Dict(entries) => {
                for (key, value) in entries {
                    self.expr(key);
                    self.expr(value);
                }
            }
        }
    }
}

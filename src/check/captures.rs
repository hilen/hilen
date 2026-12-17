#[cfg(not(bootstrap))]
mod reads;
#[cfg(any(test, bootstrap))]
mod reference;

#[cfg(not(bootstrap))]
pub(super) use reads::{any_name, names, read_names, statement_names};
#[cfg(bootstrap)]
pub(super) use reference::{any_name, names, read_names, statement_names};

use crate::typed::{Block, Expr, ExprKind, Inside, Piece, Place, Statement, heap::HeapOp};

/// Gives each local a value names the place `new` says for it.
pub(super) fn renumber(expr: &mut Expr, new: &mut dyn FnMut(usize) -> usize) {
    match &mut expr.kind {
        ExprKind::Number(_)
        | ExprKind::Whole(_)
        | ExprKind::PrintText(..)
        | ExprKind::Text(_)
        | ExprKind::Known(_) => {}
        ExprKind::Local(local) | ExprKind::Heap(HeapOp::Move { local, .. }) => {
            *local = new(*local);
        }
        ExprKind::Mutable(place) => in_place(place, new),
        ExprKind::MovedOut { local, part, place } => {
            *local = new(*local);
            renumber(part, new);
            if let Some(place) = place {
                in_place(place, new);
            }
        }
        ExprKind::Heap(HeapOp::Get(inner) | HeapOp::Deref { base: inner, .. }) => {
            renumber(inner, new);
        }
        ExprKind::Convert(inner)
        | ExprKind::Borrowed(inner, _)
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
        | ExprKind::Part { base: inner, .. } => renumber(inner, new),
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
            renumber(left, new);
            renumber(right, new);
        }
        ExprKind::Closure { captures, .. } => all(captures, new),
        ExprKind::CallValue { function, args } => {
            renumber(function, new);
            all(args, new);
        }
        ExprKind::Literal(fields) => {
            for (_, field) in fields {
                renumber(field, new);
            }
        }
        ExprKind::Variant { values, .. } => all(values, new),
        ExprKind::Call { args, changed, .. } => {
            all(args, new);
            if let Some(place) = changed {
                in_place(place, new);
            }
        }
        ExprKind::Foreign { args, outs, .. } => {
            all(args, new);
            for place in outs {
                in_place(place, new);
            }
        }
        ExprKind::Format(pieces) => {
            for piece in pieces {
                if let Piece::Value(value) = piece {
                    renumber(value, new);
                }
            }
        }
        ExprKind::Block(block) => in_block(block, new),
        ExprKind::If {
            condition,
            then,
            otherwise,
        } => {
            renumber(condition, new);
            in_block(then, new);
            in_block(otherwise, new);
        }
        ExprKind::Match { value, arms } => {
            renumber(value, new);
            for (_, block) in arms {
                in_block(block, new);
            }
        }
        ExprKind::Compare { first, links, .. } => {
            renumber(first, new);
            for (_, right) in links {
                renumber(right, new);
            }
        }
        ExprKind::Array(elements) => all(elements, new),
        ExprKind::Dict(entries) => {
            for (key, value) in entries {
                renumber(key, new);
                renumber(value, new);
            }
        }
    }
}

fn all(values: &mut [Expr], new: &mut dyn FnMut(usize) -> usize) {
    for value in values {
        renumber(value, new);
    }
}

fn in_place(place: &mut Place, new: &mut dyn FnMut(usize) -> usize) {
    place.local = new(place.local);
    for hop in &mut place.hops {
        match &mut hop.into {
            Inside::Element(inner) | Inside::Value(inner) => renumber(inner, new),
            Inside::Heap { .. } => {}
        }
    }
}

fn in_block(block: &mut Block, new: &mut dyn FnMut(usize) -> usize) {
    for step in &mut block.steps {
        match step {
            Statement::Set { place, value, .. } => {
                in_place(place, new);
                renumber(value, new);
            }
            Statement::Run(value) => renumber(value, new),
            Statement::While { condition, body } => {
                renumber(condition, new);
                in_block(body, new);
            }
            Statement::For {
                counter,
                from,
                to,
                body,
                ..
            } => {
                *counter = new(*counter);
                renumber(from, new);
                renumber(to, new);
                in_block(body, new);
            }
            Statement::Each {
                element,
                list,
                body,
                ..
            } => {
                *element = new(*element);
                renumber(list, new);
                in_block(body, new);
            }
            Statement::Unrolled(bodies) => {
                for body in bodies {
                    in_block(body, new);
                }
            }
            Statement::Return(value, drops) => {
                if let Some(value) = value {
                    renumber(value, new);
                }
                each(drops, new);
            }
            Statement::Bail { held, drops, .. } => {
                *held = new(*held);
                each(drops, new);
            }
            Statement::Break(drops) | Statement::Continue(drops) => each(drops, new),
        }
    }
    if let Some(tail) = &mut block.tail {
        renumber(tail, new);
    }
    each(&mut block.drops, new);
}

fn each(locals: &mut [usize], new: &mut dyn FnMut(usize) -> usize) {
    for local in locals {
        *local = new(*local);
    }
}

//! The 2 walks a function written in place needs. One reads the source of
//! a value and says if it names `a` or `b`, which makes the value the body
//! of a function. The other gives the locals of a checked body new places,
//! when the body becomes a function of its own.

use crate::{
    ast::{self, ExprKind as Source, PARAM, SECOND},
    typed::{Block, Expr, ExprKind, Inside, Piece, Place, Statement, heap::HeapOp},
};

/// The value names `a`, or with `second` also `b`.
pub(super) fn names(expr: &ast::Expr, second: bool) -> bool {
    let named = |name: &str| name == PARAM || (second && name == SECOND);
    let any = |values: &[ast::Expr]| values.iter().any(|value| names(value, second));
    match &expr.kind {
        Source::Number(_)
        | Source::Whole(_)
        | Source::Imaginary(_)
        | Source::Byte(_)
        | Source::Text(_)
        | Source::Bool(_)
        | Source::SelfValue => false,
        Source::Format(pieces) => pieces
            .iter()
            .any(|piece| matches!(piece, ast::Piece::Value(value) if names(value, second))),
        Source::Variable(name) => named(name),
        Source::Negate(inner)
        | Source::Not(inner)
        | Source::Try(inner)
        | Source::Unwrap(inner)
        | Source::Expect {
            condition: inner, ..
        } => names(inner, second),
        Source::Binary { left, right, .. } | Source::Logic { left, right, .. } => {
            names(left, second) || names(right, second)
        }
        Source::Shift { value, by, .. } => names(value, second) || names(by, second),
        Source::Compare { first, links } => {
            names(first, second) || links.iter().any(|link| names(&link.right, second))
        }
        Source::Call { name, args, .. } => named(name) || any(args),
        Source::Array(elements) => any(elements),
        Source::Dict(entries) => entries
            .iter()
            .any(|(key, value)| names(key, second) || names(value, second)),
        Source::Index { base, index } => names(base, second) || names(index, second),
        Source::Field { base, .. } => names(base, second),
        Source::MethodCall { base, args, .. } => names(base, second) || any(args),
        Source::Literal { fields, .. } => fields.iter().any(|field| names(&field.value, second)),
        Source::If {
            condition,
            then,
            otherwise,
        } => {
            names(condition, second)
                || block_names(then, second)
                || otherwise
                    .as_ref()
                    .is_some_and(|block| block_names(block, second))
        }
        Source::Case { args, .. } => args.as_ref().is_some_and(|args| any(args)),
        Source::Match { value, arms, .. } => {
            names(value, second) || arms.iter().any(|arm| block_names(&arm.body, second))
        }
    }
}

fn block_names(block: &ast::Block, second: bool) -> bool {
    let tail = block.tail.as_ref();
    block
        .statements
        .iter()
        .any(|statement| statement_names(statement, second))
        || tail.is_some_and(|tail| names(tail, second))
}

fn statement_names(statement: &ast::Statement, second: bool) -> bool {
    match statement {
        ast::Statement::Declare { value, .. }
        | ast::Statement::Expr(value)
        | ast::Statement::Drop { value, .. } => names(value, second),
        ast::Statement::Assign { target, value, .. }
        | ast::Statement::Update { target, value, .. } => {
            names(target, second) || names(value, second)
        }
        ast::Statement::Guard {
            target,
            value,
            otherwise,
            ..
        } => names(target, second) || names(value, second) || block_names(otherwise, second),
        ast::Statement::While { condition, body } => {
            names(condition, second) || block_names(body, second)
        }
        ast::Statement::For { from, to, body, .. } => {
            names(from, second) || names(to, second) || block_names(body, second)
        }
        ast::Statement::Each { list, body, .. } => names(list, second) || block_names(body, second),
        ast::Statement::Return { value, .. } => {
            value.as_ref().is_some_and(|value| names(value, second))
        }
        ast::Statement::Break(_) | ast::Statement::Continue(_) => false,
    }
}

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
        ExprKind::Heap(
            HeapOp::New(inner)
            | HeapOp::Weak(inner)
            | HeapOp::Get(inner)
            | HeapOp::Deref { base: inner, .. },
        ) => renumber(inner, new),
        ExprKind::Convert(inner)
        | ExprKind::Flip(inner)
        | ExprKind::Negate(inner)
        | ExprKind::Print(inner, _)
        | ExprKind::Expect {
            condition: inner, ..
        }
        | ExprKind::Not(inner)
        | ExprKind::Unwrap { value: inner, .. }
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
        ExprKind::Call { args, changed, .. } | ExprKind::Builtin { args, changed, .. } => {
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
        ExprKind::Compare { first, links } => {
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
            Statement::Set { place, value } => {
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
            Statement::Return(value) => {
                if let Some(value) = value {
                    renumber(value, new);
                }
            }
            Statement::Bail { held, .. } => *held = new(*held),
            Statement::Break | Statement::Continue => {}
        }
    }
    if let Some(tail) = &mut block.tail {
        renumber(tail, new);
    }
}

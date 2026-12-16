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
    any_name(expr, &mut |name| {
        name == PARAM || (second && name == SECOND)
    })
}

/// Each name the value reads, once, in the order it reads them. A
/// function made in place in it does not read its own values.
pub(super) fn read_names(expr: &ast::Expr) -> Vec<String> {
    let mut found: Vec<String> = Vec::new();
    any_name(expr, &mut |name| {
        if !found.iter().any(|known| known == name) {
            found.push(name.to_string());
        }
        false
    });
    found
}

/// Whether `seen` holds for a name the value reads.
pub(super) fn any_name(expr: &ast::Expr, seen: &mut dyn FnMut(&str) -> bool) -> bool {
    let any = |values: &[ast::Expr], seen: &mut dyn FnMut(&str) -> bool| {
        values.iter().any(|value| any_name(value, seen))
    };
    match &expr.kind {
        Source::Number(_)
        | Source::Whole(_)
        | Source::Imaginary(_)
        | Source::Byte(_)
        | Source::Text(_)
        | Source::Bool(_)
        | Source::SelfValue
        | Source::TypeOf(_)
        | Source::Fresh { .. } => false,
        Source::Format(pieces) => pieces
            .iter()
            .any(|piece| matches!(piece, ast::Piece::Value(value) if any_name(value, seen))),
        Source::Variable(name) => seen(name),
        Source::Schedule { call: inner, .. }
        | Source::Negate(inner)
        | Source::Not(inner)
        | Source::Try(inner)
        | Source::Unwrap(inner)
        | Source::Expect {
            condition: inner, ..
        } => any_name(inner, seen),
        Source::Binary { left, right, .. } | Source::Logic { left, right, .. } => {
            any_name(left, seen) || any_name(right, seen)
        }
        Source::Shift { value, by, .. } => any_name(value, seen) || any_name(by, seen),
        Source::Compare { first, links } => {
            any_name(first, seen) || links.iter().any(|link| any_name(&link.right, seen))
        }
        Source::Call { name, args, .. } => seen(name) || any(args, seen),
        Source::Array(elements) => any(elements, seen),
        Source::Dict(entries) => entries
            .iter()
            .any(|(key, value)| any_name(key, seen) || any_name(value, seen)),
        Source::Index { base, index } => any_name(base, seen) || any_name(index, seen),
        Source::Field { base, .. } => any_name(base, seen),
        Source::MethodCall { base, args, .. } => any_name(base, seen) || any(args, seen),
        Source::Literal { fields, .. } => fields.iter().any(|field| any_name(&field.value, seen)),
        Source::If {
            condition,
            then,
            otherwise,
        } => {
            any_name(condition, seen)
                || block_names(then, seen)
                || otherwise
                    .as_ref()
                    .is_some_and(|block| block_names(block, seen))
        }
        Source::Case { args, .. } => args.as_ref().is_some_and(|args| any(args, seen)),
        Source::Match { value, arms, .. } => {
            any_name(value, seen) || arms.iter().any(|arm| block_names(&arm.body, seen))
        }
        // A function with its head written does not read its own values
        // from the code around it.
        Source::Lambda(lambda) => {
            let own = |name: &str| lambda.params.iter().any(|param| param.name == name);
            block_names(&lambda.body, &mut |name| !own(name) && seen(name))
        }
    }
}

fn block_names(block: &ast::Block, seen: &mut dyn FnMut(&str) -> bool) -> bool {
    let tail = block.tail.as_ref();
    block
        .statements
        .iter()
        .any(|statement| statement_names(statement, seen))
        || tail.is_some_and(|tail| any_name(tail, seen))
}

pub(super) fn statement_names(
    statement: &ast::Statement,
    seen: &mut dyn FnMut(&str) -> bool,
) -> bool {
    match statement {
        ast::Statement::Declare { value, .. }
        | ast::Statement::Expr(value)
        | ast::Statement::Drop { value, .. } => any_name(value, seen),
        ast::Statement::Assign { target, value, .. }
        | ast::Statement::Update { target, value, .. } => {
            any_name(target, seen) || any_name(value, seen)
        }
        ast::Statement::Guard {
            target,
            value,
            otherwise,
            ..
        } => any_name(target, seen) || any_name(value, seen) || block_names(otherwise, seen),
        ast::Statement::While { condition, body } => {
            any_name(condition, seen) || block_names(body, seen)
        }
        ast::Statement::For { from, to, body, .. } => {
            any_name(from, seen) || any_name(to, seen) || block_names(body, seen)
        }
        ast::Statement::Each { list, body, .. } => any_name(list, seen) || block_names(body, seen),
        ast::Statement::Return { value, .. } => {
            value.as_ref().is_some_and(|value| any_name(value, seen))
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

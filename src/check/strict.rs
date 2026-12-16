//! The check of explicit code: it leaves nothing for the checker to find.
//! Code that the conversion made from implicit code and that still leaves
//! something out is a fault of the conversion.

use super::{Facts, Written};
use crate::{
    ast::{Body, Function, Overload, Program},
    error::{Error, Pos, Unit},
};

/// The first place where the explicit code of the own code leaves out
/// something the checker found, None when it leaves nothing out.
pub fn left_out(program: &Program, facts: &Facts) -> Option<Error> {
    let own = |pos: &Pos| pos.origin.unit() == Unit::Own;
    let first = |places: Vec<Pos>, what: &str| {
        let pos = places
            .into_iter()
            .filter(own)
            .min_by_key(|pos| (pos.line, pos.column))?;
        Some(Error::at(
            pos,
            format!(
                "explicit code leaves out {what} here, a fault of the conversion to explicit code"
            ),
        ))
    };
    // A place whose type varies from 1 read of it to the next has no 1
    // type to write, so explicit code leaves it out there.
    let typed = |pos: &Pos, written: &Written| matches!(written, Written::Is(_)).then_some(*pos);
    let prefixes = facts
        .prefixes
        .iter()
        .filter_map(|(pos, written)| typed(pos, written))
        .collect();
    let types = facts
        .types
        .iter()
        .filter(|(_, each)| each.iter().all(|written| matches!(written, Written::Is(_))))
        .map(|(pos, _)| *pos)
        .collect();
    let wraps = facts
        .wraps
        .iter()
        .filter_map(|(pos, (_, written))| typed(pos, written))
        .collect();
    first(facts.of_self.iter().copied().collect(), "`self.`")
        .or_else(|| {
            first(
                facts.bare_calls.iter().copied().collect(),
                "the `()` of a call",
            )
        })
        .or_else(|| first(prefixes, "the type in front of a case or a struct value"))
        .or_else(|| first(types, "the types of a template"))
        .or_else(|| {
            first(
                facts.lambdas.keys().copied().collect(),
                "the head of a function made in place",
            )
        })
        .or_else(|| first(wraps, "the type a value becomes"))
        .or_else(|| {
            let names = facts
                .names
                .iter()
                .filter_map(|(pos, written)| typed(pos, written))
                .collect();
            first(names, "the type of a new name")
        })
        .or_else(|| first(heads(program, facts), "a part of the head of a function"))
        .or_else(|| first(numbers(facts), "the type of a number"))
        .or_else(|| first(facts.drops.keys().copied().collect(), "a `drop()`"))
        .or_else(|| {
            let unmarked = facts
                .lent
                .iter()
                .filter(|pos| !program.lent.contains(pos) && !heads_at(program, **pos))
                .copied()
                .collect();
            first(unmarked, "the `&` of a value that is lent")
        })
        .or_else(|| {
            first(
                facts.temps.keys().copied().collect(),
                "a name for a value with no name",
            )
        })
        .or_else(|| first(facts.dropped_now.iter().copied().collect(), "a `.drop()`"))
        .or_else(|| {
            first(
                facts.elses.keys().copied().collect(),
                "an `else` with a `drop()`",
            )
        })
}

/// The written numbers whose type is not their own and that no conversion
/// writes. A number with a dot is an `F64` on its own, any other one an `I64`.
fn numbers(facts: &Facts) -> Vec<Pos> {
    facts
        .numbers
        .iter()
        .filter_map(|(pos, written)| {
            let Written::Is(ty) = written else {
                return None;
            };
            let own = if facts.dotted.contains(pos) {
                "F64"
            } else {
                "I64"
            };
            (ty != own && !facts.converted.contains(pos)).then_some(*pos)
        })
        .collect()
}

/// The places of the functions of the own code whose head leaves out what
/// it gives, a `self`, a `mut` or the name of its parameter.
/// A parameter of a head stands at `pos`.
fn heads_at(program: &Program, pos: Pos) -> bool {
    let has = |function: &Function| function.params.iter().any(|param| param.pos == pos);
    program.functions.iter().any(has)
        || program
            .impls
            .iter()
            .any(|block| block.methods.iter().chain(&block.statics).any(has))
}

fn heads(program: &Program, facts: &Facts) -> Vec<Pos> {
    let mut places = Vec::new();
    let mut look = |function: &Function, method: bool| {
        if !matches!(function.body, Body::Code(_)) {
            return;
        }
        // The head of `[]=` writes the new element `b` as the type behind
        // its `->`, and it gives nothing.
        let element = function.name == Overload::IndexMut.written();
        let gives = matches!(facts.gives.get(&function.pos), Some(Written::Is(_)));
        if function.result.is_none() && gives && !element {
            places.push(function.pos);
        }
        if method && function.receiver.is_none() {
            places.push(function.pos);
        }
        let written = function.params.len().saturating_sub(usize::from(element));
        for param in &function.params[..written] {
            // A head with only a type gives its parameter no written name.
            let named = param.pos != param.ty.pos;
            let unmarked = (!param.mutable && facts.changed.contains(&param.pos))
                || (!param.lent && facts.lent.contains(&param.pos));
            if !named || unmarked {
                places.push(param.pos);
            }
        }
    };
    for function in &program.functions {
        look(function, false);
    }
    for block in &program.impls {
        for method in &block.methods {
            look(method, true);
        }
        for function in &block.statics {
            look(function, false);
        }
    }
    places
}

//! Which calls become the body of the function they call. A small function
//! is taken into each of its callers, so a sign like the `+` of 2 complex
//! numbers costs the same as the additions written out by hand.

use std::{borrow::Cow, collections::HashMap};

use cranelift::codegen::{
    inline::{Inline, InlineCommand},
    ir,
};

use crate::typed::{Block, Expr, ExprKind, Inside, Piece, Place, Program, Statement, heap::HeapOp};

/// The most instructions a function can have and still be taken into its
/// callers. A bigger one stays a call. Every sign and small method of the
/// standard library has 28 or less, and timed programs got no faster with
/// a limit above 40.
const SMALL: usize = 40;

/// The function is small enough to be taken into its callers.
pub(super) fn is_small(code: &ir::Function) -> bool {
    let instructions: usize = code
        .layout
        .blocks()
        .map(|block| code.layout.block_insts(block).count())
        .sum();
    instructions <= SMALL
}

/// Tells Cranelift at each call if the body of the called function goes
/// there.
pub(super) struct Inliner<'a> {
    /// The body of each small function that is done, by its place in the
    /// program. A function that is not done yet stays a call, so a function
    /// that calls itself never takes itself in.
    pub(super) small: &'a [Option<ir::Function>],
    /// The place of each function in the program, by the number the module
    /// gave it.
    pub(super) places: &'a HashMap<u32, usize>,
}

impl Inline for Inliner<'_> {
    fn inline(
        &mut self,
        caller: &ir::Function,
        _: ir::Inst,
        _: ir::Opcode,
        callee: ir::FuncRef,
        _: &[ir::Value],
    ) -> InlineCommand<'_> {
        let ir::ExternalName::User(name) = caller.dfg.ext_funcs[callee].name else {
            return InlineCommand::KeepCall;
        };
        let name = &caller.params.user_named_funcs()[name];
        // The module names a function by the namespace 0 and its number.
        let place = (name.namespace == 0)
            .then(|| self.places.get(&name.index))
            .flatten();
        match place.and_then(|place| self.small[*place].as_ref()) {
            Some(body) => InlineCommand::Inline {
                callee: Cow::Borrowed(body),
                // The calls left in a body that is done are the ones that
                // stay calls.
                visit_callee: false,
            },
            None => InlineCommand::KeepCall,
        }
    }
}

/// The functions a build needs, in an order where each one stands behind
/// the functions it calls, as far as no ring of calls forbids that. A
/// function whose code is in a library or in C, or that is made only on
/// use, is in the list only when the code the build makes calls it.
pub(super) fn callees_first(program: &Program) -> Vec<usize> {
    let mut order = Vec::with_capacity(program.functions.len());
    let mut seen = vec![false; program.functions.len()];
    for (start, function) in program.functions.iter().enumerate() {
        if !function.ready && !function.on_use {
            visit(program, start, &mut seen, &mut order);
        }
    }
    order
}

fn visit(program: &Program, at: usize, seen: &mut [bool], order: &mut Vec<usize>) {
    if seen[at] {
        return;
    }
    seen[at] = true;
    if let Some(body) = &program.functions[at].body {
        let mut called = Vec::new();
        block_calls(body, &mut called);
        for callee in called {
            visit(program, callee, seen, order);
        }
    }
    order.push(at);
}

fn block_calls(block: &Block, called: &mut Vec<usize>) {
    for step in &block.steps {
        match step {
            Statement::Set { place, value } => {
                place_calls(place, called);
                calls(value, called);
            }
            Statement::Run(value) => calls(value, called),
            Statement::Each { list, body, .. } => {
                calls(list, called);
                block_calls(body, called);
            }
            Statement::While { condition, body } => {
                calls(condition, called);
                block_calls(body, called);
            }
            Statement::For { from, to, body, .. } => {
                calls(from, called);
                calls(to, called);
                block_calls(body, called);
            }
            Statement::Unrolled(bodies) => {
                for body in bodies {
                    block_calls(body, called);
                }
            }
            Statement::Return(Some(value), _) => calls(value, called),
            Statement::Break(_)
            | Statement::Continue(_)
            | Statement::Return(None, _)
            | Statement::Bail { .. } => {}
        }
    }
    if let Some(tail) = &block.tail {
        calls(tail, called);
    }
}

/// The functions an expression calls, by their place in the program.
fn calls(expr: &Expr, called: &mut Vec<usize>) {
    match &expr.kind {
        ExprKind::Number(_)
        | ExprKind::Whole(_)
        | ExprKind::Local(_)
        | ExprKind::Known(_)
        | ExprKind::PrintText(..)
        | ExprKind::Text(_) => {}
        ExprKind::Format(pieces) => {
            for piece in pieces {
                if let Piece::Value(value) = piece {
                    calls(value, called);
                }
            }
        }
        ExprKind::Heap(HeapOp::Move { .. }) => {}
        ExprKind::Part { base: inner, .. }
        | ExprKind::Heap(
            HeapOp::New(inner)
            | HeapOp::Weak(inner)
            | HeapOp::Get(inner)
            | HeapOp::Deref { base: inner, .. },
        )
        | ExprKind::Convert(inner)
        | ExprKind::Cloned(inner)
        | ExprKind::MovedOut { part: inner, .. }
        | ExprKind::Flip(inner)
        | ExprKind::Negate(inner)
        | ExprKind::Print(inner, _)
        | ExprKind::Expect {
            condition: inner, ..
        }
        | ExprKind::Unwrap { value: inner, .. }
        | ExprKind::CaseOf(inner)
        | ExprKind::Not(inner) => {
            calls(inner, called);
        }
        ExprKind::Binary { left, right, .. }
        | ExprKind::Bits { left, right, .. }
        | ExprKind::Logic { left, right, .. } => {
            calls(left, called);
            calls(right, called);
        }
        ExprKind::Literal(fields) => {
            for (_, field) in fields {
                calls(field, called);
            }
        }
        ExprKind::Variant { values, .. } => {
            for value in values {
                calls(value, called);
            }
        }
        ExprKind::Call {
            function,
            args,
            changed,
        } => {
            called.push(*function);
            for arg in args {
                calls(arg, called);
            }
            if let Some(place) = changed {
                place_calls(place, called);
            }
        }
        ExprKind::Foreign {
            function,
            args,
            outs,
        } => {
            called.push(*function);
            for arg in args {
                calls(arg, called);
            }
            for place in outs {
                place_calls(place, called);
            }
        }
        ExprKind::Builtin { args, changed, .. } => {
            for arg in args {
                calls(arg, called);
            }
            if let Some(place) = changed {
                place_calls(place, called);
            }
        }
        ExprKind::Array(elements)
        | ExprKind::Closure {
            captures: elements, ..
        } => {
            for element in elements {
                calls(element, called);
            }
        }
        ExprKind::CallValue { function, args } => {
            calls(function, called);
            for arg in args {
                calls(arg, called);
            }
        }
        ExprKind::Dict(entries) => {
            for (key, value) in entries {
                calls(key, called);
                calls(value, called);
            }
        }
        ExprKind::Element { base, index } | ExprKind::Value { base, key: index } => {
            calls(base, called);
            calls(index, called);
        }
        ExprKind::Block(block) => block_calls(block, called),
        ExprKind::If {
            condition,
            then,
            otherwise,
        } => {
            calls(condition, called);
            block_calls(then, called);
            block_calls(otherwise, called);
        }
        ExprKind::Compare { first, links } => {
            calls(first, called);
            for (_, right) in links {
                calls(right, called);
            }
        }
    }
}

/// The functions the indexes and the keys of a place call.
fn place_calls(place: &Place, called: &mut Vec<usize>) {
    for hop in &place.hops {
        match &hop.into {
            Inside::Element(expr) | Inside::Value(expr) => calls(expr, called),
            Inside::Heap { .. } => {}
        }
    }
}

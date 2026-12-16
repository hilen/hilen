//! The functions of the program that are pure: they change nothing outside
//! their own locals, print nothing, read no heap, cannot stop the program
//! and always end. C may run a call of one before or after the other calls
//! of its line, see `once`. A function this cannot prove pure is not.

use super::once::PURE;
use crate::typed::{Block, Expr, ExprKind, Function, Piece, Program, Statement, Type};

/// The C functions of the standard library that only read their values.
const STD_PURE: &[&str] = &["Text_size"];

#[derive(Clone, Copy, PartialEq, Eq)]
enum State {
    Unknown,
    /// Its body is being read, so a call of it now is a recursion.
    Reading,
    Pure,
    Impure,
}

/// Whether each function of the program is pure, by its place.
pub(super) fn pure_functions(program: &Program) -> Vec<bool> {
    let mut states = vec![State::Unknown; program.functions.len()];
    for at in 0..program.functions.len() {
        pure(program, at, &mut states);
    }
    states
        .into_iter()
        .map(|state| state == State::Pure)
        .collect()
}

fn pure(program: &Program, at: usize, states: &mut Vec<State>) -> bool {
    match states[at] {
        State::Pure => return true,
        State::Impure | State::Reading => return false,
        State::Unknown => {}
    }
    states[at] = State::Reading;
    let function = &program.functions[at];
    let found = Reader { program, states }.function(function);
    states[at] = if found { State::Pure } else { State::Impure };
    found
}

struct Reader<'a, 'b> {
    program: &'a Program,
    states: &'b mut Vec<State>,
}

impl Reader<'_, '_> {
    fn function(&mut self, function: &Function) -> bool {
        if let Some(symbol) = &function.import_c {
            return STD_PURE.contains(&symbol.as_str());
        }
        if function.foreign.is_some() {
            return PURE.contains(&function.symbol.as_str());
        }
        if function.changing || function.captures.is_some() || !function.changed_params.is_empty() {
            return false;
        }
        let dropped = function.locals.iter().any(|ty| self.runs_code(*ty));
        match &function.body {
            Some(body) if !dropped => self.block(body),
            _ => false,
        }
    }

    /// A value of the type runs code of the program when it is copied or
    /// dropped.
    fn runs_code(&self, ty: Type) -> bool {
        let Type::Struct(index) = ty else {
            return false;
        };
        let item = &self.program.structs[index];
        item.drop.is_some() || item.copy.is_some()
    }

    fn block(&mut self, block: &Block) -> bool {
        block.steps.iter().all(|step| self.statement(step))
            && block.tail.as_deref().is_none_or(|tail| self.expr(tail))
    }

    fn statement(&mut self, statement: &Statement) -> bool {
        match statement {
            Statement::Set { place, value, .. } => place.hops.is_empty() && self.expr(value),
            Statement::Run(expr) => self.expr(expr),
            Statement::For { from, to, body, .. } => {
                self.expr(from) && self.expr(to) && self.block(body)
            }
            Statement::Each { list, body, .. } => self.expr(list) && self.block(body),
            Statement::Unrolled(blocks) => blocks.iter().all(|block| self.block(block)),
            Statement::Break(_) | Statement::Continue(_) => true,
            Statement::Return(value, _) => value.as_ref().is_none_or(|value| self.expr(value)),
            Statement::Bail { stops, .. } => !stops,
            // A loop with a condition may never end.
            Statement::While { .. } => false,
        }
    }

    fn exprs(&mut self, exprs: &[Expr]) -> bool {
        exprs.iter().all(|expr| self.expr(expr))
    }

    fn expr(&mut self, expr: &Expr) -> bool {
        if self.runs_code(expr.ty) {
            return false;
        }
        let whole = |ty: Type| matches!(ty, Type::Whole(_));
        match &expr.kind {
            ExprKind::Number(_)
            | ExprKind::Whole(_)
            | ExprKind::Local(_)
            | ExprKind::Text(_)
            | ExprKind::Known(_)
            | ExprKind::Constant { .. } => true,
            ExprKind::Part { base, .. } | ExprKind::CaseOf(base) | ExprKind::Not(base) => {
                self.expr(base)
            }
            ExprKind::Borrowed(inner, _) | ExprKind::Cloned(inner) | ExprKind::Flip(inner) => self.expr(inner),
            ExprKind::Mutable(_) => false,
            ExprKind::MovedOut { part, place, .. } => {
                place.as_ref().is_none_or(|place| place.hops.is_empty()) && self.expr(part)
            }
            // A whole number that does not fit stops the program.
            ExprKind::Convert(inner) | ExprKind::Negate(inner) => {
                !whole(expr.ty) && self.expr(inner)
            }
            ExprKind::Binary { left, right, .. } => {
                !whole(expr.ty) && !whole(left.ty) && !whole(right.ty) && self.expr(left) && self.expr(right)
            }
            ExprKind::Logic { left, right, .. } => self.expr(left) && self.expr(right),
            ExprKind::Literal(fields) => fields.iter().all(|(_, value)| self.expr(value)),
            ExprKind::Variant { values, .. } | ExprKind::Array(values) => self.exprs(values),
            ExprKind::Dict(entries) => entries
                .iter()
                .all(|(key, value)| self.expr(key) && self.expr(value)),
            ExprKind::Block(block) => self.block(block),
            ExprKind::If {
                condition,
                then,
                otherwise,
            } => self.expr(condition) && self.block(then) && self.block(otherwise),
            ExprKind::Match { value, arms } => {
                self.expr(value) && arms.iter().all(|(_, block)| self.block(block))
            }
            ExprKind::Compare { first, links, calls } => {
                self.expr(first)
                    && links.iter().all(|(_, value)| self.expr(value))
                    && calls
                        .iter()
                        .flatten()
                        .all(|function| pure(self.program, *function, self.states))
            }
            ExprKind::Call {
                function,
                args,
                changed,
            } => {
                changed.is_none()
                    && self.exprs(args)
                    && pure(self.program, *function, self.states)
            }
            ExprKind::Foreign {
                function,
                args,
                outs,
            } => {
                outs.is_empty()
                    && self.exprs(args)
                    && pure(self.program, *function, self.states)
            }
            ExprKind::Format(pieces) => pieces.iter().all(|piece| match piece {
                Piece::Letters(_) => true,
                // A struct is written with its `text`, a call of its own.
                Piece::Value(value) => !matches!(value.ty, Type::Struct(_)) && self.expr(value),
            }),
            // A shift that goes too far stops the program.
            ExprKind::Bits { .. }
            // A lookup of an element or a key stops the program when it
            // finds none, and so do `expect` and an unwrap.
            | ExprKind::Element { .. }
            | ExprKind::Value { .. }
            | ExprKind::Expect { .. }
            | ExprKind::Unwrap { .. }
            | ExprKind::Print(..)
            | ExprKind::PrintText(..)
            | ExprKind::Heap(_)
            | ExprKind::CallValue { .. }
            | ExprKind::Closure { .. } => false,
        }
    }
}

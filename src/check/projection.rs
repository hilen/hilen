use std::ops::Range;

use super::Tables;
use crate::typed::{Expr, ExprKind, Function, Statement, Type, heap::HeapOp};

#[derive(Clone, PartialEq, Eq)]
pub(super) enum Projection {
    Whole,
    Field(Range<usize>),
}

impl Projection {
    pub(super) fn read(&self, base: Expr, ty: Type) -> Expr {
        match self {
            Self::Whole => base,
            Self::Field(reals) => Expr {
                kind: ExprKind::Part {
                    base: Box::new(base),
                    reals: reals.clone(),
                },
                ty,
            },
        }
    }
}

// Keep the caller's place intact so the use of the result decides when it moves.
pub(super) fn of(tables: &Tables, function: &Function) -> Option<Projection> {
    if function.params != 1 || function.changing || !tables.moves(function.result) {
        return None;
    }
    let body = function.body.as_ref()?;
    let value = match (body.steps.as_slice(), body.tail.as_deref()) {
        ([], Some(value)) | ([Statement::Return(Some(value), _)], None) => value,
        _ => return None,
    };
    match &value.kind {
        ExprKind::Heap(HeapOp::Move { local: 0, reals }) => {
            if function.locals[0] == value.ty {
                Some(Projection::Whole)
            } else {
                Some(Projection::Field(reals.clone()))
            }
        }
        ExprKind::Local(0) => Some(Projection::Whole),
        ExprKind::Part { base, reals } if matches!(base.kind, ExprKind::Local(0)) => {
            Some(Projection::Field(reals.clone()))
        }
        _ => None,
    }
}

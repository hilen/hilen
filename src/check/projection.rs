use std::ops::Range;

use super::Tables;
use crate::{
    library::element_lookup,
    typed::{Expr, ExprKind, Function, Statement, Type, heap::HeapOp},
};

#[derive(Clone, PartialEq, Eq)]
pub(super) enum Projection {
    Whole,
    Field(Range<usize>),
    Lookup(usize, Type, Box<Projection>),
}

impl Projection {
    pub(super) fn read(&self, base: Expr, ty: Type) -> Expr {
        match self {
            Self::Whole => base,
            Self::Lookup(function, collection, receiver) => Expr {
                kind: ExprKind::Call {
                    function: *function,
                    args: vec![receiver.read(base, *collection)],
                    changed: None,
                },
                ty,
            },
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
    if let ExprKind::Call {
        function: at,
        args,
        changed: None,
    } = &value.kind
        && let [receiver] = args.as_slice()
        && tables.signatures[*at]
            .import_c
            .as_deref()
            .is_some_and(element_lookup)
    {
        let base = projection(function, receiver)?;
        return Some(Projection::Lookup(*at, receiver.ty, Box::new(base)));
    }
    projection(function, value)
}

fn projection(function: &Function, value: &Expr) -> Option<Projection> {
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

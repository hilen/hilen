use std::collections::HashSet;

use super::Writer;
use crate::typed::{ExprKind, Program, Type};

#[derive(Clone, Copy, Default)]
pub(super) struct Signature {
    pub plain: bool,
    pub captured: bool,
}

pub(super) fn signatures(program: &Program) -> Vec<Signature> {
    let mut kinds = vec![Signature::default(); program.callables.len()];
    let mut shared = HashSet::new();
    for function in &program.functions {
        if function.ready || (program.main.is_none() && function.shared) {
            let params = &function.locals[..function.params];
            for ty in params.iter().chain([&function.result]) {
                boundary(program, *ty, &mut shared, &mut kinds);
            }
        }
        if let Some(captures) = &function.captures
            && let Type::Function(at) = function.locals[0]
        {
            if captures
                .iter()
                .any(|local| function.locals[*local] != Type::Unit)
            {
                kinds[at].captured = true;
            } else {
                kinds[at].plain = true;
            }
        }
    }
    kinds
}

// Separately compiled libraries cannot see their callers' captures.
fn boundary(program: &Program, ty: Type, seen: &mut HashSet<Type>, kinds: &mut [Signature]) {
    if !seen.insert(ty) {
        return;
    }
    let mut visit = |inner| boundary(program, inner, seen, kinds);
    match ty {
        Type::Function(at) => {
            let (params, result) = &program.callables[at];
            for param in params {
                visit(*param);
            }
            visit(*result);
            kinds[at].plain = true;
            kinds[at].captured = true;
        }
        Type::Struct(at) => {
            let item = &program.structs[at];
            for field in &item.fields {
                visit(field.ty);
            }
            for case in &item.cases {
                for inner in &case.data {
                    visit(*inner);
                }
            }
        }
        Type::Array(at) => visit(program.arrays[at]),
        Type::Dict(at) => {
            let (key, value) = program.dicts[at];
            visit(key);
            visit(value);
        }
        Type::Heap(at) | Type::Weak(at) => visit(program.heaps[at]),
        _ => {}
    }
}

impl Writer<'_> {
    pub(super) fn first_param(&self, at: usize) -> usize {
        usize::from(self.function_at(at).captures.is_some() && !self.has_copies(at))
    }

    pub(super) fn direct_target(&self, at: usize) -> Option<usize> {
        let wrapper = self.function_at(at);
        if self.first_param(at) == 0 || !wrapper.symbol.ends_with(".value") {
            return None;
        }
        let call = wrapper.body.as_ref()?.tail.as_ref()?;
        let ExprKind::Call { function, .. } = call.kind else {
            return None;
        };
        let target = self.function_at(function);
        (target.params + 1 == wrapper.params
            && target.import_c.is_none()
            && !target.changing
            && !target.struct_method
            && target
                .taking
                .iter()
                .all(|i| wrapper.taking.contains(&(i + 1)))
            && target.locals[..target.params] == wrapper.locals[1..wrapper.params]
            && (0..target.params).all(|i| self.is_view(function, i) == self.is_view(at, i + 1)))
        .then_some(function)
    }
}

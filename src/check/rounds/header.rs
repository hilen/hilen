use super::{RECEIVER, Scope};

pub(super) struct Source {
    pub parameters: usize,
    pub takes_self: bool,
    pub has_code: bool,
    pub on_use: bool,
    pub building_std: bool,
    pub same_unit: bool,
    pub standard: bool,
    pub ready_std: bool,
    pub specialized: bool,
}

#[derive(Debug, PartialEq)]
pub(super) struct Header {
    pub changed: Vec<usize>,
    pub mutates: Vec<usize>,
    pub taking: Vec<usize>,
    pub lent: Vec<usize>,
    pub ready: bool,
    pub shared: bool,
}

impl Source {
    pub(super) fn build(&self, scope: &Scope) -> Header {
        #[cfg(any(test, bootstrap))]
        let expected = self.reference(scope);
        #[cfg(bootstrap)]
        return expected;
        #[cfg(not(bootstrap))]
        {
            let header = native::build(self, scope);
            #[cfg(test)]
            assert_eq!(header, expected);
            header
        }
    }

    #[cfg(any(test, bootstrap))]
    fn reference(&self, scope: &Scope) -> Header {
        let here = if self.on_use {
            !self.building_std
        } else {
            self.same_unit || (self.standard && !self.ready_std)
        };
        let made = self.has_code && (here || self.specialized);
        Header {
            changed: scope.changed_params.iter().copied().filter(|at| *at < self.parameters).collect(),
            mutates: scope.param_locals.iter()
                .filter(|(local, at)| *at != RECEIVER && scope.changed_params.contains(local))
                .map(|(_, at)| *at).collect(),
            taking: scope.taking(self.parameters, self.takes_self),
            lent: scope.lent_locals(0..scope.locals.len()),
            ready: !made,
            shared: made && !self.specialized && !self.on_use,
        }
    }
}

#[cfg(not(bootstrap))]
mod native {
    use super::{Header, RECEIVER, Scope, Source};
    use crate::check::slots::Slots;
    use crate::check::body::Kind;

    #[repr(C)]
    struct Local {
        parameter: i64,
        receiver: bool,
        taken: bool,
        borrowed: bool,
        moves: bool,
    }

    #[repr(C)]
    struct TypedFunction {
        changed: Slots,
        mutates: Slots,
        taking: Slots,
        lent: Slots,
        ready: bool,
        shared: bool,
    }

    unsafe extern "C" {
        fn hilen_fn_compiler_typed_function(
            locals: Slots<Local>, changed: Slots, parameters: i64, takes_self: bool,
            has_code: bool, on_use: bool, building_std: bool, same_unit: bool,
            standard: bool, ready_std: bool, specialized: bool,
        ) -> TypedFunction;
        fn hl_typed_function_drop(function: &mut TypedFunction);
    }

    impl Drop for TypedFunction {
        fn drop(&mut self) {
            unsafe { hl_typed_function_drop(self) }
        }
    }

    pub(super) fn build(input: &Source, scope: &Scope) -> Header {
        let mut locals: Vec<_> = scope.locals.iter().map(|local| {
            let borrowed = matches!(local.kind, Kind::Element(_) | Kind::Lent(_));
            Local {
                parameter: -1,
                receiver: matches!(local.kind, Kind::SelfValue | Kind::NumberSelf),
                taken: matches!(local.kind, Kind::Taken),
                borrowed,
                moves: borrowed && scope.tables.moves(scope.now(local.ty)),
            }
        }).collect();
        for &(local, at) in &scope.param_locals {
            if at != RECEIVER { locals[local].parameter = at as i64; }
        }
        let changed: Vec<_> = scope.changed_params.iter().map(|&at| at as i64).collect();
        let result = unsafe {
            hilen_fn_compiler_typed_function(
                Slots::view(&locals), Slots::view(&changed), input.parameters as i64,
                input.takes_self, input.has_code, input.on_use, input.building_std,
                input.same_unit, input.standard, input.ready_std, input.specialized,
            )
        };
        Header {
            changed: result.changed.indices(),
            mutates: result.mutates.indices(),
            taking: result.taking.indices(),
            lent: result.lent.indices(),
            ready: result.ready,
            shared: result.shared,
        }
    }
}

#[cfg(all(test, not(bootstrap)))]
#[test]
fn checked_functions_keep_their_parameter_indices() {
    use crate::{ast::Program, check::{World, check}, error::Origin, lexer::lex, parser::parse};
    let text = r"Cell { value: I64 }
Cell {
    update(other: Cell) {
        value = other.value
        other.value = 3
    }
}
main {}
";
    let mut source = Program::default();
    parse(text, lex(text, Origin::Program).unwrap(), &mut source).unwrap();
    let program = check(&source, &World::PROGRAM).unwrap();
    let method = program.functions.iter().find(|f| f.method_of == Some(0)).unwrap();
    assert_eq!(method.params, 2);
    assert!(method.changing && method.shared && !method.ready);
    assert!(method.changed_params.contains(&1));
    assert!(method.taking.is_empty());
    assert!(program.main.is_some());
}

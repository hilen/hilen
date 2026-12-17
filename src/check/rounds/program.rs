use super::{Error, Function, Tables, Type};
use crate::check::Tests;

#[repr(C)]
struct Info {
    reflection: bool,
    known: bool,
    takes_arguments: bool,
    gives_value: bool,
    field: bool,
}

#[derive(Debug, PartialEq)]
pub(in crate::check) struct Plan {
    compile_only: Vec<usize>,
    closures: Vec<usize>,
    missing_value: Option<usize>,
    field_conflict: Option<usize>,
    pub entry: bool,
    pub tests: bool,
}

impl Plan {
    pub(in crate::check) fn add_closures(&self, values: Vec<Function>, functions: &mut Vec<Function>) {
        let mut selected = self.closures.iter().copied().peekable();
        for (index, function) in values.into_iter().enumerate() {
            if selected.next_if_eq(&index).is_some() {
                functions.push(function);
            }
        }
    }
}

impl Tables<'_> {
    pub(in crate::check) fn plan_program(
        &self, functions: &mut [Function], values: &[Function],
    ) -> Result<Plan, Error> {
        let info: Vec<_> = self.signatures.iter().map(|signature| Info {
            reflection: self.meta_in(signature.result).is_some(),
            known: signature.known.is_some(),
            takes_arguments: !signature.params.is_empty(),
            gives_value: !matches!(signature.result, Type::Unit | Type::Unknown),
            field: matches!(signature.owner, Some(Type::Struct(at))
                if self.structs[at].fields.iter().any(|field| field.name == signature.name)),
        }).collect();
        let symbols: Vec<_> = values.iter().map(|value| value.symbol.as_str()).collect();
        let plan = plan(&info, &symbols, self.world.program, self.world.tests == Tests::Run);
        if let Some(at) = plan.missing_value {
            let signature = &self.signatures[at];
            let meta = self.meta_in(signature.result).unwrap();
            return Err(Error::at(self.sources[at].pos, format!(
                "`{}` gives a `{}`, which exists only while the program is built, so its body has to give a value known then",
                signature.name, meta.name()
            )));
        }
        if let Some(at) = plan.field_conflict {
            let signature = &self.signatures[at];
            let Some(Type::Struct(owner)) = signature.owner else { unreachable!() };
            return Err(Error::at(self.sources[at].pos, format!(
                "`{}` has a field `{}`, a method that is called with no `()` cannot have its name",
                self.structs[owner].name, signature.name
            )));
        }
        for &at in &plan.compile_only {
            let function = &mut functions[at];
            function.body = None;
            function.ready = true;
            function.shared = false;
        }
        Ok(plan)
    }
}

fn plan(info: &[Info], symbols: &[&str], program: bool, testing: bool) -> Plan {
    #[cfg(any(test, bootstrap))]
    let expected = reference(info, symbols, program, testing);
    #[cfg(bootstrap)]
    return expected;
    #[cfg(not(bootstrap))]
    {
        let actual = native::plan(info, symbols, program, testing);
        #[cfg(test)]
        assert_eq!(actual, expected);
        actual
    }
}

#[cfg(any(test, bootstrap))]
fn reference(info: &[Info], symbols: &[&str], program: bool, testing: bool) -> Plan {
    let mut result = Plan {
        compile_only: Vec::new(), closures: Vec::new(), missing_value: None, field_conflict: None,
        entry: program && !testing, tests: testing,
    };
    for (at, item) in info.iter().enumerate() {
        if item.reflection && !item.known {
            result.missing_value = Some(at);
            return result;
        }
        if item.reflection { result.compile_only.push(at); }
        if item.field && !item.takes_arguments && item.gives_value {
            result.field_conflict.get_or_insert(at);
        }
    }
    let mut seen = std::collections::HashSet::new();
    for (at, symbol) in symbols.iter().enumerate() {
        if seen.insert(symbol) { result.closures.push(at); }
    }
    result
}

#[cfg(not(bootstrap))]
mod native {
    use super::{Info, Plan};
    use crate::check::slots::Slots;

    #[repr(C)]
    struct ProgramPlan {
        compile_only: Slots,
        closures: Slots,
        missing_value: i64,
        field_conflict: i64,
        entry: bool,
        tests: bool,
    }

    unsafe extern "C" {
        fn hilen_fn_compiler_program_plan(
            info: Slots<Info>, symbols: Slots<Slots<u8>>, program: bool, testing: bool,
        ) -> ProgramPlan;
        fn hl_program_plan_drop(plan: &mut ProgramPlan);
    }

    impl Drop for ProgramPlan {
        fn drop(&mut self) {
            unsafe { hl_program_plan_drop(self) }
        }
    }

    pub(super) fn plan(info: &[Info], symbols: &[&str], program: bool, testing: bool) -> Plan {
        let names: Vec<_> = symbols.iter().map(|name| Slots::view(name.as_bytes())).collect();
        let raw = unsafe {
            hilen_fn_compiler_program_plan(Slots::view(info), Slots::view(&names), program, testing)
        };
        Plan {
            compile_only: raw.compile_only.indices(),
            closures: raw.closures.indices(),
            missing_value: usize::try_from(raw.missing_value).ok(),
            field_conflict: usize::try_from(raw.field_conflict).ok(),
            entry: raw.entry,
            tests: raw.tests,
        }
    }
}

#[cfg(all(test, not(bootstrap)))]
#[test]
fn program_order_and_error_priority_match() {
    let mut info = Vec::new();
    for bits in 0..32 {
        info.push(Info {
            reflection: bits & 1 != 0, known: bits & 2 != 0,
            takes_arguments: bits & 4 != 0, gives_value: bits & 8 != 0, field: bits & 16 != 0,
        });
    }
    for start in 0..=info.len() {
        for end in start..=info.len() {
            plan(&info[start..end], &["first", "second", "first", "third"], start % 2 == 0, end % 2 == 0);
        }
    }
}

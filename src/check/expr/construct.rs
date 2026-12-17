use super::{Error, Expr, ExprKind, FieldInit, Pos, Scope, Type, live};
use crate::check::Tables;

#[derive(Debug, PartialEq)]
pub(super) struct Plan {
    fields: Vec<usize>,
    pub defaults: Vec<usize>,
    missing: Option<usize>,
    duplicate: bool,
}

impl Plan {
    pub(super) fn new(
        names: &[&str], defaults: &[Option<usize>], supplied: &[&str], generic: bool,
    ) -> Self {
        assert_eq!(names.len(), defaults.len());
        #[cfg(any(test, bootstrap))]
        let expected = Self::reference(names, defaults, supplied, generic);
        #[cfg(bootstrap)]
        return expected;
        #[cfg(not(bootstrap))]
        {
            let plan = native::plan(names, defaults, supplied, generic);
            #[cfg(test)]
            assert_eq!(plan, expected);
            plan
        }
    }

    pub(super) fn field(&self, at: usize, init: &FieldInit, name: &str) -> Result<usize, Error> {
        self.fields.get(at).copied().ok_or_else(|| {
            let problem = if self.duplicate {
                format!("field `{}` is given twice", init.name)
            } else {
                format!("`{name}` has no field `{}`", init.name)
            };
            Error::at(init.pos, problem)
        })
    }

    pub(super) fn finish(&self, names: &[&str], name: &str, pos: Pos) -> Result<(), Error> {
        if let Some(at) = self.missing {
            return Err(Error::at(pos, format!("missing field `{}` of `{name}`", names[at])));
        }
        Ok(())
    }

    #[cfg(any(test, bootstrap))]
    fn reference(names: &[&str], defaults: &[Option<usize>], supplied: &[&str], generic: bool) -> Self {
        let mut plan = Plan { fields: Vec::new(), defaults: Vec::new(), missing: None, duplicate: false };
        let mut given = vec![false; names.len()];
        for name in supplied {
            let Some(at) = names.iter().position(|field| field == name) else { return plan };
            if given[at] {
                plan.duplicate = true;
                return plan;
            }
            given[at] = true;
            plan.fields.push(at);
        }
        for (index, present) in given.into_iter().enumerate() {
            if present { continue; }
            if defaults[index].is_some() {
                plan.defaults.push(index);
            } else {
                plan.missing.get_or_insert(index);
                if !generic { break; }
            }
        }
        plan
    }
}

pub(in crate::check) fn member_index<'a>(
    names: impl Iterator<Item = &'a str> + Clone, name: &str,
) -> Option<usize> {
    #[cfg(any(test, bootstrap))]
    let expected = names.clone().position(|field| field == name);
    #[cfg(bootstrap)]
    return expected;
    #[cfg(not(bootstrap))]
    {
        let found = native::index(names, name);
        #[cfg(test)]
        assert_eq!(found, expected);
        found
    }
}

impl Tables<'_> {
    pub(in crate::check) fn field_index(&self, owner: usize, name: &str) -> Option<usize> {
        member_index(self.structs[owner].fields.iter().map(|field| field.name.as_str()), name)
    }
}

impl Scope<'_> {
    pub(in crate::check) fn structure(&self, owner: usize, values: Vec<(usize, Expr)>) -> Expr {
        let item = &self.tables.structs[owner];
        let widths: Vec<_> = item.fields.iter().map(|field| self.size(field.ty)).collect();
        let indices: Vec<_> = values.iter().map(|(index, _)| *index).collect();
        let offsets = parts(&widths, &indices, item.live);
        assert_eq!(offsets.len(), values.len() + usize::from(item.live));
        let expressions = values.into_iter().map(|(_, expr)| expr).chain(item.live.then(live));
        Expr {
            kind: ExprKind::Literal(offsets.into_iter().zip(expressions).collect()),
            ty: Type::Struct(owner),
        }
    }
}

fn parts(widths: &[usize], fields: &[usize], live: bool) -> Vec<usize> {
    #[cfg(any(test, bootstrap))]
    let expected: Vec<usize> = fields.iter().copied().chain(live.then_some(widths.len()))
        .map(|index| widths[..index].iter().sum()).collect();
    #[cfg(bootstrap)]
    return expected;
    #[cfg(not(bootstrap))]
    {
        let offsets = native::parts(widths, fields, live);
        #[cfg(test)]
        assert_eq!(offsets, expected);
        offsets
    }
}

#[cfg(not(bootstrap))]
mod native {
    use super::Plan;
    use crate::check::slots::Slots;

    #[repr(C)]
    struct LiteralPlan {
        fields: Slots,
        defaults: Slots,
        missing: i64,
        duplicate: bool,
    }

    unsafe extern "C" {
        fn hl_field_index(names: Slots<Slots<u8>>, name: *const u8, length: usize) -> i64;
        fn hilen_fn_compiler_literal_plan(
            names: Slots<Slots<u8>>, defaults: Slots, supplied: Slots<Slots<u8>>, generic: bool,
        ) -> LiteralPlan;
        fn hl_literal_plan_drop(plan: &mut LiteralPlan);
        fn hilen_fn_compiler_literal_parts(widths: Slots, fields: Slots, live: bool) -> Slots;
        fn hl_literal_parts_drop(parts: Slots);
    }

    impl Drop for LiteralPlan {
        fn drop(&mut self) {
            unsafe { hl_literal_plan_drop(self) }
        }
    }

    fn texts<'a>(names: impl Iterator<Item = &'a str>) -> Vec<Slots<u8>> {
        names.map(|name| Slots::view(name.as_bytes())).collect()
    }

    pub(super) fn index<'a>(fields: impl Iterator<Item = &'a str>, name: &str) -> Option<usize> {
        let names = texts(fields);
        let at = unsafe { hl_field_index(Slots::view(&names), name.as_ptr(), name.len()) };
        usize::try_from(at).ok()
    }

    pub(super) fn plan(
        names: &[&str], defaults: &[Option<usize>], supplied: &[&str], generic: bool,
    ) -> Plan {
        let names = texts(names.iter().copied());
        let supplied = texts(supplied.iter().copied());
        let defaults: Vec<_> = defaults.iter().map(|index| index.map_or(-1, |at| at as i64)).collect();
        let result = unsafe {
            hilen_fn_compiler_literal_plan(
                Slots::view(&names), Slots::view(&defaults), Slots::view(&supplied), generic,
            )
        };
        Plan {
            fields: result.fields.indices(),
            defaults: result.defaults.indices(),
            missing: usize::try_from(result.missing).ok(),
            duplicate: result.duplicate,
        }
    }

    pub(super) fn parts(widths: &[usize], fields: &[usize], live: bool) -> Vec<usize> {
        let widths: Vec<_> = widths.iter().map(|&n| n as i64).collect();
        let fields: Vec<_> = fields.iter().map(|&n| n as i64).collect();
        let offsets = unsafe {
            hilen_fn_compiler_literal_parts(Slots::view(&widths), Slots::view(&fields), live)
        };
        let indices = offsets.indices();
        unsafe { hl_literal_parts_drop(offsets) }
        indices
    }
}

#[cfg(all(test, not(bootstrap)))]
mod tests {
    use super::{Plan, native, parts};

    #[test]
    fn literal_plans_match_for_reordered_missing_and_duplicate_fields() {
        let names = ["left", "right", "value"];
        for (index, name) in names.iter().enumerate() {
            assert_eq!(native::index(names.into_iter(), name), Some(index));
        }
        assert_eq!(native::index(names.into_iter(), "absent"), None);
        for mask in 0..8 {
            let defaults = std::array::from_fn::<_, 3, _>(|at| (mask & (1 << at) != 0).then_some(at));
            for generic in [true, false] {
                for a in ["left", "right", "value", "absent"] {
                    for b in ["left", "right", "value", "absent"] {
                        let given = [a, b, "left"];
                        for count in 0..=given.len() {
                            Plan::new(&names, &defaults, &given[..count], generic);
                        }
                    }
                }
            }
        }
        Plan::new(&[], &[], &[], false);
    }

    #[test]
    fn literal_parts_keep_source_order_and_the_live_mark() {
        assert!(parts(&[], &[], false).is_empty());
        assert_eq!(parts(&[], &[], true), [0]);
        assert_eq!(parts(&[3, 0, 2, 1], &[3, 0, 2, 1], true), [5, 0, 3, 3, 6]);
        assert_eq!(parts(&[3, 1, 2], &[2, 1], false), [4, 3]);
    }
}

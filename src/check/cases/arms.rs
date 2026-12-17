use crate::{ast::Arm, error::{Error, Pos}};

#[repr(C)]
#[derive(Debug, PartialEq)]
struct Plan {
    after_rest: i64,
    duplicate: i64,
    missing: i64,
    chosen: i64,
}

#[cfg(not(bootstrap))]
unsafe extern "C" {
    fn hl_plan_arms(count: i64, arms: *const i64, length: usize, target: i64) -> Plan;
}

fn plan(count: usize, arms: &[i64], target: i64) -> Plan {
    #[cfg(bootstrap)]
    return reference(count, arms, target);
    #[cfg(not(bootstrap))]
    {
        let found = unsafe { hl_plan_arms(count as i64, arms.as_ptr(), arms.len(), target) };
        #[cfg(test)]
        assert_eq!(found, reference(count, arms, target));
        found
    }
}

#[cfg(any(test, bootstrap))]
fn reference(count: usize, arms: &[i64], target: i64) -> Plan {
    let mut result = Plan { after_rest: -1, duplicate: -1, missing: -1, chosen: -1 };
    let mut seen = vec![false; count];
    for (at, &index) in arms.iter().enumerate() {
        if index == -1 {
            if result.chosen < 0 { result.chosen = at as i64; }
            if at + 1 < arms.len() { result.after_rest = (at + 1) as i64; }
            return result;
        }
        let Some(slot) = seen.get_mut(index as usize) else { continue };
        if *slot {
            result.duplicate = at as i64;
            return result;
        }
        *slot = true;
        if index == target { result.chosen = at as i64; }
    }
    result.missing = seen.iter().position(|v| !v).map_or(-1, |i| i as i64);
    result
}

pub(in crate::check) struct Arms {
    indices: Vec<i64>,
    plan: Plan,
}

impl Arms {
    pub(in crate::check) fn new(
        arms: &[Arm], count: usize, lookup: impl Fn(&str) -> Option<usize>, target: Option<usize>,
    ) -> Self {
        // Keep unknown names distinct from the wildcard so owner errors still come first.
        let indices: Vec<_> = arms.iter().map(|arm| {
            arm.case.as_deref().map_or(-1, |name| lookup(name).map_or(-2, |at| at as i64))
        }).collect();
        let plan = plan(count, &indices, target.map_or(-1, |at| at as i64));
        Self { indices, plan }
    }

    pub(in crate::check) fn start(&self, at: usize, pos: Pos) -> Result<(), Error> {
        if self.plan.after_rest == at as i64 {
            return Err(Error::at(pos, "`_` stands for every case that is left, so no arm stands behind it"));
        }
        Ok(())
    }

    pub(in crate::check) fn named(
        &self, at: usize, name: &str, pos: Pos, owner: impl FnOnce() -> String,
    ) -> Result<usize, Error> {
        if self.plan.duplicate == at as i64 {
            return Err(Error::at(pos, format!("`{name}` has an arm already")));
        }
        usize::try_from(self.indices[at]).map_err(|_| {
            Error::at(pos, format!("`{}` has no case `{name}`", owner()))
        })
    }

    pub(in crate::check) fn finish<'a>(&self, open: Pos, name: impl FnOnce(usize) -> &'a str) -> Result<(), Error> {
        if let Ok(at) = usize::try_from(self.plan.missing) {
            return Err(Error::at(open, format!(
                "this match has no arm for `{}`, add one, or `_` for every case that is left", name(at)
            )));
        }
        Ok(())
    }

    pub(in crate::check) fn chosen<'a>(&self, arms: &'a [Arm]) -> Option<&'a Arm> {
        arms.get(self.plan.chosen as usize)
    }
}

#[cfg(all(test, not(bootstrap)))]
#[test]
fn match_arms_preserve_order_and_coverage() {
    for a in -2..3 {
        for b in -2..3 {
            for c in -2..3 {
                for target in -1..3 {
                    plan(3, &[a, b, c], target);
                }
            }
        }
    }
}

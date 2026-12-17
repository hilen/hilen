pub(super) struct Observation<'a> {
    pub takes: &'a [usize],
    pub took: &'a [usize],
    pub mutates: &'a [usize],
    pub changed: &'a [usize],
    pub asynchronous: bool,
    pub unknown: bool,
    pub gives: bool,
    pub changing: bool,
    pub changes: bool,
    pub projection_differs: bool,
    pub known_differs: bool,
}

#[derive(Debug, PartialEq)]
pub(super) struct Update {
    pub takes: Vec<usize>,
    pub mutates: Vec<usize>,
    pub result: bool,
    pub receiver: bool,
    pub changed: bool,
}

impl Observation<'_> {
    pub(super) fn merge(&self) -> Update {
        #[cfg(bootstrap)]
        return self.reference();
        #[cfg(not(bootstrap))]
        {
            let update = native::merge(self);
            #[cfg(test)]
            assert_eq!(update, self.reference());
            update
        }
    }

    #[cfg(any(test, bootstrap))]
    fn reference(&self) -> Update {
        let mut takes = self.takes.to_vec();
        for at in self.took {
            if !takes.contains(at) { takes.push(*at); }
        }
        let mutates = if self.asynchronous {
            self.mutates.to_vec()
        } else {
            self.changed.iter().copied().filter(|at| !takes.contains(at)).collect()
        };
        let result = self.unknown && self.gives;
        let receiver = !self.changing && self.changes;
        let changed = self.projection_differs || self.known_differs || result || receiver
            || takes != self.takes || mutates != self.mutates;
        Update { takes, mutates, result, receiver, changed }
    }
}

#[cfg(not(bootstrap))]
mod native {
    use super::{Observation, Update};

    use crate::check::slots::Slots;

    #[repr(C)]
    struct BodyUpdate {
        takes: Slots,
        mutates: Slots,
        result: bool,
        receiver: bool,
        changed: bool,
    }

    unsafe extern "C" {
        fn hilen_fn_compiler_merge_body(
            takes: Slots, took: Slots, mutates: Slots, changed: Slots, asynchronous: bool,
            unknown: bool, gives: bool, changing: bool, changes: bool,
            projection_differs: bool, known_differs: bool,
        ) -> BodyUpdate;
        fn hl_body_update_drop(update: &mut BodyUpdate);
    }

    impl Drop for BodyUpdate {
        fn drop(&mut self) {
            unsafe { hl_body_update_drop(self) }
        }
    }

    pub(super) fn merge(input: &Observation) -> Update {
        let slots = [input.takes, input.took, input.mutates, input.changed]
            .map(|values| values.iter().map(|&at| at as i64).collect::<Vec<_>>());
        let [takes, took, mutates, changed] = slots.each_ref().map(|values| Slots::view(values));
        let next = unsafe {
            hilen_fn_compiler_merge_body(
                takes, took, mutates, changed, input.asynchronous, input.unknown, input.gives,
                input.changing, input.changes, input.projection_differs, input.known_differs,
            )
        };
        Update {
            takes: next.takes.indices(),
            mutates: next.mutates.indices(),
            result: next.result,
            receiver: next.receiver,
            changed: next.changed,
        }
    }
}

#[cfg(all(test, not(bootstrap)))]
#[test]
fn body_updates_match_through_repeated_passes() {
    for bits in 0_u16..128 {
        for took in [&[][..], &[usize::MAX, 2, 2], &[0, 1]] {
            let mut input = Observation {
                takes: &[0], took, mutates: &[1, 2], changed: &[2, 0, 1],
                asynchronous: bits & 1 != 0, unknown: bits & 2 != 0, gives: bits & 4 != 0,
                changing: bits & 8 != 0, changes: bits & 16 != 0,
                projection_differs: bits & 32 != 0, known_differs: bits & 64 != 0,
            };
            let first = input.merge();
            input.takes = &first.takes;
            input.mutates = &first.mutates;
            input.unknown &= !first.result;
            input.changing |= first.receiver;
            input.projection_differs = false;
            input.known_differs = false;
            assert!(!input.merge().changed);
        }
    }
}

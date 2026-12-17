use super::Type;
use crate::number::native::Spec;

#[repr(C)]
pub(super) struct Slots {
    data: *mut u8,
    count: i64,
    capacity: i64,
}

#[repr(C)]
struct Slot {
    parent: i64,
    dotted: bool,
    spec: Spec,
}

unsafe extern "C" {
    fn hilen_fn_compiler_default_number(dotted: bool) -> Spec;
    fn hilen_static_compiler_NumberInference_new() -> Slots;
    fn hl_numbers_drop(slots: &mut Slots);
    fn hilen_fn_compiler_compiler_NumberInference_fresh(slots: &mut Slots, dotted: bool) -> i64;
    fn hilen_fn_compiler_compiler_NumberInference_resolve(slots: &Slots, number: i64) -> Slot;
    fn hilen_fn_compiler_compiler_NumberInference_settle(slots: &mut Slots, number: i64, spec: Spec);
    fn hilen_fn_compiler_compiler_NumberInference_join(slots: &mut Slots, one: i64, other: i64);
    fn hilen_fn_compiler_compiler_NumberInference_pin(slots: &mut Slots, number: i64) -> Spec;
}

pub(super) fn alone(dotted: bool) -> Type {
    unsafe { hilen_fn_compiler_default_number(dotted) }.ty().unwrap()
}

impl Default for Slots {
    fn default() -> Self {
        unsafe { hilen_static_compiler_NumberInference_new() }
    }
}

impl Drop for Slots {
    fn drop(&mut self) {
        unsafe { hl_numbers_drop(self) }
    }
}

impl Slots {
    pub(super) fn free(&mut self, dotted: bool) -> u32 {
        let index = unsafe { hilen_fn_compiler_compiler_NumberInference_fresh(self, dotted) };
        u32::try_from(index).expect("too many open numeric types")
    }

    pub(super) fn resolve(&self, number: u32) -> (Type, bool) {
        let slot = unsafe { hilen_fn_compiler_compiler_NumberInference_resolve(self, number.into()) };
        match slot.spec.ty() {
            Some(ty) => (ty, false),
            None => (Type::Open(slot.parent as u32), slot.dotted),
        }
    }

    pub(super) fn settle(&mut self, number: u32, ty: Type) {
        let spec = Spec::of(ty).expect("only a number settles an open number");
        unsafe { hilen_fn_compiler_compiler_NumberInference_settle(self, number.into(), spec) }
    }

    pub(super) fn join(&mut self, one: u32, other: u32) {
        unsafe { hilen_fn_compiler_compiler_NumberInference_join(self, one.into(), other.into()) }
    }

    pub(super) fn pin(&mut self, number: u32) -> Type {
        unsafe { hilen_fn_compiler_compiler_NumberInference_pin(self, number.into()) }.ty().unwrap()
    }
}

#[cfg(test)]
mod tests {
    use super::{Slots, alone};
    use crate::{check::numbers::reference, number::all};

    #[test]
    fn inference_matches_for_joined_literals_and_conflicting_hints() {
        for dotted in [false, true] {
            assert!(alone(dotted) == reference::alone(dotted));
            for first in all() {
                for second in all() {
                    let mut active = Slots::default();
                    let mut rust = reference::Slots::default();
                    for flag in [false, dotted, true, false, false] {
                        assert_eq!(active.free(flag), rust.free(flag));
                    }
                    active.join(0, 1);
                    rust.join(0, 1);
                    active.settle(0, first);
                    rust.settle(0, first);
                    active.join(2, 0);
                    rust.join(2, 0);
                    active.settle(1, second);
                    rust.settle(1, second);
                    active.join(3, 2);
                    rust.join(3, 2);
                    for i in 0..5 {
                        assert!(active.resolve(i) == rust.resolve(i), "slot {i}");
                        assert!(active.pin(i) == rust.pin(i), "slot {i}");
                        assert!(active.resolve(i) == rust.resolve(i), "slot {i}");
                    }
                }
            }
        }
    }
}

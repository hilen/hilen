use super::{Type, Whole};

#[repr(C)]
#[derive(Clone, Copy)]
pub(crate) struct Spec {
    bits: i64,
    signed: bool,
    real: bool,
}

impl Spec {
    pub(crate) fn of(ty: Type) -> Option<Self> {
        let (bits, signed, real) = match ty {
            Type::Real => (64, true, true),
            Type::Float32 => (32, true, true),
            Type::Whole(Whole { bits, signed }) => (bits, signed, false),
            _ => return None,
        };
        Some(Self { bits: i64::from(bits), signed, real })
    }

    pub(crate) fn ty(self) -> Option<Type> {
        match (self.bits, self.real) {
            (0, _) => None,
            (64, true) => Some(Type::Real),
            (32, true) => Some(Type::Float32),
            (bits, false) => Some(Type::Whole(Whole { bits: bits as u8, signed: self.signed })),
            _ => unreachable!("invalid floating point type"),
        }
    }
}

unsafe extern "C" {
    fn hilen_fn_compiler_number_fits(from: Spec, to: Spec) -> bool;
    fn hilen_fn_compiler_common_number(one: Spec, other: Spec) -> Spec;
    fn hl_literal_fits(target: Spec, high: u64, low: u64, negative: bool) -> bool;
}

pub(super) fn fits(from: Type, to: Type) -> bool {
    match (Spec::of(from), Spec::of(to)) {
        (Some(a), Some(b)) => unsafe { hilen_fn_compiler_number_fits(a, b) },
        _ => from == to,
    }
}

pub(super) fn common(one: Type, other: Type) -> Option<Type> {
    match (Spec::of(one), Spec::of(other)) {
        (Some(a), Some(b)) => unsafe { hilen_fn_compiler_common_number(a, b) }.ty(),
        _ => (one == other).then_some(one),
    }
}

pub(super) fn bits_of(whole: Whole, size: u128, negative: bool) -> Option<u128> {
    let target = Spec::of(Type::Whole(whole)).unwrap();
    let fits = unsafe { hl_literal_fits(target, (size >> 64) as u64, size as u64, negative) };
    fits.then(|| if negative { size.wrapping_neg() } else { size })
}

#[cfg(test)]
mod tests {
    use super::{Type, bits_of, common, fits};
    use crate::number::{all, name_of, reference_fits};

    #[test]
    fn every_numeric_pair_and_integer_boundary_matches() {
        for from in all() {
            for to in all() {
                let expected = reference_fits(from, to);
                let pair = (name_of(from).unwrap(), name_of(to).unwrap());
                assert_eq!(fits(from, to), expected, "{pair:?}");
                let both = if expected {
                    Some(to)
                } else {
                    reference_fits(to, from).then_some(from)
                };
                assert!(common(from, to) == both, "{pair:?}");
            }
            if let Type::Whole(whole) = from {
                let max = whole.most();
                for size in [0, 1, max - 1, max, max.saturating_add(1), max.saturating_add(2), u128::MAX] {
                    for negative in [true, false] {
                        assert_eq!(bits_of(whole, size, negative), whole.reference_bits(size, negative),
                            "{whole:?}, magnitude {size}, negative {negative}");
                    }
                }
            }
        }
    }
}

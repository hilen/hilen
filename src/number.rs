//! The number types: the reals `F64` and `F32`, and the whole numbers, each
//! with a count of bits, with a sign or without one.

use crate::typed::Type;

#[cfg(not(bootstrap))]
pub(crate) mod native;

/// A whole number type, like `U8` or `I64`.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub struct Whole {
    pub bits: u8,
    pub signed: bool,
}

/// How many bits a whole number type can have.
const SIZES: [u8; 5] = [8, 16, 32, 64, 128];

impl Whole {
    /// The type of a whole number that nothing gives another type.
    pub const I64: Self = Self {
        bits: 64,
        signed: true,
    };
    pub const U64: Self = Self {
        bits: 64,
        signed: false,
    };

    /// The smallest value of the type.
    pub fn least(self) -> i128 {
        match (self.signed, self.bits) {
            (false, _) => 0,
            (true, 128) => i128::MIN,
            (true, bits) => -(1_i128 << (bits - 1)),
        }
    }

    /// The biggest value of the type.
    pub fn most(self) -> u128 {
        let bits = if self.signed {
            self.bits - 1
        } else {
            self.bits
        };
        if bits == 128 {
            u128::MAX
        } else {
            (1_u128 << bits) - 1
        }
    }

    /// A value of the type takes 2 parts of 64 bits.
    pub fn wide(self) -> bool {
        self.bits == 128
    }

    /// The type as a part of a C name, like `int64` or `uint8`.
    pub fn c_word(self) -> String {
        let sign = if self.signed { "" } else { "u" };
        format!("{sign}int{}", self.bits)
    }

    pub fn name(self) -> String {
        match (self.signed, self.bits) {
            (true, bits) => format!("I{bits}"),
            (false, bits) => format!("U{bits}"),
        }
    }

    /// The bits of a value of the type, when it has the value: `-1` of an
    /// `I8` is 8 bits that are all 1. `negative` says the value is below 0
    /// by `size`.
    #[cfg(not(bootstrap))]
    pub fn bits_of(self, size: u128, negative: bool) -> Option<u128> {
        native::bits_of(self, size, negative)
    }

    #[cfg(bootstrap)]
    pub fn bits_of(self, size: u128, negative: bool) -> Option<u128> {
        self.reference_bits(size, negative)
    }

    #[cfg(any(bootstrap, test))]
    fn reference_bits(self, size: u128, negative: bool) -> Option<u128> {
        if !negative || size == 0 {
            return (size <= self.most()).then_some(size);
        }
        // The smallest value is 1 further from 0 than the biggest one.
        let fits = self.signed && size <= self.most() + 1;
        fits.then(|| size.wrapping_neg())
    }
}

pub fn named(name: &str) -> Option<Type> {
    let whole = |signed: bool, bits: &str| {
        let bits: u8 = bits.parse().ok()?;
        SIZES
            .contains(&bits)
            .then_some(Type::Whole(Whole { bits, signed }))
    };
    match name {
        "F64" => Some(Type::Real),
        "F32" => Some(Type::Float32),
        _ => match name.split_at_checked(1) {
            Some(("I", bits)) => whole(true, bits),
            Some(("U", bits)) => whole(false, bits),
            _ => None,
        },
    }
}

/// The name of a number type, None for any other type.
/// A number type or `Bool` as a part of a C name, the way C names it,
/// like `double`, `int64` or `uint8`.
pub fn c_word_of(ty: Type) -> Option<String> {
    match ty {
        Type::Real => Some("double".to_string()),
        Type::Float32 => Some("float".to_string()),
        Type::Whole(whole) => Some(whole.c_word()),
        Type::Bool => Some("bool".to_string()),
        _ => None,
    }
}

pub fn name_of(ty: Type) -> Option<String> {
    match ty {
        Type::Real => Some("F64".to_string()),
        Type::Float32 => Some("F32".to_string()),
        Type::Whole(whole) => Some(whole.name()),
        _ => None,
    }
}

/// Every number type, the 2 a number gets with nothing said first.
pub fn all() -> Vec<Type> {
    let mut found = vec![Type::Whole(Whole::I64), Type::Real, Type::Float32];
    for signed in [true, false] {
        for bits in SIZES {
            let ty = Type::Whole(Whole { bits, signed });
            if !found.contains(&ty) {
                found.push(ty);
            }
        }
    }
    found
}

/// Every value of the type `from` is a value of the type `to` too, with
/// nothing lost. A 64 bit real holds every whole number of 32 bits, and a
/// 32 bit real every one of 16 bits.
pub fn fits(from: Type, to: Type) -> bool {
    #[cfg(bootstrap)]
    return reference_fits(from, to);
    #[cfg(not(bootstrap))]
    native::fits(from, to)
}

#[cfg(any(test, bootstrap))]
fn reference_fits(from: Type, to: Type) -> bool {
    match (from, to) {
        _ if from == to => true,
        (Type::Whole(from), Type::Whole(to)) => match (from.signed, to.signed) {
            (true, true) | (false, false) => from.bits <= to.bits,
            (false, true) => from.bits < to.bits,
            (true, false) => false,
        },
        (Type::Whole(from), Type::Real) => from.bits <= 32,
        (Type::Whole(from), Type::Float32) => from.bits <= 16,
        (Type::Float32, Type::Real) => true,
        _ => false,
    }
}

/// The type an operator between a value of `one` and a value of `other` works
/// in: the one of the 2 that holds every value of both. None when neither
/// does, like for an `I64` and an `F64`.
#[cfg(not(bootstrap))]
pub fn common(one: Type, other: Type) -> Option<Type> {
    native::common(one, other)
}

#[cfg(bootstrap)]
pub fn common(one: Type, other: Type) -> Option<Type> {
    if fits(one, other) {
        Some(other)
    } else if fits(other, one) {
        Some(one)
    } else {
        None
    }
}

/// A type name as a message names a value of it, like ``an `F64` `` or
/// ``a `U8` ``.
pub fn a(name: &str) -> String {
    let an = name
        .chars()
        .next()
        .is_some_and(|first| "AEFHILMNORSX".contains(first));
    format!("{} `{name}`", if an { "an" } else { "a" })
}

#[cfg(test)]
mod tests {
    use super::*;

    fn whole(bits: u8, signed: bool) -> Type {
        Type::Whole(Whole { bits, signed })
    }

    #[test]
    fn a_name_means_its_number_type() {
        assert!(named("F64") == Some(Type::Real));
        assert!(named("F32") == Some(Type::Float32));
        assert!(named("I64") == Some(whole(64, true)));
        assert!(named("U64") == Some(whole(64, false)));
        assert!(named("U8") == Some(whole(8, false)));
        assert!(named("I128") == Some(whole(128, true)));
        assert!(named("U15").is_none());
        assert!(named("I").is_none());
        assert!(named("Point").is_none());
        assert_eq!(name_of(Type::Real).unwrap(), "F64");
        assert_eq!(name_of(whole(64, false)).unwrap(), "U64");
        assert_eq!(name_of(whole(64, true)).unwrap(), "I64");
        assert_eq!(name_of(whole(16, false)).unwrap(), "U16");
    }

    #[test]
    fn a_whole_type_has_its_ends() {
        let byte = Whole {
            bits: 8,
            signed: false,
        };
        assert_eq!((byte.least(), byte.most()), (0, 255));
        let small = Whole {
            bits: 8,
            signed: true,
        };
        assert_eq!((small.least(), small.most()), (-128, 127));
        assert_eq!(small.bits_of(128, true), Some(128_u128.wrapping_neg()));
        assert_eq!(small.bits_of(129, true), None);
        assert_eq!(small.bits_of(128, false), None);
        assert_eq!(byte.bits_of(1, true), None);
        assert_eq!(byte.bits_of(0, true), Some(0));
        let widest = Whole {
            bits: 128,
            signed: true,
        };
        assert_eq!(widest.least(), i128::MIN);
        assert_eq!(widest.most(), i128::MAX.cast_unsigned());
    }

    #[test]
    fn a_type_fits_another_when_nothing_is_lost() {
        assert!(fits(whole(8, false), whole(32, false)));
        assert!(fits(whole(8, false), whole(16, true)));
        assert!(!fits(whole(8, false), whole(8, true)));
        assert!(!fits(whole(8, true), whole(64, false)));
        assert!(fits(whole(32, true), Type::Real));
        assert!(!fits(whole(64, true), Type::Real));
        assert!(fits(whole(16, false), Type::Float32));
        assert!(!fits(whole(32, false), Type::Float32));
        assert!(fits(Type::Float32, Type::Real));
        assert!(!fits(Type::Real, Type::Float32));
        assert!(common(whole(8, false), whole(32, false)) == Some(whole(32, false)));
        assert!(common(whole(64, true), Type::Real).is_none());
        assert!(common(whole(64, false), whole(64, true)).is_none());
    }

    #[test]
    fn a_message_names_a_type_with_its_article() {
        assert_eq!(a("F64"), "an `F64`");
        assert_eq!(a("I64"), "an `I64`");
        assert_eq!(a("U8"), "a `U8`");
        assert_eq!(a("I8"), "an `I8`");
        assert_eq!(a("U64"), "a `U64`");
    }
}

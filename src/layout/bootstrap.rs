use std::ops::Range;

use super::Cases;
use crate::{
    ast::OPTION,
    error::Unit,
    typed::{Case, Struct, Type},
};

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
struct Spare {
    part: usize,
    value: u64,
    count: u64,
}

/// How many parts a value of a type has, and the values one of them never
/// holds.
struct Parts {
    count: usize,
    spare: Option<Spare>,
}

fn plain(count: usize) -> Parts {
    Parts { count, spare: None }
}

/// A text, a list, a function value, a heap or a handle: `count` parts,
/// the first an address that is never 0 while a program holds it.
fn owner(count: usize) -> Parts {
    Parts {
        count,
        spare: Some(Spare {
            part: 0,
            value: 0,
            count: 1,
        }),
    }
}

fn parts(structs: &[Struct], ty: Type) -> Parts {
    match ty {
        Type::Real | Type::Float32 => plain(1),
        Type::Whole(whole) => plain(if matches!(whole.bits, 8 | 16 | 32 | 64) {
            1
        } else {
            2
        }),
        Type::Bool => Parts {
            count: 1,
            spare: Some(Spare {
                part: 0,
                value: 2,
                count: 254,
            }),
        },
        // The address of the block, the count and the capacity.
        Type::Text | Type::Array(_) | Type::Dict(_) => owner(3),
        // The table and the address of the copies.
        Type::Function(_) => owner(2),
        Type::Heap(_) | Type::Handle(_) => owner(1),
        // An empty `Weak` is the address 0.
        Type::Weak(_) => plain(1),
        Type::Struct(index) => {
            let item = &structs[index];
            if item.cases.is_empty() {
                let fields: usize = item
                    .fields
                    .iter()
                    .map(|field| count(structs, field.ty))
                    .sum();
                return plain(fields + usize::from(item.live));
            }
            if let Some(inner) = spared(structs, item) {
                let mut inner = parts(structs, inner);
                inner.spare = inner.spare.and_then(|spare| {
                    (spare.count > 1).then_some(Spare {
                        value: spare.value + 1,
                        count: spare.count - 1,
                        ..spare
                    })
                });
                return inner;
            }
            tagged(structs, item)
        }
        Type::Unit | Type::Unknown | Type::Open(_) | Type::Meta(_) | Type::Args(_) => plain(0),
    }
}

/// The tag, a number of 1 byte, or of 2 bytes for more than 256 cases,
/// then the parts of each case.
fn tagged(structs: &[Struct], item: &Struct) -> Parts {
    let data: usize = item
        .cases
        .iter()
        .flat_map(|case| &case.data)
        .map(|ty| count(structs, *ty))
        .sum();
    let cases = u64::try_from(item.cases.len()).unwrap_or(u64::MAX);
    let tag_values: u64 = 1 << tag_bits(item.cases.len());
    Parts {
        count: 1 + data,
        spare: (cases < tag_values).then_some(Spare {
            part: 0,
            value: cases,
            count: tag_values - cases,
        }),
    }
}

/// The type of the value of an `Option` that uses a spare value of it for
/// `None`, and so has no tag. None for any other enum.
fn spared(structs: &[Struct], item: &Struct) -> Option<Type> {
    if item.name != OPTION || item.unit != Unit::Std {
        return None;
    }
    let [some, none] = item.cases.as_slice() else {
        return None;
    };
    let &[inner] = some.data.as_slice() else {
        return None;
    };
    if !none.data.is_empty() {
        return None;
    }
    parts(structs, inner).spare.map(|_| inner)
}

/// How the case of a value of the enum `owner` shows.
pub fn cases(structs: &[Struct], owner: usize) -> Cases {
    let item = &structs[owner];
    match spared(structs, item).and_then(|inner| parts(structs, inner).spare) {
        Some(spare) => Cases::Spare {
            part: spare.part,
            value: spare.value,
        },
        None => Cases::Tagged,
    }
}

/// How many parts a value of the type has.
pub fn count(structs: &[Struct], ty: Type) -> usize {
    parts(structs, ty).count
}

/// The parts of the values of the case `case` in a row of the enum
/// `owner`.
pub fn case_parts(structs: &[Struct], owner: usize, case: usize) -> Range<usize> {
    let item = &structs[owner];
    if spared(structs, item).is_some() {
        let inner = item.cases[case]
            .data
            .iter()
            .map(|ty| count(structs, *ty))
            .sum();
        return 0..inner;
    }
    let size = |case: &Case| -> usize {
        case.data.iter().map(|ty| count(structs, *ty)).sum()
    };
    let start = 1 + item.cases[..case].iter().map(size).sum::<usize>();
    start..start + size(&item.cases[case])
}

/// The part of the live mark of a struct with a `drop`, behind its fields.
pub fn live_part(structs: &[Struct], owner: usize) -> usize {
    structs[owner]
        .fields
        .iter()
        .map(|field| count(structs, field.ty))
        .sum()
}

pub fn tag_bits(cases: usize) -> u8 {
    if cases <= 256 { 8 } else { 16 }
}

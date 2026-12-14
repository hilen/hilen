//! Where the parts of a value lie. In registers a value is a row of parts,
//! each a number of the machine of its own size. In memory each part has
//! its offset, and a struct lies the way C lays it out: its fields in their
//! order, each at an offset its alignment divides.
//!
//! The parts of a row come in this order: the fields of a struct, then its
//! live mark when it has a `drop`. An enum has its tag first, then the
//! parts of each case, one case after another. In memory the cases share
//! the bytes behind the tag. An `Option` whose value has a spare value,
//! one it never holds, has no tag: `None` is that spare value.
//!
//! The first part of every value lies at the first byte of the value, so
//! the offset of the first part of a field is the offset of the field.

use std::ops::Range;

use crate::{
    ast::OPTION,
    error::Unit,
    typed::{Struct, Type},
};

/// A number of the machine that a part is.
#[derive(Clone, Copy, PartialEq, Eq, Debug, Hash)]
pub enum Kind {
    I8,
    I16,
    I32,
    I64,
    F32,
    F64,
}

impl Kind {
    pub fn bytes(self) -> u32 {
        match self {
            Self::I8 => 1,
            Self::I16 => 2,
            Self::I32 | Self::F32 => 4,
            Self::I64 | Self::F64 => 8,
        }
    }
}

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub struct Part {
    pub kind: Kind,
    /// The byte of the value the part starts at.
    pub offset: u32,
}

/// Values a part of a type never holds, from `value` on, `count` of them.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub struct Spare {
    pub part: usize,
    pub value: u64,
    pub count: u64,
}

#[derive(Clone, PartialEq, Eq, Debug)]
pub struct Layout {
    pub parts: Vec<Part>,
    /// The bytes of a value, a multiple of `align`, so values stand one
    /// behind another in an array.
    pub size: u32,
    pub align: u32,
    pub spare: Option<Spare>,
}

/// How the case of a value of an enum shows.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Cases {
    /// The first part is the number of the case.
    Tagged(Kind),
    /// An `Option` with no tag: the value is `None` when this part holds
    /// this value, else `Some`.
    Spare { part: usize, value: u64 },
}

fn align_up(at: u32, align: u32) -> u32 {
    at.div_ceil(align) * align
}

/// The address of a heap or a handle, which is never 0 while a program
/// holds it.
fn address(spare: bool) -> Layout {
    Layout {
        parts: vec![Part {
            kind: Kind::I64,
            offset: 0,
        }],
        size: 8,
        align: 8,
        spare: spare.then_some(Spare {
            part: 0,
            value: 0,
            count: 1,
        }),
    }
}

/// A text, a list or a function value: `words` parts of 8 bytes, the first
/// an address that is never 0 while a program holds it. A text and a list
/// have the address of their block, the count and the capacity, a function value
/// its table and the address of its copies.
fn owner(words: u32) -> Layout {
    Layout {
        parts: (0..words)
            .map(|at| Part {
                kind: Kind::I64,
                offset: at * 8,
            })
            .collect(),
        size: words * 8,
        align: 8,
        spare: Some(Spare {
            part: 0,
            value: 0,
            count: 1,
        }),
    }
}

fn one(kind: Kind) -> Layout {
    Layout {
        parts: vec![Part { kind, offset: 0 }],
        size: kind.bytes(),
        align: kind.bytes(),
        spare: None,
    }
}

/// The layout of a value of the type.
pub fn layout(structs: &[Struct], ty: Type) -> Layout {
    match ty {
        Type::Real => one(Kind::F64),
        Type::Float32 => one(Kind::F32),
        Type::Whole(whole) => match whole.bits {
            8 => one(Kind::I8),
            16 => one(Kind::I16),
            32 => one(Kind::I32),
            64 => one(Kind::I64),
            _ => Layout {
                parts: vec![
                    Part {
                        kind: Kind::I64,
                        offset: 0,
                    },
                    Part {
                        kind: Kind::I64,
                        offset: 8,
                    },
                ],
                size: 16,
                align: 16,
                spare: None,
            },
        },
        Type::Bool => Layout {
            spare: Some(Spare {
                part: 0,
                value: 2,
                count: 254,
            }),
            ..one(Kind::I8)
        },
        Type::Text | Type::Array(_) | Type::Dict(_) => owner(3),
        Type::Function(_) => owner(2),
        Type::Heap(_) | Type::Handle(_) => address(true),
        // An empty `Weak` is the address 0.
        Type::Weak(_) => address(false),
        Type::Struct(index) => {
            let item = &structs[index];
            if item.cases.is_empty() {
                let mut row = row(structs, item.fields.iter().map(|field| field.ty));
                if item.live {
                    row.parts.push(Part {
                        kind: Kind::I8,
                        offset: row.size,
                    });
                    row.size += 1;
                }
                row.size = align_up(row.size, row.align);
                return row;
            }
            if let Some(inner) = spared(structs, item) {
                let mut inner = layout(structs, inner);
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
        Type::Unit | Type::Unknown | Type::Open(_) | Type::Meta(_) | Type::Args(_) => Layout {
            parts: Vec::new(),
            size: 0,
            align: 1,
            spare: None,
        },
    }
}

/// Values of these types one after another, each at an offset its
/// alignment divides. The size is not rounded up to the alignment.
fn row(structs: &[Struct], types: impl Iterator<Item = Type>) -> Layout {
    let mut parts = Vec::new();
    let mut at = 0;
    let mut align = 1;
    for ty in types {
        let inner = layout(structs, ty);
        at = align_up(at, inner.align);
        parts.extend(inner.parts.iter().map(|part| Part {
            kind: part.kind,
            offset: at + part.offset,
        }));
        at += inner.size;
        align = align.max(inner.align);
    }
    Layout {
        parts,
        size: at,
        align,
        spare: None,
    }
}

/// The layout of values of these types one after another, like the
/// fields of a struct, the copies of a function value or the values of
/// a case.
pub fn tuple(structs: &[Struct], types: &[Type]) -> Layout {
    let mut row = row(structs, types.iter().copied());
    row.size = align_up(row.size, row.align);
    row
}

/// The kind of the tag of an enum with this many cases.
fn tag_kind(cases: usize) -> Kind {
    if cases <= 256 { Kind::I8 } else { Kind::I16 }
}

fn tagged(structs: &[Struct], item: &Struct) -> Layout {
    let tag = tag_kind(item.cases.len());
    let data: Vec<Layout> = item
        .cases
        .iter()
        .map(|case| tuple(structs, &case.data))
        .collect();
    let payload = data.iter().map(|case| case.align).max().unwrap_or(1);
    let start = align_up(tag.bytes(), payload);
    let mut parts = vec![Part {
        kind: tag,
        offset: 0,
    }];
    for case in &data {
        parts.extend(case.parts.iter().map(|part| Part {
            kind: part.kind,
            offset: start + part.offset,
        }));
    }
    let biggest = data.iter().map(|case| case.size).max().unwrap_or(0);
    let align = payload.max(tag.bytes());
    let cases = u64::try_from(item.cases.len()).unwrap_or(u64::MAX);
    let tag_values = 1_u64 << (tag.bytes() * 8);
    Layout {
        parts,
        size: align_up(start + biggest, align),
        align,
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
    layout(structs, inner).spare.map(|_| inner)
}

/// How the case of a value of the enum `owner` shows.
pub fn cases(structs: &[Struct], owner: usize) -> Cases {
    let item = &structs[owner];
    match spared(structs, item) {
        Some(inner) => {
            let spare = layout(structs, inner).spare.unwrap_or(Spare {
                part: 0,
                value: 0,
                count: 0,
            });
            Cases::Spare {
                part: spare.part,
                value: spare.value,
            }
        }
        None => Cases::Tagged(tag_kind(item.cases.len())),
    }
}

/// How many parts a value of the type has in registers.
pub fn count(structs: &[Struct], ty: Type) -> usize {
    layout(structs, ty).parts.len()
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
    let size = |case: &crate::typed::Case| -> usize {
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

#[cfg(test)]
mod tests;

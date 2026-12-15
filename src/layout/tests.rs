use super::{Cases, Kind, Part, case_parts, cases, count, layout, live_part};
use crate::{
    ast::OPTION,
    error::{Origin, Unit},
    number::Whole,
    typed::{Case, Field, Struct, Type},
};

const U8: Type = Type::Whole(Whole {
    bits: 8,
    signed: false,
});
const U32: Type = Type::Whole(Whole {
    bits: 32,
    signed: false,
});
const U128: Type = Type::Whole(Whole {
    bits: 128,
    signed: false,
});
const Z: Type = Type::Whole(Whole::Z);

fn plain(name: &str) -> Struct {
    Struct {
        name: name.to_string(),
        fields: Vec::new(),
        cases: Vec::new(),
        unit: Unit::Own,
        origin: Origin::Program,
        of: Vec::new(),
        text: None,
        live: false,
        drop: None,
        copy: None,
        same: None,
        less: None,
        hash: None,
        parent: None,
        written: None,
    }
}

fn with_fields(name: &str, fields: &[Type]) -> Struct {
    Struct {
        fields: fields
            .iter()
            .enumerate()
            .map(|(at, ty)| Field {
                name: format!("f{at}"),
                ty: *ty,
            })
            .collect(),
        ..plain(name)
    }
}

fn with_cases(name: &str, cases: &[&[Type]]) -> Struct {
    Struct {
        cases: cases
            .iter()
            .enumerate()
            .map(|(at, data)| Case {
                name: format!("C{at}"),
                data: data.to_vec(),
            })
            .collect(),
        ..plain(name)
    }
}

fn option(of: Type) -> Struct {
    Struct {
        unit: Unit::Std,
        of: vec![of],
        ..with_cases(OPTION, &[&[of], &[]])
    }
}

fn at(kind: Kind, offset: u32) -> Part {
    Part { kind, offset }
}

#[test]
fn a_struct_lies_like_in_c() {
    let structs = vec![with_fields("Item", &[Z, U8, U32, Type::Bool])];
    let item = layout(&structs, Type::Struct(0));
    assert_eq!(
        item.parts,
        vec![
            at(Kind::I64, 0),
            at(Kind::I8, 8),
            at(Kind::I32, 12),
            at(Kind::I8, 16)
        ]
    );
    assert_eq!((item.size, item.align), (24, 8));
}

#[test]
fn every_number_takes_its_own_size() {
    let sizes = [
        (U8, 1),
        (U32, 4),
        (Type::Float32, 4),
        (Type::Real, 8),
        (Z, 8),
        (U128, 16),
        (Type::Bool, 1),
        (Type::Text, 24),
        (Type::Function(0), 16),
        (Type::Heap(0), 8),
    ];
    for (ty, size) in sizes {
        assert_eq!(layout(&[], ty).size, size);
    }
}

#[test]
fn a_wide_number_aligns_its_struct_to_16() {
    let structs = vec![with_fields("Big", &[U8, U128])];
    let big = layout(&structs, Type::Struct(0));
    assert_eq!(big.parts[1..], [at(Kind::I64, 16), at(Kind::I64, 24)]);
    assert_eq!((big.size, big.align), (32, 16));
}

#[test]
fn the_live_mark_stands_behind_the_fields() {
    let mut file = with_fields("File", &[Type::Text]);
    file.live = true;
    let structs = vec![file];
    let layout = layout(&structs, Type::Struct(0));
    assert_eq!(
        layout.parts,
        vec![
            at(Kind::I64, 0),
            at(Kind::I64, 8),
            at(Kind::I64, 16),
            at(Kind::I8, 24)
        ]
    );
    assert_eq!(layout.size, 32);
    assert_eq!(live_part(&structs, 0), 3);
}

#[test]
fn the_cases_of_an_enum_share_the_bytes_behind_the_tag() {
    let structs = vec![with_cases(
        "Shape",
        &[&[Type::Real], &[Type::Real, Type::Real]],
    )];
    let shape = layout(&structs, Type::Struct(0));
    assert_eq!(
        shape.parts,
        vec![
            at(Kind::I8, 0),
            at(Kind::F64, 8),
            at(Kind::F64, 8),
            at(Kind::F64, 16)
        ]
    );
    assert_eq!(shape.size, 24);
    assert_eq!(case_parts(&structs, 0, 0), 1..2);
    assert_eq!(case_parts(&structs, 0, 1), 2..4);
    assert_eq!(cases(&structs, 0), Cases::Tagged(Kind::I8));
}

#[test]
fn an_optional_text_is_the_text_alone() {
    let structs = vec![option(Type::Text)];
    let text = layout(&structs, Type::Struct(0));
    assert_eq!(
        text.parts,
        vec![at(Kind::I64, 0), at(Kind::I64, 8), at(Kind::I64, 16)]
    );
    assert_eq!(text.size, 24);
    assert_eq!(cases(&structs, 0), Cases::Spare { part: 0, value: 0 });
    assert_eq!(case_parts(&structs, 0, 0), 0..3);
    assert_eq!(case_parts(&structs, 0, 1), 0..0);
}

#[test]
fn an_optional_bool_takes_1_byte() {
    let structs = vec![option(Type::Bool)];
    assert_eq!(layout(&structs, Type::Struct(0)).size, 1);
    assert_eq!(cases(&structs, 0), Cases::Spare { part: 0, value: 2 });
}

#[test]
fn a_number_with_no_spare_value_gets_a_tag() {
    let structs = vec![option(U8), option(Type::Real), option(Type::Weak(0))];
    let sizes: Vec<u32> = (0..3)
        .map(|at| layout(&structs, Type::Struct(at)).size)
        .collect();
    assert_eq!(sizes, [2, 16, 16]);
    assert_eq!(count(&structs, Type::Struct(0)), 2);
}

#[test]
fn an_optional_enum_uses_a_tag_no_case_has() {
    let structs = vec![
        with_cases("Shape", &[&[Type::Real], &[Type::Real, Type::Real]]),
        option(Type::Struct(0)),
    ];
    assert_eq!(layout(&structs, Type::Struct(1)).size, 24);
    assert_eq!(cases(&structs, 1), Cases::Spare { part: 0, value: 2 });
}

#[test]
fn an_option_of_an_optional_text_gets_a_tag() {
    let structs = vec![option(Type::Text), option(Type::Struct(0))];
    let outer = layout(&structs, Type::Struct(1));
    assert_eq!(
        outer.parts,
        vec![
            at(Kind::I8, 0),
            at(Kind::I64, 8),
            at(Kind::I64, 16),
            at(Kind::I64, 24)
        ]
    );
    assert_eq!(cases(&structs, 1), Cases::Tagged(Kind::I8));
}

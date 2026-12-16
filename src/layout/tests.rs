use super::{Cases, case_parts, cases, count, live_part};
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
const I64: Type = Type::Whole(Whole::I64);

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
                source: None,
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

#[test]
fn a_struct_is_the_parts_of_its_fields() {
    let structs = vec![
        with_fields("Item", &[I64, U8, Type::Text, Type::Bool]),
        with_fields("Outer", &[Type::Struct(0), U128]),
    ];
    assert_eq!(count(&structs, Type::Struct(0)), 6);
    assert_eq!(count(&structs, Type::Struct(1)), 8);
}

#[test]
fn a_wide_number_is_2_parts() {
    let counts = [
        (U8, 1),
        (U32, 1),
        (I64, 1),
        (U128, 2),
        (Type::Real, 1),
        (Type::Text, 3),
        (Type::Function(0), 2),
        (Type::Heap(0), 1),
        (Type::Unit, 0),
    ];
    for (ty, parts) in counts {
        assert_eq!(count(&[], ty), parts);
    }
}

#[test]
fn the_live_mark_stands_behind_the_fields() {
    let mut file = with_fields("File", &[Type::Text]);
    file.live = true;
    let structs = vec![file];
    assert_eq!(count(&structs, Type::Struct(0)), 4);
    assert_eq!(live_part(&structs, 0), 3);
}

#[test]
fn the_cases_of_an_enum_stand_behind_the_tag() {
    let structs = vec![with_cases(
        "Shape",
        &[&[Type::Real], &[Type::Real, Type::Real]],
    )];
    assert_eq!(count(&structs, Type::Struct(0)), 4);
    assert_eq!(case_parts(&structs, 0, 0), 1..2);
    assert_eq!(case_parts(&structs, 0, 1), 2..4);
    assert_eq!(cases(&structs, 0), Cases::Tagged);
}

#[test]
fn an_optional_text_is_the_text_alone() {
    let structs = vec![option(Type::Text)];
    assert_eq!(count(&structs, Type::Struct(0)), 3);
    assert_eq!(cases(&structs, 0), Cases::Spare { part: 0, value: 0 });
    assert_eq!(case_parts(&structs, 0, 0), 0..3);
    assert_eq!(case_parts(&structs, 0, 1), 0..0);
}

#[test]
fn an_optional_bool_is_the_bool_alone() {
    let structs = vec![option(Type::Bool)];
    assert_eq!(count(&structs, Type::Struct(0)), 1);
    assert_eq!(cases(&structs, 0), Cases::Spare { part: 0, value: 2 });
}

#[test]
fn a_number_with_no_spare_value_gets_a_tag() {
    let structs = vec![option(U8), option(Type::Real), option(Type::Weak(0))];
    for at in 0..3 {
        assert_eq!(count(&structs, Type::Struct(at)), 2);
        assert_eq!(cases(&structs, at), Cases::Tagged);
    }
}

#[test]
fn an_optional_enum_uses_a_tag_no_case_has() {
    let structs = vec![
        with_cases("Shape", &[&[Type::Real], &[Type::Real, Type::Real]]),
        option(Type::Struct(0)),
    ];
    assert_eq!(count(&structs, Type::Struct(1)), 4);
    assert_eq!(cases(&structs, 1), Cases::Spare { part: 0, value: 2 });
}

#[test]
fn an_option_of_an_optional_text_gets_a_tag() {
    let structs = vec![option(Type::Text), option(Type::Struct(0))];
    assert_eq!(count(&structs, Type::Struct(1)), 4);
    assert_eq!(cases(&structs, 1), Cases::Tagged);
}

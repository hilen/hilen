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

#[cfg(not(bootstrap))]
mod parity {
    use std::slice::from_ref;

    use super::{Case, OPTION, Struct, Type, U128, Unit, option, plain, with_cases, with_fields};
    use crate::{
        layout::{bootstrap, native},
        meta::Meta,
        number,
    };

    fn compare(structs: &[Struct], owner: usize) {
        let ty = Type::Struct(owner);
        assert_eq!(native::count(structs, ty), bootstrap::count(structs, ty));
        assert_eq!(native::cases(structs, owner), bootstrap::cases(structs, owner));
        if structs[owner].cases.is_empty() {
            assert_eq!(native::live_part(structs, owner), bootstrap::live_part(structs, owner));
        }
        for case in 0..structs[owner].cases.len() {
            assert_eq!(
                native::case_parts(structs, owner, case),
                bootstrap::case_parts(structs, owner, case),
                "owner {owner}, case {case}"
            );
        }
    }

    #[test]
    fn nested_fields_cases_and_options_for_each_kind() {
        let mut types = number::all();
        types.extend([
            Type::Bool, Type::Text, Type::Array(0), Type::Dict(0), Type::Function(0),
            Type::Heap(0), Type::Weak(0), Type::Handle(0), Type::Unit, Type::Unknown,
            Type::Open(0), Type::Args(0), Type::Meta(Meta::Type),
        ]);
        for ty in types {
            assert_eq!(native::count(&[], ty), bootstrap::count(&[], ty));
            let mut item = with_fields("Item", &[Type::Text, ty, U128]);
            item.live = true;
            let structs = [
                item,
                option(ty),
                option(Type::Struct(1)),
                with_cases("Event", &[&[], &[ty, Type::Struct(0)], &[], &[Type::Struct(2)]]),
                option(Type::Struct(3)),
                with_fields("Outer", &[Type::Struct(4), Type::Struct(0), Type::Unit]),
            ];
            for owner in 0..structs.len() {
                compare(&structs, owner);
            }
        }
    }

    #[test]
    fn tag_width_and_last_spare_value() {
        for size in [1, 254, 255, 256, 257, 65_535, 65_536] {
            assert_eq!(native::tag_bits(size), bootstrap::tag_bits(size));
            let mut item = plain("Choice");
            item.cases.resize_with(size, || Case {
                name: String::new(),
                data: Vec::new(),
            });
            let structs = [item, option(Type::Struct(0)), option(Type::Struct(1))];
            compare(&structs, 1);
            compare(&structs, 2);
        }
    }

    #[test]
    fn repeated_child_layouts_are_shared_only_within_one_query() {
        let mut structs = vec![with_fields("Leaf", &[Type::Bool])];
        for owner in 0..30 {
            structs.push(with_fields("Pair", &[Type::Struct(owner); 2]));
        }
        compare(&structs, 8);
        assert_eq!(native::count(&structs, Type::Struct(30)), 1 << 30);
        structs[0].live = true;
        assert_eq!(native::count(&structs, Type::Struct(30)), 1 << 31);
    }

    #[test]
    fn only_the_standard_option_with_one_payload_can_omit_its_tag() {
        let some = [Type::Text];
        for mut item in [
            with_cases(OPTION, &[&some, &[]]),
            with_cases(OPTION, &[&some]),
            with_cases(OPTION, &[&[], &some]),
            with_cases(OPTION, &[&some, &some]),
            with_cases(OPTION, &[&[Type::Text, Type::Bool], &[]]),
            with_cases(OPTION, &[&some, &[], &[]]),
            with_cases("Other", &[&some, &[]]),
        ] {
            compare(from_ref(&item), 0);
            item.unit = Unit::Std;
            compare(from_ref(&item), 0);
        }
    }
}

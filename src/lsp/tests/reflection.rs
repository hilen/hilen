//! Reflection as an editor sees it: the `Type` of a type, like `T.type`,
//! the parts a match on it gives, and a call with its `T` written.

use super::*;

const SHOW: &str = "Point { x: F64 y: F64 }

show T -> Text = T.type {
    Struct(info) {
        for field in info.fields {
            print(field.name)
        }
        \"x\"
    }
    _ refuse(\"no\")
}

zero -> T? = None

main {
    print(show(Point { x: 1 y: 2 }))
    p: Point? = zero<Point>()
    print(p)
}
";

#[test]
fn a_match_on_a_type_gives_its_parts_to_an_editor() {
    let index = full(SHOW);
    let known = known(&index);
    let behind_info = known.offers(byte(SHOW, "info.", 0) + 5, SHOW);
    assert_eq!(
        labels(&behind_info),
        ["name", "fields", "methods", "field", "method", "builder"]
    );
    let behind_field = known.offers(byte(SHOW, "field.", 0) + 6, SHOW);
    assert_eq!(
        labels(&behind_field),
        [
            "name",
            "type",
            "index",
            "description",
            "default",
            "named",
            "flag",
            "get"
        ]
    );
    assert_eq!(
        symbol(&index, SHOW, "zero<", 0),
        Symbol::Function("zero".to_string())
    );
    let types = marked(&index, SHOW, Role::Type);
    assert!(types.contains(&"Point"), "{types:?}");
    assert_eq!(marked(&index, SHOW, Role::TypeParameter), ["T", "T", "T"]);
    assert!(marked(&index, SHOW, Role::Keyword).contains(&"type"));
}

const CASES: &str = "Move { Step(F64 F64) Stop }

show T -> Text = T.type {
    Enum(info) {
        for case in info.cases {
            print(case.name)
        }
        \"x\"
    }
    _ refuse(\"no\")
}

main {
    print(show(Move.Stop))
}
";

#[test]
fn a_match_on_an_enum_type_gives_its_cases_to_an_editor() {
    let index = full(CASES);
    let known = known(&index);
    let behind_info = known.offers(byte(CASES, "info.", 0) + 5, CASES);
    assert_eq!(labels(&behind_info), ["name", "cases", "case"]);
    let behind_case = known.offers(byte(CASES, "case.", 0) + 5, CASES);
    assert_eq!(
        labels(&behind_case),
        ["name", "index", "fields", "is", "builder"]
    );
}

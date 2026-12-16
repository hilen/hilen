//! Enums as the server reads them: the cases with their own color, a case
//! with its enum, and the arms of a match with the names of their values.

use super::{alone, books, byte, index, labels, local, marked, symbol};
use crate::{
    error::Origin,
    lexer::scan,
    lsp::{
        index::{Index, Role, Symbol, Ty},
        known::{Home, Known, OfferKind},
        shelf::{Part, book},
    },
};

const ENUMS: &str = "Ip {
    V4
    V6
}

Ip {
    bits = self {
        V4 32
        V6 128
    }

    flip {
        self = self {
            V4 V6
            V6 V4
        }
    }
}

Shape {
    Circle(F64)
    Rect(F64 F64)
}

Option {
    Some(T)
    None
}

number Ip = a {
    V4 4
    V6 6
}

main {
    ip = Ip.V4
    s = Shape.Rect(3 -4)
    area = s {
        Circle(r) r
        Rect(w _) w
    }
    some = Option.Some(2)
    value = some {
        Some(v) v
        None 0
    }
    print(number(V6))
}
";

/// The place of `main` in the list of functions: behind `bits`, `flip` and
/// `number`.
const MAIN: usize = 3;

fn case(owner: &str, name: &str) -> Symbol {
    Symbol::Case {
        owner: owner.to_string(),
        name: name.to_string(),
    }
}

#[test]
fn a_case_has_its_own_color_where_it_is_defined_and_used() {
    let index = index(ENUMS);
    assert_eq!(
        marked(&index, ENUMS, Role::Case),
        [
            "V4", "V6", "V4", "V6", "V4", "V6", "V6", "V4", "Circle", "Rect", "Some", "None", "V4",
            "V6", "V4", "Rect", "Circle", "Rect", "Some", "Some", "None", "V6"
        ]
    );
    // An enum is a type: where it is defined, at its methods, in a head
    // and in front of its cases.
    let types = marked(&index, ENUMS, Role::Type);
    assert_eq!(types.iter().filter(|name| **name == "Ip").count(), 4);
    assert_eq!(types.iter().filter(|name| **name == "Shape").count(), 2);
    // The names of the values of an arm are locals, `_` is none.
    assert_eq!(
        marked(&index, ENUMS, Role::Variable),
        [
            "ip", "s", "area", "s", "r", "r", "w", "w", "some", "value", "some", "v", "v"
        ]
    );
    assert_eq!(
        marked(&index, ENUMS, Role::Number),
        ["32", "128", "4", "6", "3", "4", "2", "0"]
    );
}

#[test]
fn a_case_leads_to_its_enum_and_says_what_it_holds() {
    let index = index(ENUMS);
    let v4 = case("Ip", "V4");
    assert_eq!(symbol(&index, ENUMS, "V4", 0), v4);
    assert_eq!(symbol(&index, ENUMS, "V4 V6", 0), v4);
    assert_eq!(symbol(&index, ENUMS, "V4\n    s =", 0), v4);
    assert_eq!(symbol(&index, ENUMS, "V6))", 0), case("Ip", "V6"));
    let defined = byte(ENUMS, "V4", 0);
    assert_eq!(
        alone(&index).definition(&v4),
        Some((Home::Here, defined..defined + 2))
    );
    // The case, 2 arms of methods, the value of an arm, an arm of `number`
    // and `Ip.V4`.
    assert_eq!(index.uses(&v4).len(), 6);
    assert_eq!(alone(&index).describe(&v4, ENUMS).unwrap(), "Ip.V4");
    assert_eq!(
        alone(&index)
            .describe(&case("Shape", "Rect"), ENUMS)
            .unwrap(),
        "Shape.Rect(F64 F64)"
    );
    assert_eq!(
        alone(&index)
            .describe(&case("Option", "Some"), ENUMS)
            .unwrap(),
        "Option.Some(T)"
    );
    let shape = Symbol::Type(Ty::Struct("Shape".to_string()));
    assert_eq!(symbol(&index, ENUMS, "Shape.Rect", 0), shape);
    assert_eq!(
        alone(&index).describe(&shape, ENUMS).unwrap(),
        "Shape {\n    Circle(F64)\n    Rect(F64 F64)\n}"
    );
}

#[test]
fn a_match_gives_the_type_of_its_arms() {
    let index = index(ENUMS);
    let known = alone(&index);
    let describe = |name: &str| known.describe(&local(MAIN, name), ENUMS).unwrap();
    assert_eq!(describe("ip"), "ip: Ip");
    assert_eq!(describe("s"), "s: Shape");
    assert_eq!(describe("area"), "area: F64");
    assert_eq!(describe("r"), "r: F64");
    assert_eq!(describe("w"), "w: F64");
    // The values of a case of a template enum say what its `T` is.
    assert_eq!(describe("some"), "some: I64?");
    assert_eq!(describe("v"), "v: I64");
    assert_eq!(describe("value"), "value: I64");
    // So a function that ends with a match gets its `-> F64` hint.
    let gives = |at: usize| index.functions[at].result.clone();
    assert_eq!(gives(0), Some(Ty::Open(false)));
    assert_eq!(gives(1), None);
    assert_eq!(gives(2), Some(Ty::Open(false)));
}

#[test]
fn an_enum_offers_its_cases() {
    let index = index(ENUMS);
    let known = alone(&index);
    let behind = byte(ENUMS, "Ip.", 0) + 3;
    let offers = known.offers(behind, ENUMS);
    assert_eq!(labels(&offers), ["V4", "V6"]);
    assert!(offers.iter().all(|offer| offer.kind == OfferKind::Case));
    let shape = known.offers(byte(ENUMS, "Shape.", 0) + 6, ENUMS);
    let details: Vec<&str> = shape.iter().map(|offer| offer.detail.as_str()).collect();
    assert_eq!(details, ["Circle(F64)", "Rect(F64 F64)"]);
    // A method of an enum names its cases with no enum in front of them.
    let inside = known.offers(byte(ENUMS, "V4 32", 0), ENUMS);
    assert!(labels(&inside).contains(&"V6"), "{:?}", labels(&inside));
    // Every other place offers the enums.
    let anywhere = known.offers(byte(ENUMS, "print", 0), ENUMS);
    let ip = anywhere.iter().find(|offer| offer.label == "Ip").unwrap();
    assert_eq!((ip.detail.as_str(), ip.kind), ("enum Ip", OfferKind::Enum));
}

/// The export of a library with an enum.
const GEO: &str = "Shape {
    Circle(F64)
    Rect(F64 F64)
}
";

const USES_GEO: &str = "main {
    s = geo.Shape.Rect(3 -4)
    s {
        Circle(r) print(r)
        Rect(_ h) print(h)
    }
}
";

#[test]
fn a_case_of_an_enum_of_a_library_leads_to_its_export() {
    let mut shelf = books().to_vec();
    shelf.push(book(
        GEO.to_string(),
        None,
        Part::Export("geo".to_string()),
        books(),
    ));
    let export = shelf.len() - 1;
    let scan = scan(USES_GEO, Origin::Program);
    let index = Index::new(&scan.tokens, &scan.comments, &shelf);
    let known = Known::new(&index, &shelf);
    assert_eq!(marked(&index, USES_GEO, Role::Library), ["geo"]);
    assert_eq!(marked(&index, USES_GEO, Role::Type), ["Shape"]);
    assert_eq!(
        marked(&index, USES_GEO, Role::Case),
        ["Rect", "Circle", "Rect"]
    );
    let rect = symbol(&index, USES_GEO, "Rect", 0);
    assert_eq!(
        rect,
        Symbol::Of {
            library: "geo".to_string(),
            symbol: Box::new(case("Shape", "Rect")),
        }
    );
    assert_eq!(
        known.describe(&rect, USES_GEO).unwrap(),
        "Shape.Rect(F64 F64)"
    );
    let (home, bytes) = known.definition(&rect).unwrap();
    assert_eq!((home, &GEO[bytes]), (Home::Library(export), "Rect"));
    // An arm names the case with no library, its value knows the enum.
    let circle = symbol(&index, USES_GEO, "Circle", 0);
    assert_eq!(circle, case("Shape", "Circle"));
    let (home, bytes) = known.definition(&circle).unwrap();
    assert_eq!((home, &GEO[bytes]), (Home::Library(export), "Circle"));
    assert_eq!(
        known.describe(&local(0, "s"), USES_GEO).unwrap(),
        "s: Shape"
    );
    assert_eq!(known.describe(&local(0, "h"), USES_GEO).unwrap(), "h: F64");
    let behind = byte(USES_GEO, "Shape.", 0) + 6;
    assert_eq!(labels(&known.offers(behind, USES_GEO)), ["Circle", "Rect"]);
}

#[test]
fn a_text_has_its_own_color() {
    let source = "main {\n    print(\"Ip V4\")\n}\n";
    let index = index(source);
    assert_eq!(marked(&index, source, Role::Text), ["\"Ip V4\""]);
    assert_eq!(marked(&index, source, Role::Function), ["main", "print"]);
}

/// A match written like Rust, with its word, the enums in front of its
/// cases, its `=>` and the types of the names of its arms.
const WRITTEN: &str = "Shape {
    Circle(F64)
    Rect(F64 F64)
}

main {
    s = Shape.Rect(3 4)
    area = match s {
        Shape.Circle(r: F64) => { r }
        Shape.Rect(w: F64 _) => { w }
    }
}
";

#[test]
fn a_match_written_like_rust_has_its_colors() {
    let index = index(WRITTEN);
    assert_eq!(marked(&index, WRITTEN, Role::Control), ["match"]);
    assert_eq!(
        marked(&index, WRITTEN, Role::Case),
        ["Circle", "Rect", "Rect", "Circle", "Rect"]
    );
    let types = marked(&index, WRITTEN, Role::Type);
    assert_eq!(types.iter().filter(|name| **name == "Shape").count(), 4);
    assert_eq!(types.iter().filter(|name| **name == "F64").count(), 5);
    assert_eq!(
        marked(&index, WRITTEN, Role::Variable),
        ["s", "area", "s", "r", "r", "w", "w"]
    );
    let known = alone(&index);
    let describe = |name: &str| known.describe(&local(0, name), WRITTEN).unwrap();
    assert_eq!(describe("r"), "r: F64");
    assert_eq!(describe("w"), "w: F64");
    assert_eq!(describe("area"), "area: F64");
}

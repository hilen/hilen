//! A text in a project: the libraries it names and the other source files.

use super::{
    Home, Index, Known, Role, Symbol, Ty, books, byte, field, labels, marked, method, symbol,
};
use crate::{
    error::Origin,
    lexer::scan,
    lsp::shelf::{Book, Part, book, sources},
};

/// The export of a library.
const GEO: &str = "Point { x: F64 y: F64 }

Point {
    length -> F64 { .. }
}

TAU: F64 = 6

area(width: F64, height: F64) -> F64 { .. }

origin -> Point { .. }
";

const USES: &str = "main {
    side = geo.area(2, 3)
    p: geo.Point = geo.Point { x: 1 y: geo.origin.y }
    print(geo.TAU + side + p.length)
}
";

/// The standard library and the export of the library `geo`.
fn shelf() -> Vec<Book> {
    let mut shelf = books().to_vec();
    let part = Part::Export("geo".to_string());
    shelf.push(book(GEO.to_string(), None, part, books()));
    shelf
}

fn read(source: &str, shelf: &[Book]) -> Index {
    let scan = scan(source, Origin::Program);
    Index::new(&scan.tokens, &scan.comments, shelf)
}

/// A name of the library `geo` with the library in front of it.
fn of_geo(symbol: Symbol) -> Symbol {
    Symbol::Of {
        library: "geo".to_string(),
        symbol: Box::new(symbol),
    }
}

#[test]
fn a_name_with_its_library_in_front_is_a_name_of_that_library() {
    let shelf = shelf();
    let export = shelf.len() - 1;
    let index = read(USES, &shelf);
    let known = Known::new(&index, &shelf);
    // The library itself, each time it is written. A jump goes to the top
    // of its export.
    assert_eq!(marked(&index, USES, Role::Library), ["geo"; 5]);
    let library = Symbol::Library("geo".to_string());
    assert_eq!(symbol(&index, USES, "geo", 0), library);
    assert_eq!(
        known.definition(&library),
        Some((Home::Library(export), 0..0))
    );
    assert_eq!(known.describe(&library, USES), None);
    // A call.
    let area = symbol(&index, USES, "area", 0);
    assert_eq!(area, of_geo(Symbol::Function("area".to_string())));
    let head = "area(width: F64, height: F64) -> F64";
    assert_eq!(known.describe(&area, USES).unwrap(), head);
    let (home, bytes) = known.definition(&area).unwrap();
    assert_eq!(home, Home::Library(export));
    assert_eq!(&GEO[bytes], "area");
    // A type, and a struct value.
    let point = of_geo(Symbol::Type(Ty::Struct("Point".to_string())));
    assert_eq!(symbol(&index, USES, "Point", 0), point);
    assert_eq!(symbol(&index, USES, "Point", 1), point);
    let (home, bytes) = known.definition(&point).unwrap();
    assert_eq!(home, Home::Library(export));
    assert_eq!(bytes, 0..5);
    // A constant, and a function that takes no value.
    let tau = of_geo(Symbol::Constant("TAU".to_string()));
    assert_eq!(symbol(&index, USES, "TAU", 0), tau);
    assert_eq!(known.describe(&tau, USES).unwrap(), "TAU: F64 = 6");
    let origin = of_geo(Symbol::Function("origin".to_string()));
    assert_eq!(symbol(&index, USES, "origin", 0), origin);
    // What stands behind such a value is read like behind any other.
    assert_eq!(symbol(&index, USES, "y }", 0), field("Point", "y"));
    assert_eq!(symbol(&index, USES, "length", 0), method("Point", "length"));
    let main = &index.functions[0];
    let ty = |name: &str| {
        main.locals
            .iter()
            .find(|local| local.name == name)?
            .ty
            .clone()
    };
    assert_eq!(ty("side"), Some(Ty::Real));
    assert_eq!(ty("p"), Some(Ty::Struct("Point".to_string())));
}

#[test]
fn a_local_name_comes_before_a_library() {
    let source = "Box { area: F64 }\nmain {\n    geo = Box { area: 9 }\n    print(geo.area)\n}\n";
    let shelf = shelf();
    let index = read(source, &shelf);
    assert!(marked(&index, source, Role::Library).is_empty());
    assert_eq!(symbol(&index, source, "area", 2), field("Box", "area"));
}

#[test]
fn the_own_name_comes_before_the_name_of_a_library() {
    let source = "area(width: F64, height: F64) = width + height
main {
    print(area(1, 2))
    print(geo.area(1, 2))
}
";
    let shelf = shelf();
    let export = shelf.len() - 1;
    let index = read(source, &shelf);
    let known = Known::new(&index, &shelf);
    let home = |nth: usize| {
        known
            .definition(&symbol(&index, source, "area", nth))
            .unwrap()
            .0
    };
    assert_eq!(home(1), Home::Here);
    assert_eq!(home(2), Home::Library(export));
}

#[test]
fn behind_a_library_stand_the_names_it_defines() {
    let source = "main {\n    print(geo.)\n}\n";
    let shelf = shelf();
    let index = read(source, &shelf);
    let known = Known::new(&index, &shelf);
    let at = byte(source, "geo.", 0) + 4;
    assert_eq!(
        labels(&known.offers(at, source)),
        ["Point", "area", "origin", "TAU"]
    );
}

#[test]
fn a_type_with_its_library_in_front_stands_in_a_head() {
    let source = "norm geo.Point = a.length

geo.Point {
    twice = length * 2
}

main {
    print(norm(geo.origin) + geo.origin.twice)
}
";
    let shelf = shelf();
    let index = read(source, &shelf);
    let known = Known::new(&index, &shelf);
    let norm = Symbol::Function("norm".to_string());
    assert_eq!(
        known.describe(&norm, source).unwrap(),
        "norm geo.Point -> F64"
    );
    let point = Some(Ty::Struct("Point".to_string()));
    assert_eq!(index.functions[0].locals[0].ty, point);
    // The block is one of methods of the struct of the library.
    assert_eq!(index.functions[1].owner, point);
    let twice = method("Point", "twice");
    assert_eq!(symbol(&index, source, "twice", 1), twice);
    assert_eq!(known.describe(&twice, source).unwrap(), "twice -> F64");
    assert!(index.structs.is_empty());
}

#[test]
fn a_file_knows_what_a_function_of_a_third_file_gives() {
    // Each file needs the one behind it, so the last one is known first.
    let texts = [
        "main {\n    x = third\n}\n",
        "third { second }\n",
        "second { first }\n",
        "first { 1 }\n",
    ];
    let files = texts.iter().map(|text| (text.to_string(), None)).collect();
    let books = sources(files, books());
    for book in &books[1..] {
        assert_eq!(
            book.index.functions[0].result,
            Some(Ty::Open(false)),
            "{}",
            book.text
        );
        assert_eq!(book.part, Part::Source);
    }
    assert_eq!(
        books[0].index.functions[0].locals[0].ty,
        Some(Ty::Open(false))
    );
    // 2 files that call each other back and forth take a round per call.
    let texts = [
        "a1 { 1 }\na2 { b1 }\na3 { b2 }\n",
        "b1 { a1 }\nb2 { a2 }\nb3 { a3 }\n",
    ];
    let files = texts.iter().map(|text| (text.to_string(), None)).collect();
    let books = sources(files, super::books());
    let results = |book: &Book| -> Vec<_> {
        book.index
            .functions
            .iter()
            .map(|f| f.result.clone())
            .collect()
    };
    assert_eq!(
        results(&books[0]),
        [
            Some(Ty::Open(false)),
            Some(Ty::Open(false)),
            Some(Ty::Open(false))
        ]
    );
    assert_eq!(
        results(&books[1]),
        [
            Some(Ty::Open(false)),
            Some(Ty::Open(false)),
            Some(Ty::Open(false))
        ]
    );
}

#[test]
fn a_static_function_of_a_type_of_a_library_is_a_name_of_that_library() {
    let export = "Point { x: F64 y: F64 }

Point {
    static at F64 -> Point { .. }

    static zero -> Point { .. }
}
";
    let mut shelf = books().to_vec();
    let part = Part::Export("geo".to_string());
    shelf.push(book(export.to_string(), None, part, books()));
    let source = "main {
    p = geo.Point.at(2)
    q = geo.Point.zero
    print(p.x + q.y)
}
";
    let index = read(source, &shelf);
    let known = Known::new(&index, &shelf);
    let point = of_geo(Symbol::Type(Ty::Struct("Point".to_string())));
    assert_eq!(symbol(&index, source, "Point", 0), point);
    assert_eq!(symbol(&index, source, "Point", 1), point);
    let static_of = |name: &str| {
        of_geo(Symbol::Method {
            owner: "Point".to_string(),
            name: name.to_string(),
        })
    };
    assert_eq!(symbol(&index, source, "at(", 0), static_of("at"));
    assert_eq!(symbol(&index, source, "zero", 0), static_of("zero"));
    let (home, bytes) = known.definition(&static_of("at")).unwrap();
    assert_eq!(home, Home::Library(shelf.len() - 1));
    assert_eq!(&export[bytes], "at");
    let main = &index.functions[0];
    let point = Some(Ty::Struct("Point".to_string()));
    for name in ["p", "q"] {
        let local = main.locals.iter().find(|local| local.name == name);
        assert_eq!(
            local.map(|local| local.ty.clone()),
            Some(point.clone()),
            "{name}"
        );
    }
}

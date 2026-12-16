mod enums;
mod explicit;
mod flow;
mod functions;
mod heaps;
mod lists;
mod offers;
mod parents;
mod projects;
mod reflection;
mod templates;
mod testing;
mod texts;
mod types;
mod updates;

use super::{
    index::{Index, Role, Symbol, Ty},
    known::{Home, Known, Offer, OfferKind, offer},
    settled,
    shelf::books,
};
use crate::{error::Origin, lexer::scan};

const SOURCE: &str = "// area\narea(width: F64, height: F64) {\n    width * height\n}\n\nmain {\n    print(area(3, 4))\n}\n";

const POINT: &str = "Point { x: F64 y: F64 }
Line { from: Point to: Point }

Point {
    sum { x + y }
    grow F64 { x = x + a y = self.y + sum }
    with_x F64 { Point { x: a y: y } }
}

corner { Line { from: Point { x: 1 y: 2 } to: Point { x: 3 y: 4 } } }

main {
    line = corner
    p: Point = line.from
    p.x = p.sum
    p.grow(2)
    print(corner.to.with_x(5).y)
}
";

/// The index of a text with no standard library around it.
fn index(source: &str) -> Index {
    let scan = scan(source, Origin::Program);
    Index::with_numbers(&scan.tokens, &scan.comments, &[], settled(source, &scan))
}

fn alone(index: &Index) -> Known<'_> {
    Known::new(index, &[])
}

/// The index of a text as the server reads it, with the standard library.
fn full(source: &str) -> Index {
    let scan = scan(source, Origin::Program);
    Index::with_numbers(
        &scan.tokens,
        &scan.comments,
        books(),
        settled(source, &scan),
    )
}

fn known(index: &Index) -> Known<'_> {
    Known::new(index, books())
}

/// The byte where the `nth` find of `word` starts, counted from 0.
fn byte(source: &str, word: &str, nth: usize) -> usize {
    source.match_indices(word).nth(nth).unwrap().0
}

fn marked<'a>(index: &Index, source: &'a str, role: Role) -> Vec<&'a str> {
    index
        .marks
        .iter()
        .filter(|(_, found)| *found == role)
        .map(|(range, _)| &source[range.clone()])
        .collect()
}

fn labels(offers: &[Offer]) -> Vec<&str> {
    offers.iter().map(|offer| offer.label.as_str()).collect()
}

/// The symbol at the `nth` find of `word`.
fn symbol(index: &Index, source: &str, word: &str, nth: usize) -> Symbol {
    index
        .name_at(byte(source, word, nth))
        .unwrap()
        .symbol
        .clone()
}

fn field(owner: &str, name: &str) -> Symbol {
    Symbol::Field {
        owner: owner.to_string(),
        name: name.to_string(),
    }
}

fn method(owner: &str, name: &str) -> Symbol {
    Symbol::Method {
        owner: owner.to_string(),
        name: name.to_string(),
    }
}

fn local(function: usize, name: &str) -> Symbol {
    Symbol::Local {
        function,
        name: name.to_string(),
    }
}

#[test]
fn every_piece_gets_its_role() {
    let index = index(SOURCE);
    assert_eq!(marked(&index, SOURCE, Role::Comment), ["// area"]);
    // No keyword starts a function.
    assert!(marked(&index, SOURCE, Role::Keyword).is_empty());
    assert_eq!(marked(&index, SOURCE, Role::Type), ["F64", "F64"]);
    assert_eq!(marked(&index, SOURCE, Role::Number), ["3", "4"]);
    assert_eq!(
        marked(&index, SOURCE, Role::Function),
        ["area", "main", "print", "area"]
    );
    assert_eq!(
        marked(&index, SOURCE, Role::Parameter),
        ["width", "height", "width", "height"]
    );
    let starts: Vec<_> = index.marks.iter().map(|(range, _)| range.start).collect();
    assert!(starts.is_sorted());
}

#[test]
fn a_call_leads_to_the_function() {
    let index = index(SOURCE);
    let call = index.name_at(byte(SOURCE, "area", 2)).unwrap();
    let defined = byte(SOURCE, "area", 1);
    assert_eq!(
        alone(&index).definition(&call.symbol),
        Some((Home::Here, defined..defined + 4))
    );
    // No `->` stands in the source, the body says what the function gives.
    assert_eq!(
        alone(&index).describe(&call.symbol, SOURCE).unwrap(),
        "area(width: F64, height: F64) -> F64"
    );
    assert_eq!(index.uses(&call.symbol).len(), 2);
}

#[test]
fn a_use_of_a_parameter_leads_to_the_header() {
    let index = index(SOURCE);
    // The cursor right after the name still finds it.
    let used = index.name_at(byte(SOURCE, "width", 1) + 5).unwrap();
    let defined = byte(SOURCE, "width", 0);
    assert_eq!(
        alone(&index).definition(&used.symbol),
        Some((Home::Here, defined..defined + 5))
    );
    assert_eq!(
        alone(&index).describe(&used.symbol, SOURCE).unwrap(),
        "width: F64"
    );
    assert_eq!(index.uses(&used.symbol).len(), 2);
}

#[test]
fn print_is_built_in_and_has_no_place() {
    let index = index(SOURCE);
    let print = index.name_at(byte(SOURCE, "print", 0)).unwrap();
    assert_eq!(alone(&index).definition(&print.symbol), None);
    assert_eq!(
        alone(&index).describe(&print.symbol, SOURCE).unwrap(),
        "fn print<T>(a: T) -> Void"
    );
}

#[test]
fn a_parameter_belongs_to_its_own_function() {
    let source = "f(x: F64, y: F64) { x }\ng(x: F64, y: F64) { x + x }\n";
    let index = index(source);
    let in_f = index.name_at(byte(source, "x", 1)).unwrap();
    let in_g = index.name_at(byte(source, "x", 3)).unwrap();
    assert_eq!(index.uses(&in_f.symbol).len(), 2);
    assert_eq!(index.uses(&in_g.symbol).len(), 3);
    // The same for the `a` of 2 functions that take 1 value, which has no
    // name in the head to count.
    let source = "f F64 { a }\ng F64 { a + a }\n";
    let index = self::index(source);
    let in_f = index.name_at(byte(source, "a", 0)).unwrap();
    let in_g = index.name_at(byte(source, "a", 1)).unwrap();
    assert_eq!(index.uses(&in_f.symbol).len(), 1);
    assert_eq!(index.uses(&in_g.symbol).len(), 2);
}

/// No keyword marks the next function. A body with no `}` yet ends in
/// front of the next line that starts no further right than its head and
/// reads like the head of a function.
#[test]
fn a_body_with_no_end_stops_in_front_of_the_next_function() {
    let source = "area F64 {\n    a * 2\n\nmain {\n    print(area(1))\n}\n\nPoint { x: F64 }\n";
    let index = index(source);
    let names: Vec<_> = index.functions.iter().map(|item| &item.name).collect();
    assert_eq!(names, ["area", "main"]);
    assert_eq!(index.structs.len(), 1);
    assert_eq!(
        marked(&index, source, Role::Function),
        ["area", "main", "print", "area"]
    );
    let area = Symbol::Function("area".to_string());
    assert_eq!(
        alone(&index).describe(&area, source).unwrap(),
        "area F64 -> F64"
    );

    // The `}` of the block of methods closes `sum` by the count of the
    // braces. The head of `double` still ends it, by its place in the line.
    let methods = "Point { x: F64 y: F64 }\n\nPoint {\n    sum {\n        x + y\n\n    double {\n        2 * sum\n    }\n}\n\nmain {\n}\n";
    let index = self::index(methods);
    let owners: Vec<_> = index
        .functions
        .iter()
        .map(|item| (item.name.as_str(), item.owner.is_some()))
        .collect();
    assert_eq!(owners, [("sum", true), ("double", true), ("main", false)]);
    assert_eq!(
        alone(&index)
            .describe(&method("Point", "double"), methods)
            .unwrap(),
        "double -> F64"
    );
}

#[test]
fn what_a_function_gives_is_read_from_its_body() {
    let source = "far F64 { near(a) + 1 }
near F64 { a * 2 }
count_down F64 { if a <= 0 { 0 } else { count_down(a - 1) } }
nothing F64 { print(a) }
written F64 -> F64 { a }
shout F64 { print(if a < 0 { 0 } else { a }) }
";
    let index = index(source);
    let describe = |name: &str| {
        let symbol = Symbol::Function(name.to_string());
        alone(&index).describe(&symbol, source).unwrap()
    };
    // `near` stands below the function that calls it.
    assert_eq!(describe("far"), "far F64 -> F64");
    assert_eq!(describe("near"), "near F64 -> F64");
    // The block that does not call the function again says what it gives.
    assert_eq!(describe("count_down"), "count_down F64 -> I64");
    assert_eq!(describe("nothing"), "nothing F64");
    assert_eq!(describe("written"), "written F64 -> F64");
    // The `if` is a value of the call, and `print` gives nothing.
    assert_eq!(describe("shout"), "shout F64");
    let written: Vec<_> = index.functions.iter().map(|item| item.written).collect();
    assert_eq!(written, [false, false, false, false, true, false]);
}

#[test]
fn the_pieces_of_a_struct_get_their_roles() {
    let index = index(POINT);
    // No keyword starts the block of methods, and none a new name.
    assert_eq!(marked(&index, POINT, Role::Keyword), ["self"]);
    // The names behind a dot in `main`, and the bare ones in the methods.
    let fields = marked(&index, POINT, Role::Field);
    assert_eq!(fields.len(), 23, "{fields:?}");
    assert_eq!(fields[fields.len() - 4..], ["from", "x", "to", "y"]);
    assert_eq!(
        marked(&index, POINT, Role::Variable),
        ["line", "p", "line", "p", "p", "p"]
    );
    // The `a` of `grow` and of `with_x`. Their heads have only its type.
    assert_eq!(marked(&index, POINT, Role::Parameter), ["a", "a"]);
    let types = marked(&index, POINT, Role::Type);
    assert_eq!(types.iter().filter(|name| **name == "Point").count(), 8);
    assert_eq!(types.iter().filter(|name| **name == "Line").count(), 2);
    // A function called by its bare name, and a method called behind a dot
    // with no `()`.
    assert_eq!(
        marked(&index, POINT, Role::Function),
        [
            "sum", "grow", "sum", "with_x", "corner", "main", "corner", "sum", "grow", "print",
            "corner", "with_x"
        ]
    );
}

#[test]
fn a_name_behind_a_dot_leads_to_its_struct() {
    let index = index(POINT);
    // `line.from` in `main`: the type of `line` comes from `corner`, which
    // is called by its bare name.
    assert_eq!(
        symbol(&index, POINT, "corner", 0),
        Symbol::Function("corner".to_string())
    );
    assert_eq!(symbol(&index, POINT, "from", 2), field("Line", "from"));
    // `p.x = p.sum`: `p` has its type written.
    assert_eq!(symbol(&index, POINT, "p.x", 0), local(4, "p"));
    assert_eq!(symbol(&index, POINT, "x = p.sum", 0), field("Point", "x"));
    assert_eq!(
        symbol(&index, POINT, "sum\n    p.grow", 0),
        method("Point", "sum")
    );
    // `corner.to.with_x(5).y`: each step has the type of the one before.
    assert_eq!(symbol(&index, POINT, "to.with_x", 0), field("Line", "to"));
    assert_eq!(
        symbol(&index, POINT, "with_x(5)", 0),
        method("Point", "with_x")
    );
    assert_eq!(symbol(&index, POINT, "y)\n}", 0), field("Point", "y"));
    // A bare name in a method is a field of its struct, a bare call a method.
    assert_eq!(symbol(&index, POINT, "x + y", 0), field("Point", "x"));
    assert_eq!(symbol(&index, POINT, "sum }", 0), method("Point", "sum"));

    let x = field("Point", "x");
    let defined = byte(POINT, "x: F64", 0);
    assert_eq!(
        alone(&index).definition(&x),
        Some((Home::Here, defined..defined + 1))
    );
    assert_eq!(alone(&index).describe(&x, POINT).unwrap(), "x: F64");
    // The field, 3 bare uses, 3 in struct values and 1 behind a dot.
    assert_eq!(index.uses(&x).len(), 8);
    assert_eq!(index.uses(&method("Point", "sum")).len(), 3);
    assert_eq!(
        alone(&index)
            .describe(&method("Point", "grow"), POINT)
            .unwrap(),
        "grow F64"
    );
}

#[test]
fn a_struct_and_a_local_say_what_they_are() {
    let index = index(POINT);
    let point = Symbol::Type(Ty::Struct("Point".to_string()));
    assert_eq!(
        alone(&index).describe(&point, POINT).unwrap(),
        "Point { x: F64 y: F64 }"
    );
    assert_eq!(alone(&index).definition(&point), Some((Home::Here, 0..5)));
    assert_eq!(index.uses(&point).len(), 8);
    assert_eq!(
        alone(&index).describe(&local(4, "line"), POINT).unwrap(),
        "line: Line"
    );
    assert_eq!(
        alone(&index).describe(&local(4, "p"), POINT).unwrap(),
        "p: Point"
    );
    assert_eq!(index.uses(&local(4, "p")).len(), 4);
}

#[test]
fn a_built_in_type_says_what_it_is() {
    let index = index(POINT);
    // The `F64` of the field `x: F64`.
    let real = symbol(&index, POINT, "F64 y", 0);
    assert_eq!(real, Symbol::Type(Ty::Real));
    assert_eq!(alone(&index).describe(&real, POINT).unwrap(), "F64");
    assert_eq!(
        Known::about(&real),
        Some("A built in real number, a 64 bit float.")
    );
    // It has no place in the source, so no jump and no rename.
    assert_eq!(alone(&index).definition(&real), None);
    // A struct and a function say what they are with their source.
    assert_eq!(Known::about(&symbol(&index, POINT, "Point", 0)), None);
    assert_eq!(Known::about(&symbol(&index, POINT, "corner", 0)), None);
}

#[test]
fn a_dot_offers_the_fields_and_the_methods() {
    let index = index(POINT);
    let behind = |text: &str, nth: usize| {
        let offers = alone(&index).offers(byte(POINT, text, nth) + text.len(), POINT);
        offers
            .into_iter()
            .map(|offer| (offer.label, offer.detail))
            .collect::<Vec<_>>()
    };
    let pair = |label: &str, detail: &str| (label.to_string(), detail.to_string());
    let of_point = [
        pair("x", "x: F64"),
        pair("y", "y: F64"),
        pair("sum", "sum -> F64"),
        pair("grow", "grow F64"),
        pair("with_x", "with_x F64 -> Point"),
    ];
    assert_eq!(behind("p.", 0), of_point);
    // In the middle of a name the list is the same, the editor filters it.
    assert_eq!(behind("p.su", 0), of_point);
    assert_eq!(behind("corner.to.", 0), of_point);
    assert_eq!(
        behind("line.", 0),
        [pair("from", "from: Point"), pair("to", "to: Point")]
    );
    // The dot of a number and a dot behind a `F64` offer nothing.
    let number = "main {\n    print(1.5)\n}\n";
    let numbers = self::index(number);
    assert!(
        alone(&numbers)
            .offers(byte(number, "1.", 0) + 2, number)
            .is_empty()
    );
    let real = "main {\n    a = 1\n    print(a.\n";
    let reals = self::index(real);
    assert!(
        alone(&reals)
            .offers(byte(real, "a.", 0) + 2, real)
            .is_empty()
    );
}

/// A function that takes 1 value has only the type in its head. The value
/// is `a`, and it is defined where the type stands.
const PAIR: &str = "double F64 { 2 * a }

Pair { a: F64 b: F64 }

Pair {
    scaled F64 { Pair { a: self.a * a b: b * a } }
    - Pair { Pair { a: self.a - a.a b: b - a.b } }
    first { a }
}
";

#[test]
fn a_function_that_takes_1_value_names_it_a() {
    let index = index(PAIR);
    let used = symbol(&index, PAIR, "a }", 0);
    assert_eq!(used, local(0, "a"));
    let head = byte(PAIR, "F64", 0);
    assert_eq!(
        alone(&index).definition(&used),
        Some((Home::Here, head..head + "F64".len()))
    );
    assert_eq!(alone(&index).describe(&used, PAIR).unwrap(), "a: F64");
    // The head has no name to count, the type there is a type.
    assert_eq!(index.uses(&used).len(), 1);
    assert_eq!(symbol(&index, PAIR, "F64 {", 0), Symbol::Type(Ty::Real));
    let double = Symbol::Function("double".to_string());
    assert_eq!(
        alone(&index).describe(&double, PAIR).unwrap(),
        "double F64 -> F64"
    );
    let offers = alone(&index).offers(byte(PAIR, "2 * a", 0), PAIR);
    assert_eq!(offers.last(), Some(&offer("a", "a: F64", OfferKind::Local)));

    // In a method the `a` hides a field of that name, like in C++. The
    // field is still there behind a dot, and bare in a method that takes
    // no value.
    assert_eq!(
        marked(&index, PAIR, Role::Parameter),
        ["a", "a", "a", "a", "a"]
    );
    assert_eq!(symbol(&index, PAIR, "a b: b * a", 0), local(1, "a"));
    assert_eq!(symbol(&index, PAIR, "a * a", 0), field("Pair", "a"));
    assert_eq!(symbol(&index, PAIR, "a.a", 0), local(2, "a"));
    assert_eq!(symbol(&index, PAIR, "a }\n}", 0), field("Pair", "a"));
    assert_eq!(
        alone(&index).describe(&local(2, "a"), PAIR).unwrap(),
        "a: Pair"
    );
    let describe = |name: &str| alone(&index).describe(&method("Pair", name), PAIR).unwrap();
    assert_eq!(describe("scaled"), "scaled F64 -> Pair");
    assert_eq!(describe("first"), "first -> F64");
    // The operator is a method of `Pair` too, with a `Pair` right of it.
    let minus = &index.functions[2];
    assert_eq!((minus.name.as_str(), minus.owner.is_some()), ("-", true));
    assert_eq!(minus.result, Some(Ty::Struct("Pair".to_string())));
}

/// No keyword tells a struct from its methods. A block is the methods when
/// a function starts in it before a field does.
#[test]
fn a_block_of_methods_is_known_by_what_it_holds() {
    let owners = |source: &str| {
        let index = index(source);
        let functions: Vec<_> = index
            .functions
            .iter()
            .map(|item| (item.name.clone(), item.owner.is_some()))
            .collect();
        (index.structs.len(), functions)
    };
    let pair = |name: &str, method: bool| (name.to_string(), method);
    // On 1 line, and with an operator as the first method.
    assert_eq!(
        owners("V { x: F64 }\nV { double { 2 * x } }\n"),
        (1, vec![pair("double", true)])
    );
    assert_eq!(
        owners("V { x: F64 }\nV {\n    + V { self }\n    twice { self + self }\n}\nmain {\n}\n"),
        (
            1,
            vec![pair("+", true), pair("twice", true), pair("main", false)]
        )
    );
    // A block with no `}` yet and no method yet takes nothing of the
    // function below it.
    assert_eq!(
        owners("V { x: F64 }\n\nV {\n    dou\n\nmain {\n}\n"),
        (2, vec![pair("main", false)])
    );
}

/// A body behind a `=` is read like one in `{ }`. It ends with its line,
/// so an operator at the start of the next line is the next method.
#[test]
fn a_body_behind_an_equals_sign_ends_with_its_line() {
    let source = "V { x: F64 y: F64 }\n\nV {\n    + V = V { x: x + a.x y: y + a.y }\n    - V = V {\n        x: x - a.x\n        y: y - a.y\n    }\n    - = V { x: -x y: -y }\n    size = x * x + y * y\n    twice -> V = self + self\n}\n\ndouble F64 = 2 * a\n\nmain {\n    print(double(1))\n}\n";
    let index = index(source);
    let heads = |index: &Index| {
        index
            .functions
            .iter()
            .map(|item| {
                let result = item.result.as_ref().map(|ty| ty.written());
                (item.name.clone(), item.owner.is_some(), result)
            })
            .collect::<Vec<_>>()
    };
    let head = |name: &str, method: bool, result: Option<&str>| {
        (name.to_string(), method, result.map(str::to_string))
    };
    assert_eq!(
        heads(&index),
        [
            head("+", true, Some("V")),
            head("-", true, Some("V")),
            head("-", true, Some("V")),
            head("size", true, Some("F64")),
            head("twice", true, Some("V")),
            head("double", false, Some("F64")),
            head("main", false, None),
        ]
    );
    let double = Symbol::Function("double".to_string());
    assert_eq!(
        alone(&index).describe(&double, source).unwrap(),
        "double F64 -> F64"
    );
    assert_eq!(
        alone(&index)
            .describe(&method("V", "size"), source)
            .unwrap(),
        "size -> F64"
    );
    // The `a` of each body is the parameter of its own method.
    assert_eq!(symbol(&index, source, "a.x y: y + a.y", 0), local(0, "a"));
    assert_eq!(symbol(&index, source, "a.x\n", 0), local(1, "a"));

    // A `=` with no value yet takes nothing of the method below it.
    let typed = "V { x: F64 }\n\nV {\n    double =\n    twice = x + x\n}\n";
    assert_eq!(
        heads(&self::index(typed)),
        [head("double", true, None), head("twice", true, Some("F64"))]
    );
    // A value with no `}` yet ends in front of the next method.
    let open = "V { x: F64 }\n\nV {\n    + V = V { x: x + a.x\n    - V = V { x: x - a.x }\n}\n";
    assert_eq!(
        heads(&self::index(open)),
        [head("+", true, Some("V")), head("-", true, Some("V"))]
    );
}

/// No statement ends with a `;`. A new value for a name gives nothing, so
/// a body that ends with one gives nothing. A `;` behind the last value
/// of a body drops it.
#[test]
fn a_statement_ends_with_its_line() {
    let source = "HALF = 0.5\nONE = HALF * 2\n\nPoint { x: F64 y: F64 }\n\nPoint {\n    move_by(dx: F64, dy: F64) {\n        x = x + dx\n        y = y + dy\n    }\n    moved F64 {\n        x = x + a\n        self\n    }\n    sum {\n        x + y;\n    }\n}\n";
    let index = index(source);
    let results: Vec<_> = index
        .functions
        .iter()
        .map(|item| (item.name.as_str(), item.result.as_ref().map(Ty::written)))
        .collect();
    assert_eq!(
        results,
        [
            ("move_by", None),
            ("moved", Some("Point".to_string())),
            ("sum", None)
        ]
    );
    let one = Symbol::Constant("ONE".to_string());
    assert_eq!(
        alone(&index).describe(&one, source).unwrap(),
        "ONE = HALF * 2"
    );
    assert_eq!(
        marked(&index, source, Role::Constant),
        ["HALF", "ONE", "HALF"]
    );
    assert_eq!(index.constants[1].ty, Some(Ty::Open(true)));
}

/// A name gets its first value with `=` and no word in front, and a new
/// value the same way. In a method a field of the struct takes the `=`.
#[test]
fn a_name_is_declared_by_its_first_value() {
    let source = "LIMIT = 10\n\nPoint { x: F64 y: F64 }\n\nPoint {\n    grow F64 {\n        x = x + a\n        twice = a + a\n        y = y + twice\n    }\n}\n\nmain {\n    total = 0\n    total = total + LIMIT\n    p: Point = Point { x: 1 y: 2 }\n    print(total + p.x)\n}\n";
    let index = index(source);
    let locals = |function: usize| {
        index.functions[function]
            .locals
            .iter()
            .map(|local| local.name.as_str())
            .collect::<Vec<_>>()
    };
    // `x` and `y` are fields of `Point`, no names of `grow`.
    assert_eq!(locals(0), ["a", "twice"]);
    assert_eq!(locals(1), ["total", "p"]);
    assert_eq!(
        marked(&index, source, Role::Variable),
        [
            "twice", "twice", "total", "total", "total", "p", "total", "p"
        ]
    );
    assert_eq!(symbol(&index, source, "x = x + a", 0), field("Point", "x"));
    let describe = |name: &str| alone(&index).describe(&local(1, name), source).unwrap();
    assert_eq!(describe("total"), "total: I64");
    assert_eq!(describe("p"), "p: Point");
    assert_eq!(index.uses(&local(1, "total")).len(), 4);
    // A name outside every function is a constant.
    assert_eq!(marked(&index, source, Role::Constant), ["LIMIT", "LIMIT"]);
    let limit = Symbol::Constant("LIMIT".to_string());
    assert_eq!(
        alone(&index).describe(&limit, source).unwrap(),
        "LIMIT = 10"
    );
    assert!(marked(&index, source, Role::Keyword).is_empty());
}

#[test]
fn the_fields_of_a_struct_are_read_with_no_comma() {
    let source = "Point {\n    x: F64\n    y: Point\n}\n";
    let index = index(source);
    let fields: Vec<_> = index.structs[0]
        .fields
        .iter()
        .map(|field| field.name.as_str())
        .collect();
    assert_eq!(fields, ["x", "y"]);
    assert_eq!(marked(&index, source, Role::Field), ["x", "y"]);
    assert_eq!(
        marked(&index, source, Role::Type),
        ["Point", "F64", "Point"]
    );
}

#[test]
fn a_struct_that_is_still_typed_keeps_its_names() {
    let source = "Point { x: F64 y: F64 }\n\nmain {\n    p = Point { x: 1 y: 2 }\n    print(p.\n";
    let index = index(source);
    let offers = alone(&index).offers(source.len() - 1, source);
    assert_eq!(labels(&offers), ["x", "y"]);
    assert_eq!(marked(&index, source, Role::Variable), ["p", "p"]);
}

#[test]
fn a_name_outside_a_function_is_a_constant() {
    let source = "HALF = 0.5\nSTART: F64 = HALF * 2\n\nmain {\n    print(HALF + START)\n}\n";
    let index = index(source);
    assert_eq!(
        marked(&index, source, Role::Constant),
        ["HALF", "START", "HALF", "HALF", "START"]
    );
    assert!(marked(&index, source, Role::Keyword).is_empty());
    let used = symbol(&index, source, "HALF + START", 0);
    assert_eq!(used, Symbol::Constant("HALF".to_string()));
    assert_eq!(alone(&index).definition(&used), Some((Home::Here, 0..4)));
    assert_eq!(alone(&index).describe(&used, source).unwrap(), "HALF = 0.5");
    assert_eq!(index.uses(&used).len(), 3);
    let start = Symbol::Constant("START".to_string());
    assert_eq!(
        alone(&index).describe(&start, source).unwrap(),
        "START: F64 = HALF * 2"
    );
    let offers = alone(&index).offers(byte(source, "HALF + START", 0), source);
    assert_eq!(
        offers.iter().find(|offer| offer.label == "HALF"),
        Some(&offer("HALF", "HALF = 0.5", OfferKind::Constant))
    );
    // A constant that is still typed keeps the one below it.
    let typed = "A = 1\nB = 2\n";
    let names = self::index(typed);
    assert_eq!(marked(&names, typed, Role::Constant), ["A", "B"]);
}

#[test]
fn an_if_is_read_for_its_names() {
    let source = "Point { x: F64 y: F64 }\n\npick(a: F64, b: F64) {\n    if a < b { Point { x: a y: b } } else if a == b { Point { x: 0 y: 0 } } else { Point { x: b y: a } }\n}\n";
    let index = index(source);
    assert_eq!(
        marked(&index, source, Role::Control),
        ["if", "else", "if", "else"]
    );
    // The `b` in front of the first `{` is a name, not the start of a
    // struct value.
    assert_eq!(
        marked(&index, source, Role::Parameter),
        ["a", "b", "a", "b", "a", "b", "a", "b", "b", "a"]
    );
    let types = marked(&index, source, Role::Type);
    assert_eq!(types.iter().filter(|name| **name == "Point").count(), 4);
    // The blocks of the `if` say what the function gives.
    let pick = Symbol::Function("pick".to_string());
    assert_eq!(
        alone(&index).describe(&pick, source).unwrap(),
        "pick(a: F64, b: F64) -> Point"
    );
}

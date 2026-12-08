use super::{
    index::{Index, Role, Symbol, Ty},
    known::{Home, Known, Offer, OfferKind, offer},
    shelf::books,
};
use crate::{error::Origin, lexer::scan};

const SOURCE: &str = "// area\narea(width: R, height: R) {\n    width * height\n}\n\nmain {\n    print(area(3, 4));\n}\n";

const POINT: &str = "Point { x: R, y: R }
Line { from: Point, to: Point }

impl Point {
    sum { x + y }
    grow(by: R) { x = x + by; y = self.y + sum; }
    with_x(x: R) { Point { x: x, y: y } }
}

corner { Line { from: Point { x: 1, y: 2 }, to: Point { x: 3, y: 4 } } }

main {
    let line = corner;
    var p: Point = line.from;
    p.x = p.sum;
    p.grow(2);
    print(corner.to.with_x(5).y);
}
";

/// The index of a text with no standard library around it.
fn index(source: &str) -> Index {
    let scan = scan(source, Origin::Program);
    Index::new(&scan.tokens, &scan.comments, &[])
}

fn alone(index: &Index) -> Known<'_> {
    Known {
        index,
        library: &[],
    }
}

/// The index of a text as the server reads it, with the standard library.
fn full(source: &str) -> Index {
    let scan = scan(source, Origin::Program);
    Index::new(&scan.tokens, &scan.comments, books())
}

fn known(index: &Index) -> Known<'_> {
    Known {
        index,
        library: books(),
    }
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
    assert_eq!(marked(&index, SOURCE, Role::Type), ["R", "R"]);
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
        "area(width: R, height: R) -> R"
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
        "width: R"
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
        "print(value: R)"
    );
}

#[test]
fn a_parameter_belongs_to_its_own_function() {
    let source = "f(x: R) { x }\ng(x: R) { x + x }\n";
    let index = index(source);
    let in_f = index.name_at(byte(source, "x", 1)).unwrap();
    let in_g = index.name_at(byte(source, "x", 3)).unwrap();
    assert_eq!(index.uses(&in_f.symbol).len(), 2);
    assert_eq!(index.uses(&in_g.symbol).len(), 3);
}

#[test]
fn a_source_that_does_not_parse_still_has_its_names() {
    let source = "area(width: R) {\n    wid\n}\n\nmain {\n    print(ar\n";
    let index = index(source);
    let in_area = alone(&index).offers(byte(source, "wid\n", 0) + 3, source);
    assert_eq!(
        labels(&in_area),
        [
            "print", "impl", "let", "var", "if", "else", "R", "area", "main", "width"
        ]
    );
    let in_main = alone(&index).offers(source.len(), source);
    assert!(in_main.iter().all(|offer| offer.label != "width"));
    assert_eq!(
        in_main.iter().find(|offer| offer.label == "area"),
        Some(&offer("area", "area(width: R)", OfferKind::Function))
    );
}

/// No keyword marks the next function. A body with no `}` yet ends in
/// front of the next line that starts no further right than its head and
/// reads like the head of a function.
#[test]
fn a_body_with_no_end_stops_in_front_of_the_next_function() {
    let source =
        "area(width: R) {\n    width * 2\n\nmain {\n    print(area(1));\n}\n\nPoint { x: R }\n";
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
        "area(width: R) -> R"
    );

    // The `}` of the `impl` closes `sum` by the count of the braces. The
    // head of `double` still ends it, by its place in the line.
    let methods = "Point { x: R, y: R }\n\nimpl Point {\n    sum {\n        x + y\n\n    double {\n        2 * sum\n    }\n}\n\nmain {\n}\n";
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
        "double -> R"
    );
}

#[test]
fn what_a_function_gives_is_read_from_its_body() {
    let source = "far(x: R) { near(x) + 1 }
near(x: R) { x * 2 }
count_down(n: R) { if n <= 0 { 0 } else { count_down(n - 1) } }
nothing(x: R) { print(x); }
written(x: R) -> R { x }
shout(x: R) { print(if x < 0 { 0 } else { x }) }
";
    let index = index(source);
    let describe = |name: &str| {
        let symbol = Symbol::Function(name.to_string());
        alone(&index).describe(&symbol, source).unwrap()
    };
    // `near` stands below the function that calls it.
    assert_eq!(describe("far"), "far(x: R) -> R");
    assert_eq!(describe("near"), "near(x: R) -> R");
    // The block that does not call the function again says what it gives.
    assert_eq!(describe("count_down"), "count_down(n: R) -> R");
    assert_eq!(describe("nothing"), "nothing(x: R)");
    assert_eq!(describe("written"), "written(x: R) -> R");
    // The `if` is a value of the call, and `print` gives nothing.
    assert_eq!(describe("shout"), "shout(x: R)");
    let written: Vec<_> = index.functions.iter().map(|item| item.written).collect();
    assert_eq!(written, [false, false, false, false, true, false]);
}

#[test]
fn the_pieces_of_a_struct_get_their_roles() {
    let index = index(POINT);
    assert_eq!(
        marked(&index, POINT, Role::Keyword),
        ["impl", "self", "let", "var"]
    );
    // The names behind a dot in `main`, and the bare ones in the methods.
    let fields = marked(&index, POINT, Role::Field);
    assert_eq!(fields.len(), 23, "{fields:?}");
    assert_eq!(fields[fields.len() - 4..], ["from", "x", "to", "y"]);
    assert_eq!(
        marked(&index, POINT, Role::Variable),
        ["line", "p", "line", "p", "p", "p"]
    );
    // A parameter with the name of a field hides the field, like in C++.
    assert_eq!(
        marked(&index, POINT, Role::Parameter),
        ["by", "by", "x", "x"]
    );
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
        symbol(&index, POINT, "corner;", 0),
        Symbol::Function("corner".to_string())
    );
    assert_eq!(symbol(&index, POINT, "from", 2), field("Line", "from"));
    // `p.x = p.sum`: `p` has its type written.
    assert_eq!(symbol(&index, POINT, "p.x", 0), local(4, "p"));
    assert_eq!(symbol(&index, POINT, "x = p.sum", 0), field("Point", "x"));
    assert_eq!(
        symbol(&index, POINT, "sum;\n    p.grow", 0),
        method("Point", "sum")
    );
    // `corner.to.with_x(5).y`: each step has the type of the one before.
    assert_eq!(symbol(&index, POINT, "to.with_x", 0), field("Line", "to"));
    assert_eq!(
        symbol(&index, POINT, "with_x(5)", 0),
        method("Point", "with_x")
    );
    assert_eq!(symbol(&index, POINT, "y);\n}", 0), field("Point", "y"));
    // A bare name in a method is a field of its struct, a bare call a method.
    assert_eq!(symbol(&index, POINT, "x + y", 0), field("Point", "x"));
    assert_eq!(symbol(&index, POINT, "sum; }", 0), method("Point", "sum"));

    let x = field("Point", "x");
    let defined = byte(POINT, "x: R", 0);
    assert_eq!(
        alone(&index).definition(&x),
        Some((Home::Here, defined..defined + 1))
    );
    assert_eq!(alone(&index).describe(&x, POINT).unwrap(), "x: R");
    // The field, 3 bare uses, 3 in struct values and 1 behind a dot.
    // The `x` of `with_x(x: R)` and its use are a parameter.
    assert_eq!(index.uses(&x).len(), 8);
    assert_eq!(index.uses(&method("Point", "sum")).len(), 3);
    assert_eq!(
        alone(&index)
            .describe(&method("Point", "grow"), POINT)
            .unwrap(),
        "grow(by: R)"
    );
}

#[test]
fn a_struct_and_a_local_say_what_they_are() {
    let index = index(POINT);
    let point = Symbol::Type(Ty::Struct("Point".to_string()));
    assert_eq!(
        alone(&index).describe(&point, POINT).unwrap(),
        "Point { x: R, y: R }"
    );
    assert_eq!(alone(&index).definition(&point), Some((Home::Here, 0..5)));
    assert_eq!(index.uses(&point).len(), 8);
    assert_eq!(
        alone(&index).describe(&local(4, "line"), POINT).unwrap(),
        "let line: Line"
    );
    assert_eq!(
        alone(&index).describe(&local(4, "p"), POINT).unwrap(),
        "var p: Point"
    );
    assert_eq!(index.uses(&local(4, "p")).len(), 4);
}

#[test]
fn a_built_in_type_says_what_it_is() {
    let index = index(POINT);
    // The `R` of the field `x: R`.
    let real = symbol(&index, POINT, "R, y", 0);
    assert_eq!(real, Symbol::Type(Ty::Real));
    assert_eq!(alone(&index).describe(&real, POINT).unwrap(), "R");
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
        pair("x", "x: R"),
        pair("y", "y: R"),
        pair("sum", "sum -> R"),
        pair("grow", "grow(by: R)"),
        pair("with_x", "with_x(x: R) -> Point"),
    ];
    assert_eq!(behind("p.", 0), of_point);
    // In the middle of a name the list is the same, the editor filters it.
    assert_eq!(behind("p.su", 0), of_point);
    assert_eq!(behind("corner.to.", 0), of_point);
    assert_eq!(
        behind("line.", 0),
        [pair("from", "from: Point"), pair("to", "to: Point")]
    );
    // The dot of a number and a dot behind a `R` offer nothing.
    let number = "main {\n    print(1.5);\n}\n";
    let numbers = self::index(number);
    assert!(
        alone(&numbers)
            .offers(byte(number, "1.", 0) + 2, number)
            .is_empty()
    );
    let real = "main {\n    let a = 1;\n    print(a.\n";
    let reals = self::index(real);
    assert!(
        alone(&reals)
            .offers(byte(real, "a.", 0) + 2, real)
            .is_empty()
    );
}

#[test]
fn a_method_offers_what_it_can_name_by_itself() {
    let index = index(POINT);
    let inside = alone(&index).offers(byte(POINT, "x + y", 0), POINT);
    assert_eq!(
        labels(&inside),
        [
            "print", "impl", "let", "var", "if", "else", "R", "Point", "Line", "corner", "main",
            "self", "x", "y", "sum", "grow", "with_x"
        ]
    );
    // In `main` a `let` counts only below its own line.
    let before = alone(&index).offers(byte(POINT, "var p", 0), POINT);
    let before = labels(&before).join(" ");
    assert!(before.ends_with("corner main line"), "{before}");
    let after = alone(&index).offers(byte(POINT, "print(corner", 0), POINT);
    let after = labels(&after).join(" ");
    assert!(after.ends_with("corner main line p"), "{after}");
}

#[test]
fn a_struct_that_is_still_typed_keeps_its_names() {
    let source =
        "Point { x: R, y: R }\n\nmain {\n    let p = Point { x: 1, y: 2 };\n    print(p.\n";
    let index = index(source);
    let offers = alone(&index).offers(source.len() - 1, source);
    assert_eq!(labels(&offers), ["x", "y"]);
    assert_eq!(marked(&index, source, Role::Variable), ["p", "p"]);
}

#[test]
fn a_let_outside_a_function_is_a_constant() {
    let source =
        "let HALF = 0.5;\nlet START: R = HALF * 2;\n\nmain {\n    print(HALF + START);\n}\n";
    let index = index(source);
    assert_eq!(
        marked(&index, source, Role::Constant),
        ["HALF", "START", "HALF", "HALF", "START"]
    );
    assert_eq!(marked(&index, source, Role::Keyword), ["let", "let"]);
    let used = symbol(&index, source, "HALF + START", 0);
    assert_eq!(used, Symbol::Constant("HALF".to_string()));
    assert_eq!(alone(&index).definition(&used), Some((Home::Here, 4..8)));
    assert_eq!(
        alone(&index).describe(&used, source).unwrap(),
        "let HALF = 0.5"
    );
    assert_eq!(index.uses(&used).len(), 3);
    let start = Symbol::Constant("START".to_string());
    assert_eq!(
        alone(&index).describe(&start, source).unwrap(),
        "let START: R = HALF * 2"
    );
    let offers = alone(&index).offers(byte(source, "HALF + START", 0), source);
    assert_eq!(
        offers.iter().find(|offer| offer.label == "HALF"),
        Some(&offer("HALF", "let HALF = 0.5", OfferKind::Constant))
    );
    // A constant that is still typed keeps the one below it.
    let typed = "let A = 1\nlet B = 2;\n";
    let names = self::index(typed);
    assert_eq!(marked(&names, typed, Role::Constant), ["A", "B"]);
}

#[test]
fn an_if_is_read_for_its_names() {
    let source = "Point { x: R, y: R }\n\npick(a: R, b: R) {\n    if a < b { Point { x: a, y: b } } else if a == b { Point { x: 0, y: 0 } } else { Point { x: b, y: a } }\n}\n";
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
        "pick(a: R, b: R) -> Point"
    );
}

/// A struct with signs, and a number left of it.
const VECTOR: &str = "V { x: R, y: R }

impl V {
    +(o: V) { V { x: x + o.x, y: y + o.y } }
    *(k: R) { V { x: x * k, y: y * k } }
    *(o: V) { x * o.x + y * o.y }
    - { V { x: -x, y: -y } }
    size { self * self }
}

impl R {
    *(v: V) { v * self }
}

main {
    let a = V { x: 1, y: 2 };
    let sum = a + a;
    let dot = a * a;
    let scaled = a * 2;
    let left = 2 * a;
    let turned = -a;
    let mixed = -a + a * 2 * (dot + 1);
    print(sum.size);
}
";

#[test]
fn a_sign_gives_the_type_of_its_method() {
    let index = index(VECTOR);
    // `main` is the 7th function, after the 5 methods of `V` and the 1 of `R`.
    let describe = |name: &str| alone(&index).describe(&local(6, name), VECTOR).unwrap();
    assert_eq!(describe("sum"), "let sum: V");
    assert_eq!(describe("dot"), "let dot: R");
    assert_eq!(describe("scaled"), "let scaled: V");
    assert_eq!(describe("left"), "let left: V");
    assert_eq!(describe("turned"), "let turned: V");
    assert_eq!(describe("mixed"), "let mixed: V");
    assert_eq!(symbol(&index, VECTOR, "size);", 0), method("V", "size"));
    // In a method of `R` the `self` is a number, and a sign is no name.
    assert_eq!(
        marked(&index, VECTOR, Role::Function),
        ["size", "main", "print", "size"]
    );
}

#[test]
fn a_bare_call_in_a_method_is_the_function_when_only_its_count_fits() {
    let source = "Wrap { v: R }\n\ndouble(x: R) { 2 * x }\n\nimpl Wrap {\n    double { double(v) }\n    twice { double }\n}\n";
    let index = index(source);
    assert_eq!(
        symbol(&index, source, "double(v)", 0),
        Symbol::Function("double".to_string())
    );
    assert_eq!(
        symbol(&index, source, "double }", 0),
        method("Wrap", "double")
    );
}

const COMPLEX: &str = "main {
    let z = 3 + 4i;
    let w = z^2 / (1 - 2i) + I;
    print(z.abs + 2 * PI);
    print(sin(1) + w.r);
}
";

#[test]
fn a_name_of_the_standard_library_is_known() {
    let index = full(COMPLEX);
    let known = known(&index);
    let text_of = |home: Home| match home {
        Home::Here => COMPLEX,
        Home::Library(at) => books()[at].text,
    };
    // Where a symbol is defined, as the text of its name there.
    let defined = |symbol: &Symbol| {
        let (home, bytes) = known.definition(symbol).unwrap();
        (home, &text_of(home)[bytes])
    };

    let pi = symbol(&index, COMPLEX, "PI", 0);
    assert_eq!(pi, Symbol::Constant("PI".to_string()));
    assert_eq!(defined(&pi), (Home::Library(0), "PI"));
    assert_eq!(
        known.describe(&pi, COMPLEX).unwrap(),
        "let PI = 3.141592653589793"
    );
    let unit = symbol(&index, COMPLEX, "I;", 0);
    assert_eq!(defined(&unit), (Home::Library(2), "I"));
    assert_eq!(known.describe(&unit, COMPLEX).unwrap(), "let I = 1i");
    assert_eq!(marked(&index, COMPLEX, Role::Constant), ["I", "PI"]);
    assert_eq!(
        marked(&index, COMPLEX, Role::Number),
        ["3", "4i", "2", "1", "2i", "2", "1"]
    );

    // A sign of the library gives its type to the `let`.
    assert_eq!(known.describe(&local(0, "z"), COMPLEX).unwrap(), "let z: C");
    assert_eq!(known.describe(&local(0, "w"), COMPLEX).unwrap(), "let w: C");
    let abs = symbol(&index, COMPLEX, "abs", 0);
    assert_eq!(abs, method("C", "abs"));
    assert_eq!(defined(&abs), (Home::Library(2), "abs"));
    assert_eq!(known.describe(&abs, COMPLEX).unwrap(), "abs -> R");
    let part = symbol(&index, COMPLEX, "r);", 0);
    assert_eq!(part, field("C", "r"));
    assert_eq!(defined(&part), (Home::Library(2), "r"));
    let sin = symbol(&index, COMPLEX, "sin", 0);
    assert_eq!(defined(&sin), (Home::Library(1), "sin"));
    assert_eq!(known.describe(&sin, COMPLEX).unwrap(), "sin(x: R) -> R");

    let behind = known.offers(byte(COMPLEX, "z.", 0) + 2, COMPLEX);
    assert_eq!(
        labels(&behind),
        [
            "r", "i", "conj", "abs", "arg", "exp", "log", "whole", "formula"
        ]
    );
    let anywhere = known.offers(byte(COMPLEX, "print", 0), COMPLEX);
    assert_eq!(
        labels(&anywhere),
        [
            "print", "impl", "let", "var", "if", "else", "R", "PI", "sin", "cos", "exp", "log",
            "atan2", "sqrt", "floor", "C", "I", "main", "z", "w"
        ]
    );
}

/// Inside the method `exp` of `C` the call `exp(r)` is the function of the
/// C library: the method takes no value. No method of the library has its
/// result written, each is read from its body.
#[test]
fn the_standard_library_reads_its_own_names() {
    let complex = &books()[2];
    let call = symbol(&complex.index, complex.text, "exp(r)", 0);
    assert_eq!(call, Symbol::Function("exp".to_string()));
    let (home, _) = Known {
        index: &complex.index,
        library: books(),
    }
    .definition(&call)
    .unwrap();
    assert_eq!(home, Home::Library(1));
    assert_eq!(
        symbol(&complex.index, complex.text, "whole(power) }", 0),
        method("C", "whole")
    );
    let known = Known {
        index: &complex.index,
        library: books(),
    };
    let describe = |name: &str| known.describe(&method("C", name), complex.text).unwrap();
    assert_eq!(describe("conj"), "conj -> C");
    assert_eq!(describe("arg"), "arg -> R");
    assert_eq!(describe("exp"), "exp -> C");
    assert_eq!(describe("log"), "log -> C");
    // `whole` calls itself, and `formula` calls methods below and above it.
    assert_eq!(describe("whole"), "whole(power: R) -> C");
    assert_eq!(describe("formula"), "formula(power: C) -> C");
    // The signs too: every one of them gives a `C`.
    let signs = complex
        .index
        .functions
        .iter()
        .filter(|item| item.name.len() == 1)
        .map(|item| item.result.as_ref().map(Ty::name))
        .collect::<Vec<_>>();
    assert_eq!(signs.len(), 16);
    assert!(signs.iter().all(|result| *result == Some("C")), "{signs:?}");
}

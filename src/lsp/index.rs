//! What the names of a source mean, read from its tokens alone. A source
//! that does not parse yet, like a line the user is typing, still has its
//! colors, its completions and its jumps this way.

use std::ops::Range;

use super::walk::read;
use crate::{ast::REAL, check::PRINT, lexer::Token};

const PRINT_HEADER: &str = "fn print(value: R)";
/// The words a piece of code can start with.
const WORDS: [&str; 5] = ["fn", "struct", "impl", "let", "var"];
const SELF: &str = "self";

/// What a piece of the source is, each with its own color.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Role {
    Keyword,
    Number,
    Type,
    Function,
    Parameter,
    Comment,
    Variable,
    Field,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Symbol {
    /// A function outside every `impl` block by its name, `print` too.
    Function(String),
    /// A type where its name is written: a struct, or a built in one.
    Type(Ty),
    Field {
        owner: String,
        name: String,
    },
    Method {
        owner: String,
        name: String,
    },
    /// A parameter, a `let` or a `var`, by the place of its function in
    /// the list of functions.
    Local {
        function: usize,
        name: String,
    },
}

/// The type of a value, as far as the tokens tell it.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Ty {
    Real,
    Struct(String),
}

impl Ty {
    fn name(&self) -> &str {
        match self {
            Self::Real => REAL,
            Self::Struct(name) => name,
        }
    }

    /// What a built in type is, in the words the hover of its name shows.
    /// A struct says what it is with its own source.
    fn about(&self) -> Option<&'static str> {
        match self {
            Self::Real => Some("A built in real number, a 64 bit float."),
            Self::Struct(_) => None,
        }
    }
}

/// A place where a symbol is written.
pub struct Name {
    pub range: Range<usize>,
    pub symbol: Symbol,
}

pub struct Field {
    pub name: String,
    pub range: Range<usize>,
    pub ty: Option<Ty>,
}

pub struct Struct {
    pub name: String,
    /// The bytes of the name where the struct is defined.
    pub range: Range<usize>,
    /// The bytes from `struct` to the `}` that ends it.
    pub whole: Range<usize>,
    pub fields: Vec<Field>,
}

#[derive(Clone, Copy, PartialEq, Eq)]
pub enum LocalKind {
    Parameter,
    Constant,
    Variable,
}

pub struct Local {
    pub name: String,
    pub range: Range<usize>,
    pub ty: Option<Ty>,
    pub kind: LocalKind,
}

impl Local {
    /// The local as a line of code.
    fn describe(&self) -> String {
        let declared = declared(&self.name, self.ty.as_ref());
        match self.kind {
            LocalKind::Parameter => declared,
            LocalKind::Constant => format!("let {declared}"),
            LocalKind::Variable => format!("var {declared}"),
        }
    }
}

pub struct Function {
    pub name: String,
    /// The bytes of the name where the function is defined.
    pub range: Range<usize>,
    /// The bytes from `fn` to the last piece before the body.
    pub header: Range<usize>,
    /// The struct of the `impl` block a method stands in.
    pub owner: Option<String>,
    pub result: Option<Ty>,
    /// The parameters, then each `let` and `var` in the order of the source.
    pub locals: Vec<Local>,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum OfferKind {
    Function,
    Method,
    Struct,
    Field,
    Local,
    Keyword,
    Type,
}

/// A name the list of completions offers.
#[derive(Debug, PartialEq, Eq)]
pub struct Offer {
    pub label: String,
    pub detail: String,
    pub kind: OfferKind,
}

#[derive(Default)]
pub struct Index {
    pub structs: Vec<Struct>,
    pub functions: Vec<Function>,
    pub names: Vec<Name>,
    /// The colored pieces in the order of the source.
    pub marks: Vec<(Range<usize>, Role)>,
    /// The type in front of each `.` of a body, by the byte of the dot.
    pub dots: Vec<(usize, Option<Ty>)>,
}

impl Index {
    pub fn new(tokens: &[Token], comments: &[Range<usize>]) -> Self {
        let mut index = Self::default();
        read(tokens, &mut index);
        let comments = comments.iter().cloned().map(|range| (range, Role::Comment));
        index.marks.extend(comments);
        index.marks.sort_by_key(|(range, _)| range.start);
        index.names.sort_by_key(|name| name.range.start);
        index
    }

    pub fn name(&mut self, range: &Range<usize>, symbol: Symbol, role: Role) {
        self.names.push(Name {
            range: range.clone(),
            symbol,
        });
        self.marks.push((range.clone(), role));
    }

    /// A name that stands where a type is due.
    pub fn type_at(&mut self, name: &str, range: Range<usize>) -> Ty {
        let ty = if name == REAL {
            Ty::Real
        } else {
            Ty::Struct(name.to_string())
        };
        self.name(&range, Symbol::Type(ty.clone()), Role::Type);
        ty
    }

    pub fn structure(&self, name: &str) -> Option<&Struct> {
        self.structs.iter().find(|item| item.name == name)
    }

    pub fn field(&self, owner: &str, name: &str) -> Option<&Field> {
        let fields = &self.structure(owner)?.fields;
        fields.iter().find(|field| field.name == name)
    }

    pub fn method(&self, owner: &str, name: &str) -> Option<&Function> {
        self.functions
            .iter()
            .find(|function| function.owner.as_deref() == Some(owner) && function.name == name)
    }

    /// A function outside every `impl` block.
    pub fn free(&self, name: &str) -> Option<&Function> {
        self.functions
            .iter()
            .find(|function| function.owner.is_none() && function.name == name)
    }

    fn local(&self, function: usize, name: &str) -> Option<&Local> {
        let locals = &self.functions.get(function)?.locals;
        locals.iter().find(|local| local.name == name)
    }

    /// The name at a byte, also when the cursor stands right after it.
    pub fn name_at(&self, byte: usize) -> Option<&Name> {
        self.names
            .iter()
            .find(|name| name.range.start <= byte && byte <= name.range.end)
    }

    /// Where a symbol is defined. None for `print` and `R`, which are built
    /// in, and for a name the source does not define.
    pub fn definition(&self, symbol: &Symbol) -> Option<Range<usize>> {
        let range = match symbol {
            Symbol::Function(name) => &self.free(name)?.range,
            Symbol::Type(Ty::Struct(name)) => &self.structure(name)?.range,
            Symbol::Type(Ty::Real) => return None,
            Symbol::Field { owner, name } => &self.field(owner, name)?.range,
            Symbol::Method { owner, name } => &self.method(owner, name)?.range,
            Symbol::Local { function, name } => &self.local(*function, name)?.range,
        };
        Some(range.clone())
    }

    /// Every place a symbol is written, the one that defines it too.
    pub fn uses(&self, symbol: &Symbol) -> Vec<Range<usize>> {
        self.names
            .iter()
            .filter(|name| name.symbol == *symbol)
            .map(|name| name.range.clone())
            .collect()
    }

    /// What a symbol is, as a line of code.
    pub fn describe(&self, symbol: &Symbol, source: &str) -> Option<String> {
        let header = |function: &Function| source[function.header.clone()].to_string();
        match symbol {
            Symbol::Function(name) if name == PRINT => Some(PRINT_HEADER.to_string()),
            Symbol::Function(name) => self.free(name).map(header),
            Symbol::Method { owner, name } => self.method(owner, name).map(header),
            Symbol::Type(Ty::Struct(name)) => self
                .structure(name)
                .map(|item| source[item.whole.clone()].to_string()),
            Symbol::Type(ty @ Ty::Real) => Some(ty.name().to_string()),
            Symbol::Field { owner, name } => self
                .field(owner, name)
                .map(|field| declared(name, field.ty.as_ref())),
            Symbol::Local { function, name } => self.local(*function, name).map(Local::describe),
        }
    }

    /// What a symbol is in plain words, for a symbol that no line of the
    /// source explains: a built in type.
    pub fn about(symbol: &Symbol) -> Option<&'static str> {
        match symbol {
            Symbol::Type(ty) => ty.about(),
            Symbol::Function(_)
            | Symbol::Field { .. }
            | Symbol::Method { .. }
            | Symbol::Local { .. } => None,
        }
    }

    /// The names that can stand at a byte. Behind a `.` these are the
    /// fields and the methods of the struct in front of it. Anywhere else:
    /// the words of the language, every struct and function, and what the
    /// function the byte is in can name by itself.
    pub fn offers(&self, byte: usize, source: &str) -> Vec<Offer> {
        if let Some(dot) = dot_before(source, byte) {
            let known = self.dots.iter().find(|(at, _)| *at == dot);
            return match known {
                Some((_, Some(Ty::Struct(owner)))) => self.members(owner, source),
                // A dot inside a number or behind a value that is no struct.
                _ => Vec::new(),
            };
        }
        let mut offers = vec![offer(PRINT, PRINT_HEADER, OfferKind::Function)];
        offers.extend(WORDS.map(|word| offer(word, "", OfferKind::Keyword)));
        offers.push(offer(REAL, "", OfferKind::Type));
        for item in &self.structs {
            let detail = format!("struct {}", item.name);
            push_new(&mut offers, offer(&item.name, &detail, OfferKind::Struct));
        }
        for function in &self.functions {
            if function.owner.is_none() {
                let header = &source[function.header.clone()];
                push_new(
                    &mut offers,
                    offer(&function.name, header, OfferKind::Function),
                );
            }
        }
        // The function a byte is in is the last one that starts before it.
        let around = self
            .functions
            .iter()
            .rev()
            .find(|function| function.header.start <= byte);
        let Some(around) = around else {
            return offers;
        };
        if let Some(owner) = &around.owner {
            offers.push(offer(SELF, owner, OfferKind::Keyword));
            offers.extend(self.members(owner, source));
        }
        for local in &around.locals {
            // A `let` or a `var` counts from the end of its name on.
            if local.kind == LocalKind::Parameter || local.range.end < byte {
                offers.push(offer(&local.name, &local.describe(), OfferKind::Local));
            }
        }
        offers
    }

    /// The fields and the methods of a struct.
    fn members(&self, owner: &str, source: &str) -> Vec<Offer> {
        let fields = self.structure(owner).map(|item| item.fields.as_slice());
        let mut offers: Vec<Offer> = fields
            .unwrap_or_default()
            .iter()
            .map(|field| {
                let detail = declared(&field.name, field.ty.as_ref());
                offer(&field.name, &detail, OfferKind::Field)
            })
            .collect();
        for function in &self.functions {
            if function.owner.as_deref() == Some(owner) {
                let header = &source[function.header.clone()];
                offers.push(offer(&function.name, header, OfferKind::Method));
            }
        }
        offers
    }
}

/// A name with its type, when the type is known.
fn declared(name: &str, ty: Option<&Ty>) -> String {
    match ty {
        Some(ty) => format!("{name}: {}", ty.name()),
        None => name.to_string(),
    }
}

/// The byte of the `.` that the name at `byte` stands behind, if it does.
fn dot_before(source: &str, byte: usize) -> Option<usize> {
    let typed = |c: char| c.is_ascii_alphanumeric() || c == '_';
    let head = source.get(..byte)?.trim_end_matches(typed).trim_end();
    head.ends_with('.').then(|| head.len() - 1)
}

fn push_new(offers: &mut Vec<Offer>, new: Offer) {
    if offers.iter().all(|known| known.label != new.label) {
        offers.push(new);
    }
}

fn offer(label: &str, detail: &str, kind: OfferKind) -> Offer {
    Offer {
        label: label.to_string(),
        detail: detail.to_string(),
        kind,
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::lexer::scan;

    const SOURCE: &str = "// area\nfn area(width: R, height: R) -> R {\n    width * height\n}\n\nfn main() {\n    print(area(3, 4));\n}\n";

    const POINT: &str = "struct Point { x: R, y: R }
struct Line { from: Point, to: Point }

impl Point {
    fn sum() -> R { x + y }
    fn grow(by: R) { x = x + by; y = self.y + sum(); }
    fn with_x(x: R) -> Point { Point { x: x, y: y } }
}

fn corner() -> Line { Line { from: Point { x: 1, y: 2 }, to: Point { x: 3, y: 4 } } }

fn main() {
    let line = corner();
    var p: Point = line.from;
    p.x = p.sum();
    p.grow(2);
    print(corner().to.with_x(5).y);
}
";

    fn index(source: &str) -> Index {
        let scan = scan(source);
        Index::new(&scan.tokens, &scan.comments)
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

    #[test]
    fn every_piece_gets_its_role() {
        let index = index(SOURCE);
        assert_eq!(marked(&index, SOURCE, Role::Comment), ["// area"]);
        assert_eq!(marked(&index, SOURCE, Role::Keyword), ["fn", "fn"]);
        assert_eq!(marked(&index, SOURCE, Role::Type), ["R", "R", "R"]);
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
        assert_eq!(index.definition(&call.symbol), Some(defined..defined + 4));
        assert_eq!(
            index.describe(&call.symbol, SOURCE).unwrap(),
            "fn area(width: R, height: R) -> R"
        );
        assert_eq!(index.uses(&call.symbol).len(), 2);
    }

    #[test]
    fn a_use_of_a_parameter_leads_to_the_header() {
        let index = index(SOURCE);
        // The cursor right after the name still finds it.
        let used = index.name_at(byte(SOURCE, "width", 1) + 5).unwrap();
        let defined = byte(SOURCE, "width", 0);
        assert_eq!(index.definition(&used.symbol), Some(defined..defined + 5));
        assert_eq!(index.describe(&used.symbol, SOURCE).unwrap(), "width: R");
        assert_eq!(index.uses(&used.symbol).len(), 2);
    }

    #[test]
    fn print_is_built_in_and_has_no_place() {
        let index = index(SOURCE);
        let print = index.name_at(byte(SOURCE, "print", 0)).unwrap();
        assert_eq!(index.definition(&print.symbol), None);
        assert_eq!(
            index.describe(&print.symbol, SOURCE).unwrap(),
            "fn print(value: R)"
        );
    }

    #[test]
    fn a_parameter_belongs_to_its_own_function() {
        let source = "fn f(x: R) -> R { x }\nfn g(x: R) -> R { x + x }\n";
        let index = index(source);
        let in_f = index.name_at(byte(source, "x", 1)).unwrap();
        let in_g = index.name_at(byte(source, "x", 3)).unwrap();
        assert_eq!(index.uses(&in_f.symbol).len(), 2);
        assert_eq!(index.uses(&in_g.symbol).len(), 3);
    }

    #[test]
    fn a_source_that_does_not_parse_still_has_its_names() {
        let source = "fn area(width: R) -> R {\n    wid\n}\n\nfn main() {\n    print(ar\n";
        let index = index(source);
        let in_area = index.offers(byte(source, "wid\n", 0) + 3, source);
        assert_eq!(
            labels(&in_area),
            [
                "print", "fn", "struct", "impl", "let", "var", "R", "area", "main", "width"
            ]
        );
        let in_main = index.offers(source.len(), source);
        assert!(in_main.iter().all(|offer| offer.label != "width"));
        assert_eq!(
            in_main[7],
            offer("area", "fn area(width: R) -> R", OfferKind::Function)
        );
    }

    #[test]
    fn the_pieces_of_a_struct_get_their_roles() {
        let index = index(POINT);
        assert_eq!(
            marked(&index, POINT, Role::Keyword),
            [
                "struct", "struct", "impl", "fn", "fn", "self", "fn", "fn", "fn", "let", "var"
            ]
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
        assert_eq!(types.iter().filter(|name| **name == "Point").count(), 9);
        assert_eq!(types.iter().filter(|name| **name == "Line").count(), 3);
    }

    #[test]
    fn a_name_behind_a_dot_leads_to_its_struct() {
        let index = index(POINT);
        let field = |owner: &str, name: &str| Symbol::Field {
            owner: owner.to_string(),
            name: name.to_string(),
        };
        let method = |name: &str| Symbol::Method {
            owner: "Point".to_string(),
            name: name.to_string(),
        };
        // `line.from` in `main`: the type of `line` comes from `corner()`.
        assert_eq!(symbol(&index, POINT, "from", 2), field("Line", "from"));
        // `p.x = p.sum()`: `p` has its type written.
        assert_eq!(
            symbol(&index, POINT, "p.x", 0),
            Symbol::Local {
                function: 4,
                name: "p".to_string()
            }
        );
        assert_eq!(symbol(&index, POINT, "x = p.sum", 0), field("Point", "x"));
        assert_eq!(
            symbol(&index, POINT, "sum();\n    p.grow", 0),
            method("sum")
        );
        // `corner().to.with_x(5).y`: each step has the type of the one before.
        assert_eq!(symbol(&index, POINT, "to.with_x", 0), field("Line", "to"));
        assert_eq!(symbol(&index, POINT, "with_x(5)", 0), method("with_x"));
        assert_eq!(symbol(&index, POINT, "y);\n}", 0), field("Point", "y"));
        // A bare name in a method is a field of its struct, a bare call a method.
        assert_eq!(symbol(&index, POINT, "x + y", 0), field("Point", "x"));
        assert_eq!(symbol(&index, POINT, "sum(); }", 0), method("sum"));

        let x = field("Point", "x");
        let defined = byte(POINT, "x: R", 0);
        assert_eq!(index.definition(&x), Some(defined..defined + 1));
        assert_eq!(index.describe(&x, POINT).unwrap(), "x: R");
        // The field, 3 bare uses, 3 in struct values and 1 behind a dot.
        // The `x` of `with_x(x: R)` and its use are a parameter.
        assert_eq!(index.uses(&x).len(), 8);
        assert_eq!(index.uses(&method("sum")).len(), 3);
        assert_eq!(
            index.describe(&method("grow"), POINT).unwrap(),
            "fn grow(by: R)"
        );
    }

    #[test]
    fn a_struct_and_a_local_say_what_they_are() {
        let index = index(POINT);
        let point = Symbol::Type(Ty::Struct("Point".to_string()));
        assert_eq!(
            index.describe(&point, POINT).unwrap(),
            "struct Point { x: R, y: R }"
        );
        assert_eq!(index.definition(&point), Some(7..12));
        assert_eq!(index.uses(&point).len(), 9);
        let local = |name: &str| Symbol::Local {
            function: 4,
            name: name.to_string(),
        };
        assert_eq!(
            index.describe(&local("line"), POINT).unwrap(),
            "let line: Line"
        );
        assert_eq!(index.describe(&local("p"), POINT).unwrap(), "var p: Point");
        assert_eq!(index.uses(&local("p")).len(), 4);
    }

    #[test]
    fn a_built_in_type_says_what_it_is() {
        let index = index(POINT);
        // The `R` of the field `x: R`.
        let real = symbol(&index, POINT, "R, y", 0);
        assert_eq!(real, Symbol::Type(Ty::Real));
        assert_eq!(index.describe(&real, POINT).unwrap(), "R");
        assert_eq!(
            Index::about(&real),
            Some("A built in real number, a 64 bit float.")
        );
        // It has no place in the source, so no jump and no rename.
        assert_eq!(index.definition(&real), None);
        // A struct and a function say what they are with their source.
        assert_eq!(Index::about(&symbol(&index, POINT, "Point", 0)), None);
        assert_eq!(Index::about(&symbol(&index, POINT, "corner", 0)), None);
    }

    #[test]
    fn a_dot_offers_the_fields_and_the_methods() {
        let index = index(POINT);
        let behind = |text: &str, nth: usize| {
            let offers = index.offers(byte(POINT, text, nth) + text.len(), POINT);
            offers
                .into_iter()
                .map(|offer| (offer.label, offer.detail))
                .collect::<Vec<_>>()
        };
        let pair = |label: &str, detail: &str| (label.to_string(), detail.to_string());
        let of_point = [
            pair("x", "x: R"),
            pair("y", "y: R"),
            pair("sum", "fn sum() -> R"),
            pair("grow", "fn grow(by: R)"),
            pair("with_x", "fn with_x(x: R) -> Point"),
        ];
        assert_eq!(behind("p.", 0), of_point);
        // In the middle of a name the list is the same, the editor filters it.
        assert_eq!(behind("p.su", 0), of_point);
        assert_eq!(behind("corner().to.", 0), of_point);
        assert_eq!(
            behind("line.", 0),
            [pair("from", "from: Point"), pair("to", "to: Point")]
        );
        // The dot of a number and a dot behind a `R` offer nothing.
        let number = "fn main() {\n    print(1.5);\n}\n";
        let offers = self::index(number).offers(byte(number, "1.", 0) + 2, number);
        assert!(offers.is_empty());
        let real = "fn main() {\n    let a = 1;\n    print(a.\n";
        let offers = self::index(real).offers(byte(real, "a.", 0) + 2, real);
        assert!(offers.is_empty());
    }

    #[test]
    fn a_method_offers_what_it_can_name_by_itself() {
        let index = index(POINT);
        let inside = index.offers(byte(POINT, "x + y", 0), POINT);
        assert_eq!(
            labels(&inside),
            [
                "print", "fn", "struct", "impl", "let", "var", "R", "Point", "Line", "corner",
                "main", "self", "x", "y", "sum", "grow", "with_x"
            ]
        );
        // In `main` a `let` counts only below its own line.
        let before = labels(&index.offers(byte(POINT, "var p", 0), POINT)).join(" ");
        assert!(before.ends_with("corner main line"), "{before}");
        let after = labels(&index.offers(byte(POINT, "print(corner", 0), POINT)).join(" ");
        assert!(after.ends_with("corner main line p"), "{after}");
    }

    #[test]
    fn a_struct_that_is_still_typed_keeps_its_names() {
        let source = "struct Point { x: R, y: R }\n\nfn main() {\n    let p = Point { x: 1, y: 2 };\n    print(p.\n";
        let index = index(source);
        assert_eq!(labels(&index.offers(source.len() - 1, source)), ["x", "y"]);
        assert_eq!(marked(&index, source, Role::Variable), ["p", "p"]);
    }
}

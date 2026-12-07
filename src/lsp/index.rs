//! What the names of a source mean, read from its tokens alone. A source
//! that does not parse yet, like a line the user is typing, still has its
//! colors, its completions and its jumps this way.

use std::ops::Range;

use crate::{
    ast::REAL,
    check::PRINT,
    lexer::{Token, TokenKind},
};

const PRINT_HEADER: &str = "fn print(value: Real)";

/// What a piece of the source is, each with its own color.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Role {
    Keyword,
    Number,
    Type,
    Function,
    Parameter,
    Comment,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Symbol {
    /// A function by its name, `print` too.
    Function(String),
    /// A parameter of a function, by the place of the function in the
    /// list of functions.
    Parameter { function: usize, name: String },
}

/// A place where a symbol is written.
pub struct Name {
    pub range: Range<usize>,
    pub symbol: Symbol,
}

pub struct Parameter {
    pub name: String,
    pub range: Range<usize>,
}

pub struct Function {
    pub name: String,
    /// The bytes of the name where the function is defined.
    pub range: Range<usize>,
    /// The bytes from `fn` to the last piece before the body.
    pub header: Range<usize>,
    pub params: Vec<Parameter>,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum OfferKind {
    Function,
    Parameter,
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
    pub functions: Vec<Function>,
    pub names: Vec<Name>,
    /// The colored pieces in the order of the source.
    pub marks: Vec<(Range<usize>, Role)>,
}

impl Index {
    pub fn new(tokens: &[Token], comments: &[Range<usize>]) -> Self {
        let mut index = Self::default();
        // The function a token belongs to: the one of the last `fn`.
        let mut current = None;
        let mut in_header = false;
        for (at, token) in tokens.iter().enumerate() {
            let range = token.range.clone();
            match &token.kind {
                TokenKind::Fn => {
                    index.marks.push((range, Role::Keyword));
                    current = None;
                    in_header = true;
                    continue;
                }
                TokenKind::LeftBrace => {
                    in_header = false;
                    continue;
                }
                TokenKind::End => continue,
                TokenKind::Number(_) => index.marks.push((range.clone(), Role::Number)),
                TokenKind::Ident(name) => {
                    let before = at.checked_sub(1).map(|before| &tokens[before]);
                    let next = tokens.get(at + 1).map(|token| &token.kind);
                    if let Some(keyword) = before.filter(|before| before.kind == TokenKind::Fn) {
                        index.functions.push(Function {
                            name: name.clone(),
                            range: range.clone(),
                            header: keyword.range.start..range.end,
                            params: Vec::new(),
                        });
                        current = Some(index.functions.len() - 1);
                        index.name(&range, Symbol::Function(name.clone()), Role::Function);
                    } else if name == REAL {
                        index.marks.push((range.clone(), Role::Type));
                    } else if next == Some(&TokenKind::LeftParen) {
                        index.name(&range, Symbol::Function(name.clone()), Role::Function);
                    } else if let Some(function) = current {
                        index.parameter(function, name, &range, in_header, next);
                    }
                }
                _ => {}
            }
            if in_header && let Some(function) = current {
                index.functions[function].header.end = range.end;
            }
        }
        let comments = comments.iter().cloned().map(|range| (range, Role::Comment));
        index.marks.extend(comments);
        index.marks.sort_by_key(|(range, _)| range.start);
        index
    }

    fn name(&mut self, range: &Range<usize>, symbol: Symbol, role: Role) {
        self.names.push(Name {
            range: range.clone(),
            symbol,
        });
        self.marks.push((range.clone(), role));
    }

    /// A name that is no call: a parameter where it is defined, in the
    /// header before a `:`, or a use of one. A name that is neither has no
    /// meaning yet and no color.
    fn parameter(
        &mut self,
        function: usize,
        name: &str,
        range: &Range<usize>,
        in_header: bool,
        next: Option<&TokenKind>,
    ) {
        let params = &mut self.functions[function].params;
        if in_header && next == Some(&TokenKind::Colon) {
            params.push(Parameter {
                name: name.to_string(),
                range: range.clone(),
            });
        } else if !params.iter().any(|param| param.name == name) {
            return;
        }
        let symbol = Symbol::Parameter {
            function,
            name: name.to_string(),
        };
        self.name(range, symbol, Role::Parameter);
    }

    /// The name at a byte, also when the cursor stands right after it.
    pub fn name_at(&self, byte: usize) -> Option<&Name> {
        self.names
            .iter()
            .find(|name| name.range.start <= byte && byte <= name.range.end)
    }

    /// Where a symbol is defined. None for `print`, which is built in, and
    /// for a call of a function the source does not have.
    pub fn definition(&self, symbol: &Symbol) -> Option<Range<usize>> {
        match symbol {
            Symbol::Function(name) => self.function(name).map(|function| function.range.clone()),
            Symbol::Parameter { function, name } => self
                .functions
                .get(*function)?
                .params
                .iter()
                .find(|param| param.name == *name)
                .map(|param| param.range.clone()),
        }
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
        match symbol {
            Symbol::Function(name) if name == PRINT => Some(PRINT_HEADER.to_string()),
            Symbol::Function(name) => self
                .function(name)
                .map(|function| source[function.header.clone()].to_string()),
            Symbol::Parameter { name, .. } => Some(format!("{name}: {REAL}")),
        }
    }

    /// The names that can stand at a byte: every function, the parameters
    /// of the function the byte is in, and the words of the language.
    pub fn offers(&self, byte: usize, source: &str) -> Vec<Offer> {
        let mut offers = vec![
            offer(PRINT, PRINT_HEADER, OfferKind::Function),
            offer("fn", "", OfferKind::Keyword),
            offer(REAL, "", OfferKind::Type),
        ];
        for function in &self.functions {
            if offers.iter().all(|known| known.label != function.name) {
                let header = &source[function.header.clone()];
                offers.push(offer(&function.name, header, OfferKind::Function));
            }
        }
        // The function a byte is in is the last one that starts before it.
        let around = self
            .functions
            .iter()
            .rev()
            .find(|function| function.header.start <= byte);
        for param in around.iter().flat_map(|function| &function.params) {
            let detail = format!("{}: {REAL}", param.name);
            offers.push(offer(&param.name, &detail, OfferKind::Parameter));
        }
        offers
    }

    fn function(&self, name: &str) -> Option<&Function> {
        self.functions.iter().find(|function| function.name == name)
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

    const SOURCE: &str = "// area\nfn area(width: Real, height: Real) -> Real {\n    width * height\n}\n\nfn main() {\n    print(area(3, 4));\n}\n";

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

    #[test]
    fn every_piece_gets_its_role() {
        let index = index(SOURCE);
        assert_eq!(marked(&index, SOURCE, Role::Comment), ["// area"]);
        assert_eq!(marked(&index, SOURCE, Role::Keyword), ["fn", "fn"]);
        assert_eq!(marked(&index, SOURCE, Role::Type), ["Real", "Real", "Real"]);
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
            "fn area(width: Real, height: Real) -> Real"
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
        assert_eq!(index.describe(&used.symbol, SOURCE).unwrap(), "width: Real");
        assert_eq!(index.uses(&used.symbol).len(), 2);
    }

    #[test]
    fn print_is_built_in_and_has_no_place() {
        let index = index(SOURCE);
        let print = index.name_at(byte(SOURCE, "print", 0)).unwrap();
        assert_eq!(index.definition(&print.symbol), None);
        assert_eq!(
            index.describe(&print.symbol, SOURCE).unwrap(),
            "fn print(value: Real)"
        );
    }

    #[test]
    fn a_parameter_belongs_to_its_own_function() {
        let source = "fn f(x: Real) -> Real { x }\nfn g(x: Real) -> Real { x + x }\n";
        let index = index(source);
        let in_f = index.name_at(byte(source, "x", 1)).unwrap();
        let in_g = index.name_at(byte(source, "x", 3)).unwrap();
        assert_eq!(index.uses(&in_f.symbol).len(), 2);
        assert_eq!(index.uses(&in_g.symbol).len(), 3);
    }

    #[test]
    fn a_source_that_does_not_parse_still_has_its_names() {
        let source = "fn area(width: Real) -> Real {\n    wid\n}\n\nfn main() {\n    print(ar\n";
        let index = index(source);
        let in_area: Vec<_> = index
            .offers(byte(source, "wid\n", 0) + 3, source)
            .into_iter()
            .map(|offer| offer.label)
            .collect();
        assert_eq!(in_area, ["print", "fn", "Real", "area", "main", "width"]);
        let in_main = index.offers(source.len(), source);
        assert!(in_main.iter().all(|offer| offer.label != "width"));
        assert_eq!(
            in_main[3],
            offer("area", "fn area(width: Real) -> Real", OfferKind::Function)
        );
    }
}

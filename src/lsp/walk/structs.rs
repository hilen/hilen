//! The structs and the enums of a source, from their names on.

use super::{Items, ends_text};
use crate::{
    lexer::TokenKind,
    lsp::index::{Case, Field, Role, Struct, Symbol, Ty},
    names::starts_capital,
};

impl Items<'_> {
    /// A struct with a parent starts at `at`, like `Dog: Animal {`. A
    /// constant with a type has a `=` behind its type.
    pub(super) fn heads_child(&self, at: usize) -> bool {
        let colon = self.declared_end(at + 1);
        let parent = colon + 1;
        let Some(len) = self.type_len(parent) else {
            return false;
        };
        self.names_type(at)
            && self.kind(colon) == Some(&TokenKind::Colon)
            && self.kind(self.declared_end(parent + len)) == Some(&TokenKind::LeftBrace)
    }

    pub(super) fn structure(&mut self) {
        self.owner = None;
        let range = self.range(self.at);
        let Some(TokenKind::Ident(name)) = self.kind(self.at) else {
            self.at += 1;
            return;
        };
        self.at += 1;
        let symbol = Symbol::Type(Ty::Struct(name.clone()));
        self.index.name(&range, symbol, Role::Type);
        let (types, defaults) = self.declare();
        let parent = if self.kind(self.at) == Some(&TokenKind::Colon) {
            self.at += 1;
            self.type_name()
                .and_then(|ty| ty.owner().map(str::to_string))
        } else {
            None
        };
        let mut item = Struct {
            name: name.clone(),
            whole: range.clone(),
            range,
            types,
            defaults,
            parent,
            fields: Vec::new(),
            cases: Vec::new(),
        };
        if self.kind(self.at) == Some(&TokenKind::LeftBrace) {
            self.at += 1;
            loop {
                match (self.kind(self.at), self.kind(self.at + 1)) {
                    (Some(TokenKind::Ident(field)), Some(TokenKind::Colon)) => {
                        let range = self.range(self.at);
                        self.at += 2;
                        let symbol = Symbol::Field {
                            owner: name.clone(),
                            name: field.clone(),
                        };
                        self.index.name(&range, symbol, Role::Field);
                        let ty = self.type_name().map(|ty| match ty {
                            Ty::Of(name, mut args) if name == "Named" && args.len() == 1 => {
                                args.remove(0)
                            }
                            Ty::Struct(name) if name == "Flag" => Ty::Bool,
                            other => other,
                        });
                        item.fields.push(Field {
                            name: field.clone(),
                            range,
                            ty,
                        });
                    }
                    (Some(TokenKind::RightBrace), _) => {
                        item.whole.end = self.range(self.at).end;
                        self.at += 1;
                        break;
                    }
                    (kind, _) if ends_text(kind) => break,
                    // A struct with no `}` yet ends in front of the next
                    // function, struct or block of methods.
                    _ if self.heads_function(self.at, false) || self.heads_block(self.at) => break,
                    // A capital name with no `=` behind it is a case of an
                    // enum. A constant below an enum with no `}` yet has one.
                    (Some(TokenKind::Ident(case)), next)
                        if starts_capital(case) && next != Some(&TokenKind::Equals) =>
                    {
                        let case = self.case(name);
                        item.cases.push(case);
                    }
                    _ => self.at += 1,
                }
            }
        }
        self.index.structs.push(item);
    }

    /// A case of the enum `owner`, from its name on, with the types of its
    /// values in `()`.
    fn case(&mut self, owner: &str) -> Case {
        let range = self.range(self.at);
        let name = match self.kind(self.at) {
            Some(TokenKind::Ident(name)) => name.clone(),
            _ => String::new(),
        };
        self.at += 1;
        let symbol = Symbol::Case {
            owner: owner.to_string(),
            name: name.clone(),
        };
        self.index.name(&range, symbol, Role::Case);
        let mut data = Vec::new();
        if self.kind(self.at) == Some(&TokenKind::LeftParen) {
            self.at += 1;
            loop {
                match self.kind(self.at) {
                    Some(TokenKind::RightParen) => {
                        self.at += 1;
                        break;
                    }
                    Some(TokenKind::Ident(_)) => {
                        let before = self.at;
                        data.push(self.type_name());
                        if self.at == before {
                            break;
                        }
                    }
                    _ => break,
                }
            }
        }
        Case { name, range, data }
    }
}

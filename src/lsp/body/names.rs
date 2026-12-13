//! The names of a body: a struct value, a bare name, and the name behind
//! a `.`.

use std::mem::replace;

use super::Body;
use crate::{
    ast::{ANY, HEAP, PARAM, SECOND, TYPE_OF, WEAK},
    builtins::{SystemOp, TimeOp},
    check::RANDOM,
    lexer::TokenKind,
    lsp::{
        heads::{system_gives, time_gives},
        index::{Literal, LocalKind, Role, Symbol, Ty},
    },
};

/// The type of reflection a type is as a value.
const META_TYPE: &str = "Type";

impl Body<'_> {
    /// A struct value, like `Point { x: 3 y: 4 }`, from its name on.
    /// `library` is the library written in front of the name.
    pub(super) fn literal(&mut self, name: &str, library: Option<&str>) -> Option<Ty> {
        let range = self.range(self.at);
        let symbol = Symbol::Type(Ty::Struct(name.to_string()));
        let symbol = match library {
            Some(library) => Symbol::Of {
                library: library.to_string(),
                symbol: Box::new(symbol),
            },
            None => symbol,
        };
        self.index.name(&range, symbol, Role::Type);
        let open = self.range(self.at + 1).end;
        self.at += 2;
        let spaced = replace(&mut self.spaced, false);
        let blocks = self.tails.len();
        let mut values = Vec::new();
        let mut ends = Vec::new();
        let mut given = Vec::new();
        let close = loop {
            match (self.kind(self.at), self.kind(self.at + 1)) {
                // The `}` of an `if` that stands in the value of a field.
                (Some(TokenKind::RightBrace), _) if self.tails.len() > blocks => self.step(),
                (Some(TokenKind::RightBrace), _) => {
                    self.at += 1;
                    break self.range(self.at - 1).start;
                }
                (None | Some(TokenKind::Semicolon), _) => {
                    break self
                        .tokens
                        .get(self.at)
                        .map_or(usize::MAX, |token| token.range.start);
                }
                (Some(TokenKind::Ident(field)), Some(TokenKind::Colon)) => {
                    let range = self.range(self.at);
                    let symbol = Symbol::Field {
                        owner: name.to_string(),
                        name: field.clone(),
                    };
                    self.index.name(&range, symbol, Role::Field);
                    given.push((field.clone(), range.start));
                    self.at += 2;
                    let start = self.at;
                    let ty = self.expr();
                    if self.at > start {
                        ends.push(self.range(self.at - 1).end);
                    }
                    values.push((field.clone(), ty));
                }
                _ => self.step(),
            }
        };
        self.index.literals.push(Literal {
            name: name.to_string(),
            library: library.map(str::to_string),
            inside: open..close,
            ends,
            given,
        });
        self.spaced = spaced;
        // The values of a template struct tell its types.
        Some(self.known().valued(name, &values))
    }

    /// A bare name: a local, inside a method a field of its struct or a
    /// method of it, a constant, or a function. A method or a function
    /// that takes no value is called by its bare name. A name that is
    /// none of them has no meaning yet and no color.
    pub(super) fn variable(&mut self, name: &str) -> Option<Ty> {
        let range = self.range(self.at);
        self.at += 1;
        let local = self
            .function
            .and_then(|function| Some((function, self.index.local(function, name)?)));
        if let Some((function, local)) = local {
            let ty = local.ty.clone();
            let role = match local.kind {
                LocalKind::Parameter => Role::Parameter,
                LocalKind::Variable => Role::Variable,
            };
            let symbol = Symbol::Local {
                function,
                name: name.to_string(),
            };
            self.index.name(&range, symbol, role);
            return ty;
        }
        let receiver = self.owner();
        if let Some(owner) = self.owner_name() {
            if let Some((_, field)) = self.known().field(&owner, name) {
                let ty = field.ty.clone();
                let name = name.to_string();
                self.index
                    .name(&range, Symbol::Field { owner, name }, Role::Field);
                return ty;
            }
            // A function of the same name takes the name when only the
            // function takes no value.
            let known = self.known();
            let method = known
                .method(&owner, name)
                .filter(|(_, method)| method.params().count() == 0 || known.free(name).is_none());
            if let Some((_, method)) = method {
                let result = known.gives(method, receiver.as_ref(), &[], &[]);
                let name = name.to_string();
                self.index
                    .name(&range, Symbol::Method { owner, name }, Role::Function);
                return result;
            }
        }
        if let Some((_, constant)) = self.known().constant(name) {
            let ty = constant.ty.clone();
            self.index
                .name(&range, Symbol::Constant(name.to_string()), Role::Constant);
            return ty;
        }
        if let Some(owner) = self.case_owner(name) {
            let ty = self.known().case_type(&owner, name, &[]);
            let name = name.to_string();
            self.index
                .name(&range, Symbol::Case { owner, name }, Role::Case);
            return Some(ty);
        }
        if name == RANDOM {
            self.index
                .name(&range, Symbol::Function(name.to_string()), Role::Function);
            return Some(Ty::Real);
        }
        if let Some(op) = TimeOp::named(name) {
            self.index
                .name(&range, Symbol::Function(name.to_string()), Role::Function);
            return time_gives(op);
        }
        if let Some(op) = SystemOp::named(name) {
            self.index
                .name(&range, Symbol::Function(name.to_string()), Role::Function);
            return system_gives(op);
        }
        // The values of a function written in place.
        if name == PARAM || name == SECOND {
            self.index.marks.push((range, Role::Parameter));
            return None;
        }
        // The `.type` behind the name of a type gives a value of
        // reflection, a `Type`.
        if self.index.type_names.iter().any(|(known, _)| known == name) {
            let symbol = Symbol::TypeName(name.to_string());
            self.index.name(&range, symbol, Role::TypeParameter);
            self.type_word();
            return Some(Ty::Struct(META_TYPE.to_string()));
        }
        if let Some(ty) = self.type_named(name) {
            let role = if name == ANY {
                Role::TypeParameter
            } else {
                Role::Type
            };
            self.index.name(&range, Symbol::Type(ty), role);
            self.type_word();
            return Some(Ty::Struct(META_TYPE.to_string()));
        }
        let known = self.known();
        let (_, function) = known.free(name)?;
        let result = known.gives(function, None, &[], &[]);
        self.index
            .name(&range, Symbol::Function(name.to_string()), Role::Function);
        result
    }

    /// Steps over the `.type` behind the name of a type at this token.
    fn type_word(&mut self) {
        if self.kind(self.at) == Some(&TokenKind::Dot)
            && matches!(self.kind(self.at + 1), Some(TokenKind::Ident(word)) if word == TYPE_OF)
        {
            self.index
                .marks
                .push((self.range(self.at + 1), Role::Keyword));
            self.at += 2;
        }
    }

    /// `Heap` or `Weak`, when a value of `ty` is one and the struct of it
    /// in `std/heap.math` has the method `name`. It wins over a member of
    /// the value inside, like the `weak` of `h.weak`.
    fn heap_owner(&self, ty: &Ty, name: &str) -> Option<&'static str> {
        let Ty::Of(outer, _) = ty else {
            return None;
        };
        let outer = [HEAP, WEAK].into_iter().find(|wanted| outer == wanted)?;
        let (_, method) = self.known().method(outer, name)?;
        (!method.on_type).then_some(outer)
    }

    /// The name behind a `.`. With a `(` behind it a method. With none a
    /// field, or a method that takes no value and is called by its name.
    /// `ty` is the type in front of the dot.
    pub(super) fn member(&mut self, name: &str, ty: Option<Ty>) -> Option<Ty> {
        let range = self.range(self.at);
        let call = self.kind(self.at + 1) == Some(&TokenKind::LeftParen);
        let role = if call { Role::Function } else { Role::Field };
        let outer = ty.as_ref().and_then(|ty| self.heap_owner(ty, name));
        let inner = || ty.as_ref().and_then(Ty::owner);
        let Some(owner) = outer.or_else(inner).map(str::to_string) else {
            // The name keeps its color with no struct known for it.
            self.index.marks.push((range, role));
            self.at += 1;
            if call {
                self.at += 1;
                self.args();
            }
            return None;
        };
        let name = name.to_string();
        if call {
            let symbol = Symbol::Method {
                owner: owner.clone(),
                name: name.clone(),
            };
            self.index.name(&range, symbol, role);
            self.at += 2;
            let args = self.args();
            let known = self.known();
            let (_, method) = known.method(&owner, &name)?;
            return known.gives(method, ty.as_ref(), &args, &[]);
        }
        self.at += 1;
        let known = self.known();
        if known.field(&owner, &name).is_none()
            && let Some((_, method)) = known.method(&owner, &name)
        {
            let result = known.gives(method, ty.as_ref(), &[], &[]);
            self.index
                .name(&range, Symbol::Method { owner, name }, Role::Function);
            return result;
        }
        // A name the struct does not have yet reads as a field.
        let field = known.field(&owner, &name);
        let written = field.and_then(|(_, field)| field.ty.as_ref());
        let result = written
            .zip(ty.as_ref())
            .and_then(|(written, receiver)| known.field_type(written, receiver));
        self.index.name(&range, Symbol::Field { owner, name }, role);
        result
    }
}

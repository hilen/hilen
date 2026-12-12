//! A `static` function called on the name of its type, like
//! `Point.origin`, `Point.at(3, 4)` or `geo.Point.origin`.

use super::{Body, cases::in_library};
use crate::{
    lexer::TokenKind,
    lsp::index::{Role, Symbol, Ty},
    names::starts_capital,
};

impl Body<'_> {
    /// The name of the `static` function that `name` and a dot call at
    /// this token, like the `origin` of `Point.origin`. `library` is the
    /// library in front of `name`. None when `name` is no struct or the
    /// struct has no function of that name.
    pub(super) fn static_call(&self, name: &str, library: Option<&str>) -> Option<String> {
        let known = match library {
            Some(library) => self.known().within(library),
            None => self.known(),
        };
        if !starts_capital(name) || known.structure(name).is_none() {
            return None;
        }
        let Some(TokenKind::Ident(function)) = self.kind(self.at + 2) else {
            return None;
        };
        known.method(name, function)?;
        Some(function.clone())
    }

    /// The value of the call of `function` of the struct `name`, read from
    /// the name of the struct on.
    pub(super) fn static_value(
        &mut self,
        name: &str,
        function: &str,
        library: Option<&str>,
    ) -> Option<Ty> {
        let range = self.range(self.at);
        let owner = Ty::Struct(name.to_string());
        self.index
            .name(&range, in_library(library, Symbol::Type(owner)), Role::Type);
        let called = self.range(self.at + 2);
        let symbol = Symbol::Method {
            owner: name.to_string(),
            name: function.to_string(),
        };
        self.index
            .name(&called, in_library(library, symbol), Role::Function);
        self.at += 3;
        let args = if self.kind(self.at) == Some(&TokenKind::LeftParen) {
            self.at += 1;
            self.args()
        } else {
            Vec::new()
        };
        let known = self.known();
        let only = match library {
            Some(library) => known.within(library),
            None => known,
        };
        let (_, method) = only.method(name, function)?;
        known.gives(method, None, &args, &[])
    }
}

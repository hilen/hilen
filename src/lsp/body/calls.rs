//! The calls of a body: a function by its name, and the values in the
//! `( )` of every call.

use std::mem::replace;

use super::Body;
use crate::{
    ast::{ANY, BOOL, TEXT, TOLD},
    builtins::{FileOp, SystemOp, TimeOp},
    lexer::TokenKind,
    lsp::{
        heads::{file_gives, system_gives, time_gives},
        index::{Role, Symbol, Ty},
    },
    meta::Meta,
    number,
    typed::TextOp,
};

impl Body<'_> {
    /// How many values a call has, from the first token behind its `(`.
    fn count_args(&self, first: usize) -> usize {
        let mut depth = 0_usize;
        let mut commas = 0;
        let mut at = first;
        while let Some(kind) = self.kind(at) {
            match kind {
                TokenKind::RightParen | TokenKind::Semicolon if depth == 0 => break,
                TokenKind::LeftParen | TokenKind::LeftBrace => depth += 1,
                TokenKind::RightParen | TokenKind::RightBrace => depth = depth.saturating_sub(1),
                TokenKind::Comma if depth == 0 => commas += 1,
                _ => {}
            }
            at += 1;
        }
        if at == first { 0 } else { commas + 1 }
    }

    /// What the function gives that the constant `name` holds, when it
    /// holds one.
    pub(super) fn constant_gives(&self, name: &str) -> Option<Ty> {
        match &self.known().constant(name)?.1.ty {
            Some(Ty::Function(_, gives)) => Some((**gives).clone()),
            _ => None,
        }
    }

    /// A call with no value in front of it. Inside a method it is first a
    /// method of the same struct, like in C++. A function of the same name
    /// takes the call when only its count of values fits.
    pub(super) fn call(&mut self, name: &str) -> Option<Ty> {
        // A local that holds a function comes first, like every local.
        let local = self
            .function
            .and_then(|function| self.index.local(function, name));
        let held = local.and_then(|local| match &local.ty {
            Some(Ty::Function(_, gives)) => Some((**gives).clone()),
            _ => None,
        });
        if let Some(gives) = held.or_else(|| self.constant_gives(name)) {
            self.variable(name);
            self.at += 1;
            self.args();
            return Some(gives);
        }
        let range = self.range(self.at);
        let count = self.count_args(self.at + 2);
        let receiver = self.owner();
        let known = self.known();
        let function = known.free(name).is_some();
        // The struct whose method the call means.
        let owner = self.owner_name().filter(|owner| {
            let method = known.method(owner, name);
            method.is_some_and(|(_, method)| method.params().count() == count || !function)
        });
        let symbol = match &owner {
            Some(owner) => Symbol::Method {
                owner: owner.clone(),
                name: name.to_string(),
            },
            None => Symbol::Function(name.to_string()),
        };
        self.index.name(&range, symbol, Role::Function);
        self.at += 2;
        let args = self.args();
        // The types of the values say what a template gives.
        let known = self.known();
        match owner {
            Some(owner) => {
                let (_, method) = known.method(&owner, name)?;
                known.gives(method, receiver.as_ref(), &args, &[])
            }
            None => {
                if let Some(op) = FileOp::named(name) {
                    return Some(file_gives(op));
                }
                if let Some(op) = TimeOp::named(name) {
                    return time_gives(op);
                }
                if let Some(op) = SystemOp::named(name) {
                    return system_gives(op);
                }
                if name == TextOp::Letter.name() {
                    return Some(Ty::Text);
                }
                let (_, function) = known.free(name)?;
                known.gives(function, None, &args, &[])
            }
        }
    }

    /// A `<` right at a name starts the `T` of a call, like
    /// `zero<Point>()`, when a `(` stands behind its `>`.
    pub(super) fn typed_call_at(&self, name: usize) -> bool {
        let touches = self.range(name).end == self.range(name + 1).start;
        if !touches {
            return false;
        }
        let mut depth = 0_usize;
        let mut at = name + 1;
        loop {
            match self.kind(at) {
                Some(TokenKind::Less) => depth += 1,
                Some(TokenKind::Greater) => {
                    depth -= 1;
                    if depth == 0 {
                        return self.kind(at + 1) == Some(&TokenKind::LeftParen);
                    }
                }
                Some(
                    TokenKind::Ident(_)
                    | TokenKind::LeftBracket
                    | TokenKind::RightBracket
                    | TokenKind::Colon
                    | TokenKind::Comma
                    | TokenKind::Question,
                ) => {}
                _ => return false,
            }
            at += 1;
        }
    }

    /// A call with its types written, like `zero<Point>()` or
    /// `apply<_, Text>(xs, f)`. The types in the `< >` and the values tell
    /// what the call gives.
    pub(super) fn typed_call(&mut self, name: &str) -> Option<Ty> {
        let range = self.range(self.at);
        self.index
            .name(&range, Symbol::Function(name.to_string()), Role::Function);
        // The `<`.
        self.at += 2;
        let mut written = Vec::new();
        while self.at < self.end {
            // A `_` is a type the values of the call tell.
            if matches!(self.kind(self.at), Some(TokenKind::Ident(told)) if told == TOLD) {
                written.push(None);
                self.at += 1;
            } else {
                let found = self.index.written_type(self.tokens, self.at, self.end)?;
                written.push(Some(found.ty));
                self.at = found.next;
            }
            match self.kind(self.at) {
                Some(TokenKind::Comma) => self.at += 1,
                Some(TokenKind::Greater) => {
                    self.at += 1;
                    break;
                }
                _ => return None,
            }
        }
        // The `(` of the values.
        self.at += 1;
        let args = self.args();
        let known = self.known();
        let (_, function) = known.free(name)?;
        known.gives(function, None, &args, &written)
    }

    /// The type a name is, when it names one: `T`, a number type, `Bool`,
    /// `Text`, a type of reflection or a struct.
    pub(super) fn type_named(&self, name: &str) -> Option<Ty> {
        if name == ANY {
            return Some(Ty::any());
        }
        if let Some(ty) = number::named(name).and_then(Ty::number) {
            return Some(ty);
        }
        match name {
            BOOL => Some(Ty::Bool),
            TEXT => Some(Ty::Text),
            _ if Meta::named(name).is_some() || self.known().structure(name).is_some() => {
                Some(Ty::Struct(name.to_string()))
            }
            _ => None,
        }
    }

    /// The values of a call, after its `(`. Gives the type of each value,
    /// as far as the tokens tell it.
    pub(super) fn args(&mut self) -> Vec<Option<Ty>> {
        let outer = replace(&mut self.condition, false);
        let spaced = replace(&mut self.spaced, false);
        let blocks = self.tails.len();
        let mut types = Vec::new();
        // The next piece is the first one of a value.
        let mut starts = true;
        loop {
            // A `,` or a piece inside the block of an `if` belongs to a
            // value that started before.
            let among = self.tails.len() == blocks;
            match self.kind(self.at) {
                Some(TokenKind::RightParen) => {
                    self.at += 1;
                    break;
                }
                // The `}` of an `if` that stands among the values.
                Some(TokenKind::RightBrace) if !among => self.step(),
                // A call with no `)` yet ends with its line of code.
                None | Some(TokenKind::Semicolon | TokenKind::RightBrace) => break,
                Some(TokenKind::Comma) if among => {
                    self.at += 1;
                    starts = true;
                }
                Some(_) if among && starts => {
                    starts = false;
                    let before = self.at;
                    let ty = self.expr();
                    types.push(ty);
                    // A value that starts with a word like `if` has no
                    // type the tokens tell.
                    if self.at == before {
                        self.step();
                    }
                }
                Some(_) => self.step(),
            }
        }
        self.condition = outer;
        self.spaced = spaced;
        types
    }
}

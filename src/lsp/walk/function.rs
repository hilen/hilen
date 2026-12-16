use super::{Items, operator_at};
use crate::{
    ast::{Overload, PARAM, SECOND, TEST},
    lexer::TokenKind,
    lsp::index::{Function, Local, LocalKind, Role, Symbol, Ty},
};

impl Items<'_> {
    fn head_start(&self, at: usize) -> usize {
        let explicit = at > 0 && self.kind(at - 1) == Some(&TokenKind::Fn);
        let head = at - usize::from(explicit);
        let asynchronous = matches!(self.kind(head.wrapping_sub(1)),
            Some(TokenKind::Ident(word)) if word == "async");
        let head = head - usize::from(asynchronous);
        match self.kind(head.wrapping_sub(1)) {
            Some(TokenKind::Static) => head - 1,
            Some(TokenKind::Ident(word)) if explicit && word == TEST => head - 1,
            _ => head,
        }
    }

    pub(super) fn function(&mut self) {
        let range = self.range(self.at);
        let start = self.head_start(self.at);
        let column = self.tokens[start].pos.column;
        let number = self.index.functions.len();
        let on_type = self.kind(start) == Some(&TokenKind::Static);
        let test = matches!(self.kind(start), Some(TokenKind::Ident(word)) if word == TEST);
        let name = match self.kind(self.at) {
            Some(TokenKind::Ident(name)) => {
                let symbol = match self.owner.as_ref().and_then(Ty::owner) {
                    Some(owner) => Symbol::Method {
                        owner: owner.to_string(),
                        name: name.clone(),
                    },
                    None => Symbol::Function(name.clone()),
                };
                self.index.name(&range, symbol, Role::Function);
                name.clone()
            }
            _ => match operator_at(self.tokens, self.at) {
                Some((written, count)) => {
                    self.at += count - 1;
                    written.to_string()
                }
                None => String::new(),
            },
        };
        self.at += 1;
        let (types, _) = self.declare();
        let mut function = Function {
            name,
            header: range.clone(),
            range,
            owner: self.owner.clone(),
            asynchronous: matches!(self.kind(start + usize::from(on_type)),
                Some(TokenKind::Ident(word)) if word == "async"),
            on_type,
            types,
            result: None,
            written: false,
            locals: Vec::new(),
            test,
        };
        let mut equals = false;
        if self.kind(self.at) == Some(&TokenKind::LeftParen) {
            self.at += 1;
            loop {
                match (self.kind(self.at), self.kind(self.at + 1)) {
                    (Some(TokenKind::Mut), _) => {
                        self.keyword(self.at);
                        self.at += 1;
                    }
                    (Some(TokenKind::SelfValue), Some(TokenKind::Colon)) => {
                        self.keyword(self.at);
                        self.at += 2;
                        self.type_name();
                    }
                    (Some(TokenKind::Ident(param)), Some(TokenKind::Colon | TokenKind::Arrow)) => {
                        let range = self.range(self.at);
                        self.at += 2;
                        let symbol = Symbol::Local {
                            function: number,
                            name: param.clone(),
                        };
                        self.index.name(&range, symbol, Role::Parameter);
                        let ty = self.type_name();
                        function.locals.push(Local {
                            name: param.clone(),
                            range,
                            ty,
                            kind: LocalKind::Parameter,
                        });
                    }
                    (Some(TokenKind::Comma), _) => self.at += 1,
                    (Some(TokenKind::RightParen), _) => {
                        self.at += 1;
                        break;
                    }
                    _ => break,
                }
            }
        } else if self.takes_one(self.at) {
            let range = self.range(self.at);
            let written = self.plain();
            equals = written.as_ref().is_some_and(|written| written.equals);
            function.locals.push(Local {
                name: PARAM.to_string(),
                range,
                ty: written.map(|written| written.ty),
                kind: LocalKind::Parameter,
            });
        }
        if !equals && self.kind(self.at) == Some(&TokenKind::Arrow) {
            self.at += 1;
            let written = self.written();
            equals = written.as_ref().is_some_and(|written| written.equals);
            function.result = written.map(|written| written.ty);
            function.written = true;
        }
        let import_c = self.kind(self.at) == Some(&TokenKind::LeftBrace)
            && self.kind(self.at + 1) == Some(&TokenKind::Import);
        if function.name == Overload::IndexMut.written() && !import_c {
            function.locals.push(Local {
                name: SECOND.to_string(),
                range: function.header.clone(),
                ty: function.result.take(),
                kind: LocalKind::Parameter,
            });
        }
        function.header.end = self.range(self.at - 1).end - usize::from(equals);
        let body = !equals && self.kind(self.at) == Some(&TokenKind::LeftBrace);
        let value = equals || self.kind(self.at) == Some(&TokenKind::Equals);
        self.index.functions.push(function);
        if value {
            let first = if equals { self.at } else { self.at + 1 };
            let end = self.line_end(first, column);
            let start = self.range(self.at).start;
            let stop = if end > first {
                self.range(end - 1).end
            } else {
                start
            };
            self.index.bodies.push(start..stop);
            self.bodies.push((number, first..end));
            self.at = end;
            return;
        }
        if !body {
            return;
        }
        let first = self.at + 1;
        let end = self.body_end(first, column);
        let bytes = self.braces(first, end);
        self.index.bodies.push(bytes);
        let import_c = end == first + 2
            && self.kind(first) == Some(&TokenKind::Import)
            && matches!(self.kind(first + 1), Some(TokenKind::Ident(word)) if word == "C");
        if import_c {
            self.keyword(first);
        } else {
            self.bodies.push((number, first..end));
        }
        let closed = self.kind(end) == Some(&TokenKind::RightBrace);
        self.at = if closed { end + 1 } else { end };
    }
}

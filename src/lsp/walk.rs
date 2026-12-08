//! Reads the tokens of a source into its index. It never fails: a piece
//! that does not fit is stepped over, so a line that is still being typed
//! keeps what can be known of it.

use std::ops::Range;

use super::index::{Field, Function, Index, Local, LocalKind, Role, Struct, Symbol, Ty};
use crate::lexer::{Token, TokenKind};

pub fn read(tokens: &[Token], index: &mut Index) {
    let mut items = Items {
        tokens,
        at: 0,
        index,
        owner: None,
        bodies: Vec::new(),
    };
    items.run();
    // The bodies come after every header, so a body knows a function or a
    // struct that stands below it in the file.
    for (function, body) in items.bodies {
        let mut body = Body {
            tokens,
            at: body.start,
            end: body.end,
            function,
            index: &mut *items.index,
        };
        body.statements();
    }
}

/// A piece that can only stand outside every function, so a body with no
/// end yet stops in front of it.
fn starts_item(kind: Option<&TokenKind>) -> bool {
    matches!(
        kind,
        None | Some(TokenKind::End | TokenKind::Fn | TokenKind::Struct | TokenKind::Impl)
    )
}

/// The structs and the headers of the functions.
struct Items<'a> {
    tokens: &'a [Token],
    at: usize,
    index: &'a mut Index,
    /// The struct of the `impl` block the walk is in.
    owner: Option<String>,
    /// The tokens of the body of each function, by its place in the list.
    bodies: Vec<(usize, Range<usize>)>,
}

impl<'a> Items<'a> {
    fn kind(&self, at: usize) -> Option<&'a TokenKind> {
        self.tokens.get(at).map(|token| &token.kind)
    }

    fn range(&self, at: usize) -> Range<usize> {
        self.tokens[at].range.clone()
    }

    fn keyword(&mut self) {
        self.index.marks.push((self.range(self.at), Role::Keyword));
        self.at += 1;
    }

    fn run(&mut self) {
        while let Some(kind) = self.kind(self.at) {
            match kind {
                TokenKind::Struct => self.structure(),
                TokenKind::Impl => self.implementation(),
                TokenKind::Fn => self.function(),
                // Every body is stepped over as a whole, so this `}` ends
                // an `impl` block.
                TokenKind::RightBrace => {
                    self.owner = None;
                    self.at += 1;
                }
                _ => self.at += 1,
            }
        }
    }

    /// The name at this token as a type, if a name stands here.
    fn type_name(&mut self) -> Option<Ty> {
        let Some(TokenKind::Ident(name)) = self.kind(self.at) else {
            return None;
        };
        let range = self.range(self.at);
        self.at += 1;
        Some(self.index.type_at(name, range))
    }

    fn structure(&mut self) {
        let start = self.range(self.at).start;
        self.keyword();
        self.owner = None;
        let Some(TokenKind::Ident(name)) = self.kind(self.at) else {
            return;
        };
        let range = self.range(self.at);
        self.at += 1;
        let symbol = Symbol::Type(Ty::Struct(name.clone()));
        self.index.name(&range, symbol, Role::Type);
        let mut item = Struct {
            name: name.clone(),
            whole: start..range.end,
            range,
            fields: Vec::new(),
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
                        let ty = self.type_name();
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
                    (kind, _) if starts_item(kind) => break,
                    _ => self.at += 1,
                }
            }
        }
        self.index.structs.push(item);
    }

    fn implementation(&mut self) {
        self.keyword();
        self.owner = match self.type_name() {
            Some(Ty::Struct(name)) => Some(name),
            Some(Ty::Real) | None => None,
        };
        if self.kind(self.at) == Some(&TokenKind::LeftBrace) {
            self.at += 1;
        }
    }

    fn function(&mut self) {
        let start = self.range(self.at).start;
        self.keyword();
        let Some(TokenKind::Ident(name)) = self.kind(self.at) else {
            return;
        };
        let range = self.range(self.at);
        self.at += 1;
        let number = self.index.functions.len();
        let symbol = match &self.owner {
            Some(owner) => Symbol::Method {
                owner: owner.clone(),
                name: name.clone(),
            },
            None => Symbol::Function(name.clone()),
        };
        self.index.name(&range, symbol, Role::Function);
        let mut function = Function {
            name: name.clone(),
            header: start..range.end,
            range,
            owner: self.owner.clone(),
            result: None,
            locals: Vec::new(),
        };
        if self.kind(self.at) == Some(&TokenKind::LeftParen) {
            self.at += 1;
            loop {
                match (self.kind(self.at), self.kind(self.at + 1)) {
                    (Some(TokenKind::Ident(param)), Some(TokenKind::Colon)) => {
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
        }
        if self.kind(self.at) == Some(&TokenKind::Arrow) {
            self.at += 1;
            function.result = self.type_name();
        }
        function.header.end = self.range(self.at - 1).end;
        self.index.functions.push(function);
        if self.kind(self.at) != Some(&TokenKind::LeftBrace) {
            return;
        }
        let first = self.at + 1;
        let mut depth = 1;
        let mut at = first;
        while !starts_item(self.kind(at)) {
            match self.kind(at) {
                Some(TokenKind::LeftBrace) => depth += 1,
                Some(TokenKind::RightBrace) => depth -= 1,
                _ => {}
            }
            if depth == 0 {
                break;
            }
            at += 1;
        }
        self.bodies.push((number, first..at));
        // The `}` of a body that has its end is stepped over with it.
        self.at = if depth == 0 { at + 1 } else { at };
    }
}

/// The body of 1 function.
struct Body<'a> {
    tokens: &'a [Token],
    at: usize,
    /// The token the body ends in front of.
    end: usize,
    /// The place of the function in the list of functions.
    function: usize,
    index: &'a mut Index,
}

impl<'a> Body<'a> {
    fn kind(&self, at: usize) -> Option<&'a TokenKind> {
        if at < self.end {
            self.tokens.get(at).map(|token| &token.kind)
        } else {
            None
        }
    }

    fn range(&self, at: usize) -> Range<usize> {
        self.tokens[at].range.clone()
    }

    fn mark(&mut self, role: Role) {
        self.index.marks.push((self.range(self.at), role));
        self.at += 1;
    }

    /// The struct of the method this body belongs to.
    fn owner(&self) -> Option<String> {
        self.index.functions[self.function].owner.clone()
    }

    /// An expression, or 1 step over a piece that starts none.
    fn step(&mut self) {
        let before = self.at;
        self.expr();
        if self.at == before {
            self.at += 1;
        }
    }

    fn statements(&mut self) {
        while self.at < self.end {
            match self.kind(self.at) {
                Some(TokenKind::Let | TokenKind::Var) => self.declaration(),
                _ => self.step(),
            }
        }
    }

    /// A `let` or a `var`. Its name counts from the end of its value on,
    /// so the value does not see it.
    fn declaration(&mut self) {
        let kind = if self.kind(self.at) == Some(&TokenKind::Var) {
            LocalKind::Variable
        } else {
            LocalKind::Constant
        };
        self.mark(Role::Keyword);
        let Some(TokenKind::Ident(name)) = self.kind(self.at) else {
            return;
        };
        let range = self.range(self.at);
        self.at += 1;
        let mut ty = None;
        if self.kind(self.at) == Some(&TokenKind::Colon) {
            self.at += 1;
            if let Some(TokenKind::Ident(written)) = self.kind(self.at) {
                ty = Some(self.index.type_at(written, self.range(self.at)));
                self.at += 1;
            }
        }
        if self.kind(self.at) == Some(&TokenKind::Equals) {
            self.at += 1;
            let value = self.expr();
            ty = ty.or(value);
        }
        let symbol = Symbol::Local {
            function: self.function,
            name: name.clone(),
        };
        self.index.name(&range, symbol, Role::Variable);
        self.index.functions[self.function].locals.push(Local {
            name: name.clone(),
            range,
            ty,
            kind,
        });
    }

    /// The type of an expression. Every operator of Math gives an `R`,
    /// so only an expression with none of them has a type to find.
    fn expr(&mut self) -> Option<Ty> {
        let mut ty = None;
        let mut plain = true;
        loop {
            while self.kind(self.at) == Some(&TokenKind::Minus) {
                self.at += 1;
                plain = false;
            }
            let Some(found) = self.chain() else {
                break;
            };
            ty = found;
            let operator = matches!(
                self.kind(self.at),
                Some(
                    TokenKind::Plus
                        | TokenKind::Minus
                        | TokenKind::Star
                        | TokenKind::Slash
                        | TokenKind::Caret
                )
            );
            if !operator {
                break;
            }
            self.at += 1;
            plain = false;
        }
        if plain { ty } else { Some(Ty::Real) }
    }

    /// A value with the fields and the method calls behind it, like
    /// `line.from.length()`. None when no value starts here.
    fn chain(&mut self) -> Option<Option<Ty>> {
        let mut ty = match self.kind(self.at)? {
            TokenKind::Number(_) => {
                self.mark(Role::Number);
                Some(Ty::Real)
            }
            TokenKind::SelfValue => {
                self.mark(Role::Keyword);
                self.owner().map(Ty::Struct)
            }
            TokenKind::LeftParen => {
                self.at += 1;
                let inner = self.expr();
                if self.kind(self.at) == Some(&TokenKind::RightParen) {
                    self.at += 1;
                }
                inner
            }
            TokenKind::Ident(name) => match self.kind(self.at + 1) {
                Some(TokenKind::LeftParen) => self.call(name),
                Some(TokenKind::LeftBrace) => self.literal(name),
                _ => self.variable(name),
            },
            _ => return None,
        };
        while self.kind(self.at) == Some(&TokenKind::Dot) {
            self.index
                .dots
                .push((self.range(self.at).start, ty.clone()));
            self.at += 1;
            ty = match self.kind(self.at) {
                Some(TokenKind::Ident(name)) => self.member(name, ty),
                _ => None,
            };
        }
        Some(ty)
    }

    /// A call with no value in front of it. Inside a method it is first a
    /// method of the same struct, like in C++.
    fn call(&mut self, name: &str) -> Option<Ty> {
        let range = self.range(self.at);
        let method = self
            .owner()
            .filter(|owner| self.index.method(owner, name).is_some());
        let (symbol, result) = match method {
            Some(owner) => {
                let result = self.index.method(&owner, name).and_then(result_of);
                let name = name.to_string();
                (Symbol::Method { owner, name }, result)
            }
            None => (
                Symbol::Function(name.to_string()),
                self.index.free(name).and_then(result_of),
            ),
        };
        self.index.name(&range, symbol, Role::Function);
        self.at += 2;
        self.args();
        result
    }

    /// The values of a call, after its `(`.
    fn args(&mut self) {
        loop {
            match self.kind(self.at) {
                Some(TokenKind::RightParen) => {
                    self.at += 1;
                    return;
                }
                // A call with no `)` yet ends with its line of code.
                None
                | Some(
                    TokenKind::Semicolon | TokenKind::RightBrace | TokenKind::Let | TokenKind::Var,
                ) => return,
                Some(_) => self.step(),
            }
        }
    }

    /// A struct value, like `Point { x: 3, y: 4 }`.
    fn literal(&mut self, name: &str) -> Option<Ty> {
        let range = self.range(self.at);
        let symbol = Symbol::Type(Ty::Struct(name.to_string()));
        self.index.name(&range, symbol, Role::Type);
        self.at += 2;
        loop {
            match (self.kind(self.at), self.kind(self.at + 1)) {
                (Some(TokenKind::RightBrace), _) => {
                    self.at += 1;
                    break;
                }
                (None | Some(TokenKind::Semicolon | TokenKind::Let | TokenKind::Var), _) => break,
                (Some(TokenKind::Ident(field)), Some(TokenKind::Colon)) => {
                    let range = self.range(self.at);
                    let symbol = Symbol::Field {
                        owner: name.to_string(),
                        name: field.clone(),
                    };
                    self.index.name(&range, symbol, Role::Field);
                    self.at += 2;
                    self.expr();
                }
                _ => self.step(),
            }
        }
        Some(Ty::Struct(name.to_string()))
    }

    /// A bare name: a local, or inside a method a field of its struct. A
    /// name that is neither has no meaning yet and no color.
    fn variable(&mut self, name: &str) -> Option<Ty> {
        let range = self.range(self.at);
        self.at += 1;
        let locals = &self.index.functions[self.function].locals;
        if let Some(local) = locals.iter().find(|local| local.name == name) {
            let ty = local.ty.clone();
            let role = match local.kind {
                LocalKind::Parameter => Role::Parameter,
                LocalKind::Constant | LocalKind::Variable => Role::Variable,
            };
            let symbol = Symbol::Local {
                function: self.function,
                name: name.to_string(),
            };
            self.index.name(&range, symbol, role);
            return ty;
        }
        let owner = self.owner()?;
        let ty = self.index.field(&owner, name)?.ty.clone();
        let name = name.to_string();
        self.index
            .name(&range, Symbol::Field { owner, name }, Role::Field);
        ty
    }

    /// The name behind a `.`: a method when a `(` follows, else a field.
    /// `ty` is the type in front of the dot.
    fn member(&mut self, name: &str, ty: Option<Ty>) -> Option<Ty> {
        let range = self.range(self.at);
        let call = self.kind(self.at + 1) == Some(&TokenKind::LeftParen);
        let role = if call { Role::Function } else { Role::Field };
        let Some(Ty::Struct(owner)) = ty else {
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
            let result = self.index.method(&owner, &name).and_then(result_of);
            self.index
                .name(&range, Symbol::Method { owner, name }, role);
            self.at += 2;
            self.args();
            result
        } else {
            let result = self
                .index
                .field(&owner, &name)
                .and_then(|field| field.ty.clone());
            self.index.name(&range, Symbol::Field { owner, name }, role);
            self.at += 1;
            result
        }
    }
}

fn result_of(function: &Function) -> Option<Ty> {
    function.result.clone()
}

//! Reads the tokens of 1 body into the index: the statements of a function,
//! or the value of a constant.

mod calls;
mod cases;
mod flow;
mod lists;

use std::{mem::replace, ops::Range};

use super::{
    heads::{system_gives, time_gives},
    index::{Dot, Index, Local, LocalKind, Role, Symbol, Ty},
    known::Known,
    shelf::Book,
};
use crate::{
    ast::{ANY, BinaryOp, COMPLEX, OPTION, PARAM, RESULT, SECOND},
    builtins::{SystemOp, TimeOp},
    check::RANDOM,
    lexer::{Token, TokenKind},
    names::starts_capital,
    number,
};

/// The type of reflection a type is as a value.
const META_TYPE: &str = "Type";

pub struct Body<'a> {
    tokens: &'a [Token],
    at: usize,
    /// The token the body ends in front of.
    end: usize,
    /// The place of the function in the list of functions, None for the
    /// value of a constant.
    function: Option<usize>,
    index: &'a mut Index,
    library: &'a [Book],
    /// The code is the condition of an `if` or the head of a loop. There a
    /// `{` behind a name starts the block, not a struct value.
    condition: bool,
    /// The head of a loop is being read, so the next `{` opens the block
    /// of a loop.
    looping: bool,
    /// The number of open blocks, `tails.len()`, inside each open loop.
    /// A loop gives no value, so the value its block ends with is no value
    /// of the block around it.
    loops: Vec<usize>,
    /// The type of the value each open block ends with so far, the body
    /// itself first. None while its last piece is no value, or one whose
    /// type the tokens do not tell.
    tails: Vec<Option<Ty>>,
    /// The value of the open block from in front of each `if` whose
    /// condition is being read. The pieces of a condition are no value of
    /// the block, so its `{` puts this one back.
    kept: Vec<Option<Ty>>,
    /// The code is a value of a case, like the `3 -4` of `Rect(3 -4)`.
    /// A `-` with a space in front of it and none behind it starts the
    /// next value there.
    spaced: bool,
}

impl<'a> Body<'a> {
    pub fn new(
        tokens: &'a [Token],
        range: Range<usize>,
        function: Option<usize>,
        index: &'a mut Index,
        library: &'a [Book],
    ) -> Self {
        Self {
            tokens,
            at: range.start,
            end: range.end,
            function,
            index,
            library,
            condition: false,
            looping: false,
            loops: Vec::new(),
            tails: vec![None],
            kept: Vec::new(),
            spaced: false,
        }
    }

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

    /// What the body can name.
    fn known(&self) -> Known<'_> {
        Known::new(self.index, self.library)
    }

    /// The type of the method this body belongs to.
    fn owner(&self) -> Option<Ty> {
        self.index.functions.get(self.function?)?.owner.clone()
    }

    /// The struct of the method this body belongs to.
    fn owner_name(&self) -> Option<String> {
        let owner = self.owner();
        owner.as_ref().and_then(Ty::owner).map(str::to_string)
    }

    /// The last piece of the open block is a value of this type, or with
    /// None no value.
    fn set_tail(&mut self, ty: Option<Ty>) {
        if let Some(tail) = self.tails.last_mut() {
            *tail = ty;
        }
    }

    /// 1 piece: a word of an `if`, the start or the end of a block, an
    /// expression, or 1 step over a piece that starts none.
    fn step(&mut self) {
        match self.kind(self.at) {
            Some(TokenKind::Ident(name)) if self.declares(name) => {
                self.declaration(name);
                self.set_tail(None);
            }
            Some(TokenKind::If) => {
                // An `if` behind an `else` goes on with the value its
                // chain has so far, any other one starts a new piece.
                let before = self.at.checked_sub(1).and_then(|at| self.kind(at));
                let chain = if before == Some(&TokenKind::Else) {
                    self.tails.last().cloned().flatten()
                } else {
                    None
                };
                self.kept.push(chain);
                self.mark(Role::Control);
                self.condition = true;
            }
            Some(TokenKind::Else) => self.mark(Role::Control),
            Some(
                TokenKind::While
                | TokenKind::For
                | TokenKind::Break
                | TokenKind::Continue
                | TokenKind::Return,
            ) => self.flow(),
            // The block of an `if` or a loop starts, its condition is over.
            Some(TokenKind::LeftBrace) => {
                if self.condition
                    && let Some(chain) = self.kept.pop()
                {
                    self.set_tail(chain);
                }
                self.condition = false;
                self.at += 1;
                self.tails.push(None);
                if replace(&mut self.looping, false) {
                    self.loops.push(self.tails.len());
                }
            }
            // The block of an `if` ends. The first block of a chain whose
            // value is known says what the chain gives: a function that
            // calls itself has it from the block that does not. A loop
            // gives nothing.
            Some(TokenKind::RightBrace) => {
                self.at += 1;
                if self.tails.len() > 1 {
                    if self.loops.last() == Some(&self.tails.len()) {
                        self.loops.pop();
                        self.tails.pop();
                        self.set_tail(None);
                        return;
                    }
                    let inner = self.tails.pop().flatten();
                    if let Some(outer) = self.tails.last_mut()
                        && outer.is_none()
                    {
                        *outer = inner;
                    }
                }
            }
            // A `;` drops the last value of a block.
            Some(TokenKind::Semicolon) => {
                self.at += 1;
                self.set_tail(None);
            }
            // The `=` or the `+=` of a new value for what stands in front
            // of it. Such a statement gives nothing.
            Some(TokenKind::Equals | TokenKind::PlusEquals) => {
                self.at += 1;
                self.expr();
                self.set_tail(None);
            }
            // The `++` behind what it adds 1 to. It gives nothing either.
            Some(TokenKind::PlusPlus) => {
                self.at += 1;
                self.set_tail(None);
            }
            _ => {
                let before = self.at;
                let ty = self.expr();
                if self.at == before {
                    self.at += 1;
                } else {
                    self.set_tail(ty);
                }
            }
        }
    }

    /// Reads the statements of the body. Gives the type of the value the
    /// body ends with, None when it ends with none or the tokens do not
    /// tell its type.
    pub fn statements(&mut self) -> Option<Ty> {
        while self.at < self.end {
            self.step();
        }
        self.tails.first().cloned().flatten()
    }

    /// The value of a constant: its type, with the rest of its tokens read
    /// for their colors.
    pub fn value(&mut self) -> Option<Ty> {
        let ty = self.expr();
        self.statements();
        ty
    }

    /// The name at this token gets its first value here: a `: Type`
    /// stands behind it, or a `=` while no local, no field of the struct
    /// of the method and no constant has the name.
    fn declares(&self, name: &str) -> bool {
        match self.kind(self.at + 1) {
            Some(TokenKind::Colon) => true,
            Some(TokenKind::Equals) => {
                let Some(function) = self.function else {
                    return false;
                };
                let known = self.known();
                let owner = self.owner_name();
                let field = owner.is_some_and(|owner| known.field(&owner, name).is_some());
                self.index.local(function, name).is_none()
                    && !field
                    && known.constant(name).is_none()
            }
            _ => false,
        }
    }

    /// A name that gets its first value, like `total = 0` or
    /// `total: R = 0`. It counts from the end of its value on, so the
    /// value does not see it.
    fn declaration(&mut self, name: &str) {
        let range = self.range(self.at);
        self.at += 1;
        let mut ty = None;
        // A `>=` ended the type: it holds the `=` of the value.
        let mut equals = false;
        if self.kind(self.at) == Some(&TokenKind::Colon) {
            self.at += 1;
            if let Some(written) = self.index.written_type(self.tokens, self.at, self.end) {
                self.at = written.next;
                equals = written.equals;
                ty = Some(written.ty);
            }
        }
        if equals || self.kind(self.at) == Some(&TokenKind::Equals) {
            self.at += usize::from(!equals);
            let value = self.expr();
            ty = ty.or(value);
        }
        // The value of a constant has no function to keep a local in.
        let Some(function) = self.function else {
            return;
        };
        let symbol = Symbol::Local {
            function,
            name: name.to_string(),
        };
        self.index.name(&range, symbol, Role::Variable);
        self.index.functions[function].locals.push(Local {
            name: name.to_string(),
            range,
            ty,
            kind: LocalKind::Variable,
        });
    }

    /// The type of an expression, None when it is not known or no value
    /// starts here.
    fn expr(&mut self) -> Option<Ty> {
        self.logic().flatten()
    }

    /// `a + b - c`. The outer None says that no value starts here.
    fn sum(&mut self) -> Option<Option<Ty>> {
        let mut left = self.product()?;
        loop {
            let op = match self.kind(self.at) {
                _ if self.next_value() => return Some(left),
                Some(TokenKind::Plus) => BinaryOp::Add,
                Some(TokenKind::Minus) => BinaryOp::Subtract,
                _ => return Some(left),
            };
            self.at += 1;
            let right = self.product().flatten();
            left = self.result(op, left, right);
        }
    }

    fn product(&mut self) -> Option<Option<Ty>> {
        let mut left = self.unary()?;
        loop {
            // A shift gives a number of the type left of it.
            if matches!(self.kind(self.at), Some(TokenKind::Shl | TokenKind::Shr)) {
                self.mark(Role::Keyword);
                self.unary();
                continue;
            }
            let op = match self.kind(self.at) {
                Some(TokenKind::Star) => BinaryOp::Multiply,
                Some(TokenKind::Slash) => BinaryOp::Divide,
                Some(TokenKind::Percent) => BinaryOp::Remainder,
                _ => return Some(left),
            };
            self.at += 1;
            let right = self.unary().flatten();
            left = self.result(op, left, right);
        }
    }

    fn unary(&mut self) -> Option<Option<Ty>> {
        if self.kind(self.at) != Some(&TokenKind::Minus) {
            return self.power();
        }
        self.at += 1;
        let ty = match self.unary().flatten() {
            Some(inner) if inner.is_number() => Some(inner),
            Some(inner) => self.known().sign(&inner, BinaryOp::Subtract, None),
            None => None,
        };
        Some(ty)
    }

    fn power(&mut self) -> Option<Option<Ty>> {
        let base = self.chain()?;
        if self.kind(self.at) != Some(&TokenKind::Caret) {
            return Some(base);
        }
        self.at += 1;
        let exponent = self.unary().flatten();
        Some(self.result(BinaryOp::Power, base, exponent))
    }

    /// The type a sign gives for 2 values: for 2 numbers the type that
    /// holds every value of both, a text for `+` of 2 texts, else what the
    /// method of the sign gives.
    fn result(&self, op: BinaryOp, left: Option<Ty>, right: Option<Ty>) -> Option<Ty> {
        match (left?, right?) {
            // A written number takes the type of the number it meets.
            (Ty::Open(first), Ty::Open(second)) => Some(Ty::Open(first || second)),
            (Ty::Open(_), other) | (other, Ty::Open(_)) if other.is_number() => Some(other),
            (left, right) if left.is_number() && right.is_number() => {
                Some(if wider(&left, &right) { right } else { left })
            }
            (Ty::Text, Ty::Text) if op == BinaryOp::Add => Some(Ty::Text),
            (left, right) => self.known().sign(&left, op, Some(&right)),
        }
    }

    /// A text with values in braces, from its start on. Each value is
    /// read like one in `( )`.
    fn format_value(&mut self) -> Option<Ty> {
        let line = self.tokens[self.at].pos.line;
        self.mark(Role::Text);
        // A text ends on its line. One that is typed now may not have its
        // end yet, the code on the next lines is no part of it.
        while self.at < self.end && self.tokens[self.at].pos.line == line {
            let condition = replace(&mut self.condition, false);
            let spaced = replace(&mut self.spaced, false);
            let before = self.at;
            self.expr();
            self.condition = condition;
            self.spaced = spaced;
            match self.kind(self.at) {
                Some(TokenKind::TextMiddle(_)) => self.mark(Role::Text),
                Some(TokenKind::TextEnd(_)) => {
                    self.mark(Role::Text);
                    break;
                }
                // A value that is typed now and not done yet.
                _ if self.at == before => break,
                _ => self.at += 1,
            }
        }
        Some(Ty::Text)
    }

    /// A value with the fields and the method calls behind it, like
    /// `line.from.length()`. None when no value starts here.
    fn chain(&mut self) -> Option<Option<Ty>> {
        let mut ty = match self.kind(self.at)? {
            TokenKind::Number(_) | TokenKind::Whole(_) => {
                let token = &self.tokens[self.at];
                let whole = matches!(token.kind, TokenKind::Whole(_));
                let place = (token.pos.line, token.pos.column);
                let settled = self.index.numbers.get(&place).cloned();
                self.mark(Role::Number);
                Some(settled.unwrap_or(Ty::Open(!whole)))
            }
            TokenKind::Imaginary(_) => {
                self.mark(Role::Number);
                Some(Ty::Struct(COMPLEX.to_string()))
            }
            TokenKind::Byte(_) => {
                self.mark(Role::Number);
                Some(Ty::Whole(number::Whole {
                    bits: 8,
                    signed: false,
                }))
            }
            TokenKind::Text(_) => {
                self.mark(Role::Text);
                Some(Ty::Text)
            }
            TokenKind::TextStart(_) => self.format_value(),
            TokenKind::True | TokenKind::False => {
                self.mark(Role::Keyword);
                Some(Ty::Bool)
            }
            TokenKind::SelfValue => {
                self.mark(Role::Keyword);
                self.owner()
            }
            TokenKind::LeftParen => {
                self.at += 1;
                let outer = replace(&mut self.condition, false);
                let spaced = replace(&mut self.spaced, false);
                let inner = self.expr();
                self.condition = outer;
                self.spaced = spaced;
                if self.kind(self.at) == Some(&TokenKind::RightParen) {
                    self.at += 1;
                }
                inner
            }
            TokenKind::LeftBracket => self.list_value(),
            TokenKind::Ident(name) => match self.kind(self.at + 1) {
                // A number type with `()` gives its value as a number of
                // that type, like `Z(x)`.
                Some(TokenKind::LeftParen) if number::named(name).is_some() => {
                    let ty = number::named(name).and_then(Ty::number);
                    let range = self.range(self.at);
                    self.index.marks.push((range, Role::Type));
                    self.at += 2;
                    let outer = replace(&mut self.condition, false);
                    let spaced = replace(&mut self.spaced, false);
                    self.expr();
                    self.condition = outer;
                    self.spaced = spaced;
                    if self.kind(self.at) == Some(&TokenKind::RightParen) {
                        self.at += 1;
                    }
                    ty
                }
                // A capital name with `()` is a case that holds values, or
                // a constant that holds a function.
                Some(TokenKind::LeftParen)
                    if starts_capital(name) && self.constant_gives(name).is_none() =>
                {
                    self.case_value(name, None, None)
                }
                Some(TokenKind::LeftParen) => self.call(name),
                Some(TokenKind::Less) if self.typed_call_at(self.at) => self.typed_call(name),
                // Only a struct has a name with a capital first letter. A
                // case or a `_` behind the `{` starts the arms of a match.
                Some(TokenKind::LeftBrace)
                    if !self.condition && starts_capital(name) && !self.arms_at(self.at + 2) =>
                {
                    self.literal(name, None)
                }
                Some(TokenKind::Dot) if self.names_library(name) => self.long(name),
                Some(TokenKind::Dot) if self.names_enum(name) => self.qualified(name, None),
                _ => self.variable(name),
            },
            _ => return None,
        };
        loop {
            match self.kind(self.at) {
                Some(TokenKind::Dot) => {
                    let dot = Dot::Value(ty.clone());
                    self.index.dots.push((self.range(self.at).start, dot));
                    self.at += 1;
                    ty = match self.kind(self.at) {
                        Some(TokenKind::Ident(name)) => match self.list_member(name, ty.as_ref()) {
                            Some(gives) => gives,
                            None => self.member(name, ty),
                        },
                        _ => None,
                    };
                }
                // A `?` or a `!` gives what the `Ok` or the `Some` of the
                // value holds.
                Some(TokenKind::Question | TokenKind::Exclamation) => {
                    self.at += 1;
                    ty = match ty {
                        Some(Ty::Of(name, of)) if name == OPTION || name == RESULT => Some(*of),
                        _ => None,
                    };
                }
                Some(TokenKind::LeftBracket) if self.indexes() => ty = self.element(ty.as_ref()),
                Some(TokenKind::LeftBrace) if self.matches_here() => ty = self.arms(ty.as_ref()),
                _ => return Some(ty),
            }
        }
    }

    /// The name in front of a dot is a library here: a library has the
    /// name, and the name is no value. So a local name comes first, like
    /// the compiler takes it.
    fn names_library(&self, name: &str) -> bool {
        let known = self.known();
        if known.header(name).is_none() {
            return false;
        }
        let local = self
            .function
            .is_some_and(|function| self.index.local(function, name).is_some());
        let member = self.owner_name().is_some_and(|owner| {
            known.field(&owner, name).is_some() || known.method(&owner, name).is_some()
        });
        !local && !member && known.constant(name).is_none() && known.free(name).is_none()
    }

    /// A name with its library in front of it, from the library on:
    /// a call like `geo.area(2, 3)`, a struct value like
    /// `geo.Point { x: 1 y: 2 }`, or a constant or a function that takes
    /// no value, like `geo.TAU`.
    fn long(&mut self, library: &str) -> Option<Ty> {
        let symbol = Symbol::Library(library.to_string());
        self.index.name(&self.range(self.at), symbol, Role::Library);
        let dot = Dot::Library(library.to_string());
        self.index.dots.push((self.range(self.at + 1).start, dot));
        self.at += 2;
        let Some(TokenKind::Ident(name)) = self.kind(self.at) else {
            return None;
        };
        let range = self.range(self.at);
        let of = |symbol: Symbol| Symbol::Of {
            library: library.to_string(),
            symbol: Box::new(symbol),
        };
        match self.kind(self.at + 1) {
            // An enum of the library, with a case behind its dot.
            Some(TokenKind::Dot) if starts_capital(name) => self.qualified(name, Some(library)),
            Some(TokenKind::LeftParen) => {
                let symbol = of(Symbol::Function(name.clone()));
                self.index.name(&range, symbol, Role::Function);
                self.at += 2;
                let args = self.args();
                let known = self.known();
                let (_, function) = known.within(library).free(name)?;
                known.gives(function, None, &args)
            }
            Some(TokenKind::LeftBrace) if !self.condition && starts_capital(name) => {
                self.literal(name, Some(library))
            }
            _ => {
                self.at += 1;
                let known = self.known();
                let only = known.within(library);
                if let Some((_, constant)) = only.constant(name) {
                    let ty = constant.ty.clone();
                    let symbol = of(Symbol::Constant(name.clone()));
                    self.index.name(&range, symbol, Role::Constant);
                    return ty;
                }
                let (_, function) = only.free(name)?;
                let result = known.gives(function, None, &[]);
                let symbol = of(Symbol::Function(name.clone()));
                self.index.name(&range, symbol, Role::Function);
                result
            }
        }
    }

    /// A struct value, like `Point { x: 3 y: 4 }`, from its name on.
    /// `library` is the library written in front of the name.
    fn literal(&mut self, name: &str, library: Option<&str>) -> Option<Ty> {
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
        self.at += 2;
        let spaced = replace(&mut self.spaced, false);
        let blocks = self.tails.len();
        let mut values = Vec::new();
        loop {
            match (self.kind(self.at), self.kind(self.at + 1)) {
                // The `}` of an `if` that stands in the value of a field.
                (Some(TokenKind::RightBrace), _) if self.tails.len() > blocks => self.step(),
                (Some(TokenKind::RightBrace), _) => {
                    self.at += 1;
                    break;
                }
                (None | Some(TokenKind::Semicolon), _) => break,
                (Some(TokenKind::Ident(field)), Some(TokenKind::Colon)) => {
                    let range = self.range(self.at);
                    let symbol = Symbol::Field {
                        owner: name.to_string(),
                        name: field.clone(),
                    };
                    self.index.name(&range, symbol, Role::Field);
                    self.at += 2;
                    let ty = self.expr();
                    values.push((field.clone(), ty));
                }
                _ => self.step(),
            }
        }
        self.spaced = spaced;
        // The values of a template struct say what its `T` is.
        Some(self.known().valued(name, &values))
    }

    /// A bare name: a local, inside a method a field of its struct or a
    /// method of it, a constant, or a function. A method or a function
    /// that takes no value is called by its bare name. A name that is
    /// none of them has no meaning yet and no color.
    fn variable(&mut self, name: &str) -> Option<Ty> {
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
                let result = known.gives(method, receiver.as_ref(), &[]);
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
        // The name of a type is a value of reflection, a `Type`.
        if let Some(ty) = self.type_named(name) {
            let role = if name == ANY {
                Role::TypeParameter
            } else {
                Role::Type
            };
            self.index.name(&range, Symbol::Type(ty), role);
            return Some(Ty::Struct(META_TYPE.to_string()));
        }
        let known = self.known();
        let (_, function) = known.free(name)?;
        let result = known.gives(function, None, &[]);
        self.index
            .name(&range, Symbol::Function(name.to_string()), Role::Function);
        result
    }

    /// The name behind a `.`. With a `(` behind it a method. With none a
    /// field, or a method that takes no value and is called by its name.
    /// `ty` is the type in front of the dot.
    fn member(&mut self, name: &str, ty: Option<Ty>) -> Option<Ty> {
        let range = self.range(self.at);
        let call = self.kind(self.at + 1) == Some(&TokenKind::LeftParen);
        let role = if call { Role::Function } else { Role::Field };
        let Some(owner) = ty.as_ref().and_then(Ty::owner).map(str::to_string) else {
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
            return known.gives(method, ty.as_ref(), &args);
        }
        self.at += 1;
        let known = self.known();
        if known.field(&owner, &name).is_none()
            && let Some((_, method)) = known.method(&owner, &name)
        {
            let result = known.gives(method, ty.as_ref(), &[]);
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

/// Every value of the number type `one` is a value of `other` too, and
/// they are 2 types.
fn wider(one: &Ty, other: &Ty) -> bool {
    let compiler = |ty: &Ty| match ty {
        Ty::Real => Some(crate::typed::Type::Real),
        Ty::Float32 => Some(crate::typed::Type::Float32),
        Ty::Whole(whole) => Some(crate::typed::Type::Whole(*whole)),
        _ => None,
    };
    match (compiler(one), compiler(other)) {
        (Some(one), Some(other)) => one != other && number::fits(one, other),
        _ => false,
    }
}

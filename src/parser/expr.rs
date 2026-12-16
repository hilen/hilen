//! The values of a source: a number, a name, a call, a struct value, and
//! the operators between them in the order of math.

use std::mem::replace;

use super::{Parser, binary, types::long_list_type, unexpected};
use crate::{
    ast::{
        ARRAY, BinaryOp, Comparison, DICTIONARY, EMPTY, EXPECT, Expr, ExprKind, FieldInit, Lambda,
        Link, Logic, NEW, Named, Piece, TOLD, TYPE_OF, TypeName,
    },
    error::{Error, Pos},
    lexer::{Token, TokenKind},
    names::starts_capital,
};

impl Parser<'_> {
    /// A whole value, with `or` and `xor` binding loosest: `a or b and c`
    /// is `a or (b and c)`.
    pub(super) fn expr(&mut self) -> Result<Expr, Error> {
        let mut left = self.conjunction()?;
        while !self.line_ends() {
            let op = match self.peek() {
                TokenKind::Or => Logic::Or,
                TokenKind::Xor => Logic::Xor,
                _ => break,
            };
            let pos = self.advance().pos;
            let right = self.conjunction()?;
            left = logic(op, pos, left, right);
        }
        Ok(left)
    }

    fn conjunction(&mut self) -> Result<Expr, Error> {
        let mut left = self.negation()?;
        while self.peek() == &TokenKind::And && !self.line_ends() {
            let pos = self.advance().pos;
            let right = self.negation()?;
            left = logic(Logic::And, pos, left, right);
        }
        Ok(left)
    }

    /// `not` binds tighter than `and`, and looser than a comparison:
    /// `not a < b` is `not (a < b)`.
    fn negation(&mut self) -> Result<Expr, Error> {
        if self.peek() != &TokenKind::Not {
            return self.comparison();
        }
        let pos = self.advance().pos;
        let inner = self.negation()?;
        Ok(Expr {
            kind: ExprKind::Not(Box::new(inner)),
            pos,
        })
    }

    /// A sum, or a chain of comparisons between sums, like `0 <= x < 1`.
    /// The value is at the first operator.
    fn comparison(&mut self) -> Result<Expr, Error> {
        let first = self.sum()?;
        let mut links = Vec::new();
        while !self.line_ends() {
            let op = match self.peek() {
                TokenKind::EqualEqual => Comparison::Equal,
                TokenKind::NotEqual => Comparison::NotEqual,
                TokenKind::Less => Comparison::Less,
                TokenKind::LessEqual => Comparison::LessEqual,
                TokenKind::Greater => Comparison::Greater,
                TokenKind::GreaterEqual => Comparison::GreaterEqual,
                _ => break,
            };
            let pos = self.advance().pos;
            let right = self.sum()?;
            links.push(Link { op, pos, right });
        }
        let Some(pos) = links.first().map(|link| link.pos) else {
            return Ok(first);
        };
        Ok(Expr {
            kind: ExprKind::Compare {
                first: Box::new(first),
                links,
            },
            pos,
        })
    }

    fn sum(&mut self) -> Result<Expr, Error> {
        let mut left = self.product()?;
        loop {
            let op = match self.peek() {
                _ if self.line_ends() || self.next_value() => return Ok(left),
                TokenKind::Plus => BinaryOp::Add,
                TokenKind::Minus => BinaryOp::Subtract,
                _ => return Ok(left),
            };
            let pos = self.advance().pos;
            let right = self.product()?;
            left = binary(op, pos, left, right);
        }
    }

    fn product(&mut self) -> Result<Expr, Error> {
        let mut left = self.unary()?;
        loop {
            // A shift binds like `*` and `/`: it multiplies or divides
            // by a power of 2.
            let up = match self.peek() {
                _ if self.line_ends() => return Ok(left),
                TokenKind::Shl => Some(true),
                TokenKind::Shr => Some(false),
                _ => None,
            };
            if let Some(up) = up {
                let pos = self.advance().pos;
                let by = self.unary()?;
                left = Expr {
                    kind: ExprKind::Shift {
                        up,
                        value: Box::new(left),
                        by: Box::new(by),
                    },
                    pos,
                };
                continue;
            }
            let op = match self.peek() {
                TokenKind::Star => BinaryOp::Multiply,
                TokenKind::Slash => BinaryOp::Divide,
                TokenKind::Percent => BinaryOp::Remainder,
                _ => return Ok(left),
            };
            let pos = self.advance().pos;
            let right = self.unary()?;
            left = binary(op, pos, left, right);
        }
    }

    fn unary(&mut self) -> Result<Expr, Error> {
        if self.peek() != &TokenKind::Minus {
            return self.power();
        }
        self.notes.negations.push(self.at);
        let pos = self.advance().pos;
        let inner = self.unary()?;
        Ok(Expr {
            kind: ExprKind::Negate(Box::new(inner)),
            pos,
        })
    }

    fn power(&mut self) -> Result<Expr, Error> {
        let base = self.postfix()?;
        if self.peek() != &TokenKind::Caret || self.line_ends() {
            return Ok(base);
        }
        let pos = self.advance().pos;
        // The exponent is a unary, so `2^-x` works, `2^3^2` groups from the right,
        // and `-x^2` is the negative of `x^2` like on paper.
        let exponent = self.unary()?;
        Ok(binary(BinaryOp::Power, pos, base, exponent))
    }

    /// An atom with the fields and the method calls behind it, like
    /// `line.from.length()`.
    fn postfix(&mut self) -> Result<Expr, Error> {
        let mut expr = self.atom()?;
        loop {
            // A `{` behind a value on its line holds an arm for each case of
            // the value, like `ip { V4 4 V6 6 }`. The `{` of an `if` that
            // asks about the value is no such block.
            if self.peek() == &TokenKind::LeftBrace
                && !self.bare
                && !self.line_ends()
                && self.arms_at(1)
                && !matches!(expr.kind, ExprKind::If { .. })
            {
                expr = self.matching(expr)?;
                continue;
            }
            // A `[` right at a value is an index, like `xs[0]`. With a
            // space in front of it, it starts the next value of a list.
            if self.peek() == &TokenKind::LeftBracket && self.touches() {
                self.notes.index_brackets.push(self.at);
                let pos = self.advance().pos;
                let index = self.inside(|parser| parser.expr())?;
                self.expect(&TokenKind::RightBracket, "`]`")?;
                expr = Expr {
                    kind: ExprKind::Index {
                        base: Box::new(expr),
                        index: Box::new(index),
                    },
                    pos,
                };
                continue;
            }
            // A `?` right at a value passes its `Err` or its `None` up.
            if self.peek() == &TokenKind::Question && self.touches() {
                let pos = self.advance().pos;
                expr = Expr {
                    kind: ExprKind::Try(Box::new(expr)),
                    pos,
                };
                continue;
            }
            // A `!` right at a value gives what its `Ok` or its `Some`
            // holds, or stops the program.
            if self.peek() == &TokenKind::Exclamation && self.touches() {
                let pos = self.advance().pos;
                expr = Expr {
                    kind: ExprKind::Unwrap(Box::new(expr)),
                    pos,
                };
                continue;
            }
            if !self.eat(&TokenKind::Dot) {
                break;
            }
            let (name, pos) = self.name("a field or a method name")?;
            // A capital name behind the name of a type is a case of it,
            // like `Ip.V4`, and behind a library and a type, like
            // `geo.Ip.V4`. No field and no method has a capital first
            // letter.
            if let ExprKind::Variable(before) = &expr.kind
                && starts_capital(&name)
            {
                let ty = if starts_capital(before) {
                    Some(TypeName {
                        library: None,
                        name: before.clone(),
                        pos: expr.pos,
                        args: Vec::new(),
                        list: None,
                    })
                } else if self.peek() == &TokenKind::Dot && self.capital_at(1) {
                    self.advance();
                    let (case, case_pos) = self.name("a case")?;
                    let ty = TypeName {
                        library: Some(before.clone()),
                        name,
                        pos,
                        args: Vec::new(),
                        list: None,
                    };
                    expr = self.case(Some(ty), case, case_pos)?;
                    continue;
                } else {
                    None
                };
                if let Some(ty) = ty {
                    expr = self.case(Some(ty), name, pos)?;
                    continue;
                }
            }
            // A struct name behind a name and a dot is the struct of a
            // library, like `geo.Point { x: 1 y: 2 }`. No field has a
            // capital first letter.
            if let ExprKind::Variable(library) = &expr.kind
                && !self.bare
                && starts_capital(&name)
                && self.peek() == &TokenKind::LeftBrace
            {
                let library = Some(library.clone());
                self.advance();
                let fields = self.inits()?;
                let kind = ExprKind::Literal {
                    library,
                    name,
                    types: Vec::new(),
                    fields,
                };
                expr = Expr { kind, pos };
                continue;
            }
            let base = Box::new(expr);
            let types = if self.typed_call() {
                self.call_types()?
            } else {
                Vec::new()
            };
            let kind = if self.eat(&TokenKind::LeftParen) {
                let args = self.args()?;
                ExprKind::MethodCall {
                    base,
                    name,
                    args,
                    types,
                }
            } else {
                ExprKind::Field { base, name }
            };
            expr = Expr { kind, pos };
        }
        Ok(expr)
    }

    fn atom(&mut self) -> Result<Expr, Error> {
        let Token { kind, pos, .. } = self.advance();
        let kind = match kind {
            TokenKind::Number(number) => ExprKind::Number(number),
            TokenKind::Whole(number) => ExprKind::Whole(number),
            TokenKind::Imaginary(number) => ExprKind::Imaginary(number),
            TokenKind::Byte(byte) => ExprKind::Byte(byte),
            TokenKind::Text(text) => ExprKind::Text(text),
            TokenKind::True => ExprKind::Bool(true),
            TokenKind::False => ExprKind::Bool(false),
            TokenKind::SelfValue => ExprKind::SelfValue,
            TokenKind::If => return self.branch(pos),
            TokenKind::Match => {
                let value = self.condition()?;
                return self.matching(value);
            }
            TokenKind::Fn => return self.lambda(pos),
            TokenKind::LeftBracket => return self.list(pos),
            TokenKind::Ident(name) => {
                if let Some(list) = self.long_list(&name, pos)? {
                    return Ok(list);
                }
                if let Some(of) = self.type_of(&name, pos)? {
                    return Ok(of);
                }
                // A capital name with `()` is a case that holds values,
                // like `Circle(2)`. A function starts with a small letter.
                if starts_capital(&name)
                    && !self.line_ends()
                    && self.peek() == &TokenKind::LeftParen
                {
                    return self.case(None, name, pos);
                }
                // The values of a struct start with a small name. A `{`
                // with a case or a `_` behind it holds the arms of a match.
                let arms = self.arms_at(1);
                let types = if self.typed_call() {
                    self.call_types()?
                } else {
                    Vec::new()
                };
                if !self.line_ends() && self.eat(&TokenKind::LeftParen) {
                    let start = self.start();
                    let mut args = self.args()?;
                    match args.pop() {
                        Some(condition) if name == EXPECT && args.is_empty() => {
                            // The tokens end with the `)` of the call.
                            let close = self.tokens[self.at - 1].range.start;
                            ExprKind::Expect {
                                condition: Box::new(condition),
                                code: self.text[start..close].trim().to_string(),
                            }
                        }
                        last => {
                            args.extend(last);
                            ExprKind::Call { name, args, types }
                        }
                    }
                } else if !self.bare
                    && starts_capital(&name)
                    && !(arms && self.peek() == &TokenKind::LeftBrace)
                    && self.eat(&TokenKind::LeftBrace)
                {
                    let fields = self.inits()?;
                    ExprKind::Literal {
                        library: None,
                        name,
                        types: Vec::new(),
                        fields,
                    }
                } else if starts_capital(&name)
                    && self.touches()
                    && self.behind_types() == Some(TokenKind::Dot)
                {
                    // The types of a template enum in front of its case,
                    // like the `<F64>` of `Option<F64>.Some(5)`.
                    let types = self.written_types()?;
                    self.expect(&TokenKind::Dot, "`.`")?;
                    let (case, case_pos) = self.name("a case")?;
                    // The `Type` of a copy of a template or of a list type,
                    // like `Pair<F64>.type` or `Array<F64>.type`.
                    if case == TYPE_OF && self.peek() != &TokenKind::LeftParen {
                        let ty = if name == ARRAY || name == DICTIONARY {
                            long_list_type(&name, types, pos)?
                        } else {
                            TypeName {
                                library: None,
                                name,
                                pos,
                                args: types,
                                list: None,
                            }
                        };
                        return Ok(Expr {
                            kind: ExprKind::TypeOf(ty),
                            pos,
                        });
                    }
                    let ty = TypeName {
                        library: None,
                        name,
                        pos,
                        args: types,
                        list: None,
                    };
                    return self.case(Some(ty), case, case_pos);
                } else if !self.bare
                    && starts_capital(&name)
                    && self.touches()
                    && self.behind_types() == Some(TokenKind::LeftBrace)
                {
                    // The types of a template struct in front of its
                    // value, like the `<I64>` of `Pair<I64> { first: 1 second: 2 }`.
                    let types = self.written_types()?;
                    self.expect(&TokenKind::LeftBrace, "`{`")?;
                    let fields = self.inits()?;
                    ExprKind::Literal {
                        library: None,
                        name,
                        types,
                        fields,
                    }
                } else {
                    ExprKind::Variable(name)
                }
            }
            TokenKind::TextStart(first) => ExprKind::Format(self.pieces(first)?),
            TokenKind::LeftParen => {
                let outer = replace(&mut self.bare, false);
                let line = replace(&mut self.lines, false);
                let spaced = replace(&mut self.spaced, false);
                let inner = self.expr()?;
                self.expect(&TokenKind::RightParen, "`)`")?;
                self.bare = outer;
                self.lines = line;
                self.spaced = spaced;
                return Ok(inner);
            }
            other => return Err(unexpected("a number, a name or `(`", &other, pos)),
        };
        Ok(Expr { kind, pos })
    }

    /// A `<` right at the name of a function or a method starts the types
    /// of a template, like `from_json<Point>(text)`, when a `(` stands
    /// behind its `>`. A `<` with a space in front of it compares.
    fn typed_call(&self) -> bool {
        self.touches() && self.behind_types() == Some(TokenKind::LeftParen)
    }

    /// The token behind the `>` of types in `< >` that start at the next
    /// token, like the `(` of `<Point>(text)`. None when no such `< >`
    /// starts there.
    fn behind_types(&self) -> Option<TokenKind> {
        if self.peek() != &TokenKind::Less {
            return None;
        }
        let mut depth = 0_usize;
        let mut ahead = 0;
        loop {
            match self.peek_at(ahead) {
                TokenKind::Less => depth += 1,
                TokenKind::Greater => {
                    depth -= 1;
                    if depth == 0 {
                        return Some(self.peek_at(ahead + 1).clone());
                    }
                }
                TokenKind::Ident(_)
                | TokenKind::LeftBracket
                | TokenKind::RightBracket
                | TokenKind::Colon
                | TokenKind::Comma
                | TokenKind::Question
                | TokenKind::Dot
                | TokenKind::Arrow
                | TokenKind::LeftParen
                | TokenKind::RightParen => {}
                _ => return None,
            }
            ahead += 1;
        }
    }

    /// The types in `< >` behind the name of a template struct or enum in
    /// a value, which `behind_types` found.
    pub(super) fn written_types(&mut self) -> Result<Vec<TypeName>, Error> {
        self.notes.type_brackets.push(self.at);
        self.advance();
        let mut types = Vec::new();
        loop {
            types.push(self.type_name("a type")?);
            if !self.eat(&TokenKind::Comma) {
                break;
            }
        }
        self.notes.type_brackets.push(self.at);
        self.expect(&TokenKind::Greater, "`,` or `>`")?;
        Ok(types)
    }

    /// A function made in place with its head written, behind its `fn`,
    /// which stands at `pos`: the names it copies in `[ ]`, its parameters
    /// in `( )`, what it gives behind `->`, and its body, like
    /// `fn[step](a: F64) -> F64 { return a + step }`.
    fn lambda(&mut self, pos: Pos) -> Result<Expr, Error> {
        let captures = if self.peek() == &TokenKind::LeftBracket && self.touches() {
            self.notes.lambda_heads.push(self.at);
            self.advance();
            let mut names = Vec::new();
            while self.peek() != &TokenKind::RightBracket {
                // A name the function reads where it is has `&` in front.
                let lent = self.eat(&TokenKind::Ampersand);
                let (name, pos) = self.name("the name of a value it keeps")?;
                if lent {
                    self.lent.insert(pos);
                }
                names.push(Named { name, pos });
                if !self.eat(&TokenKind::Comma) {
                    break;
                }
            }
            self.expect(&TokenKind::RightBracket, "`,` or `]`")?;
            Some(names)
        } else {
            None
        };
        if self.touches() {
            self.notes.lambda_heads.push(self.at);
        }
        self.expect(
            &TokenKind::LeftParen,
            "`(` and the parameters of the function",
        )?;
        let params = self.inside(|parser| {
            let params = parser.bindings(&TokenKind::RightParen, "a parameter name", None)?;
            parser.expect(&TokenKind::RightParen, "`,` or `)`")?;
            Ok(params)
        })?;
        let result = if self.eat(&TokenKind::Arrow) {
            Some(self.inside(|parser| parser.type_name("a type"))?)
        } else {
            None
        };
        let body = self.block()?;
        Ok(Expr {
            kind: ExprKind::Lambda(Box::new(Lambda {
                captures,
                params,
                result,
                body,
            })),
            pos,
        })
    }

    /// The types in `< >` of a call, which `typed_call` found. A `_` is a
    /// type the values of the call tell.
    fn call_types(&mut self) -> Result<Vec<Option<TypeName>>, Error> {
        self.notes.type_brackets.push(self.at);
        self.advance();
        let mut types = Vec::new();
        loop {
            if matches!(self.peek(), TokenKind::Ident(name) if name == TOLD) {
                self.advance();
                types.push(None);
            } else {
                types.push(Some(self.type_name("a type")?));
            }
            if !self.eat(&TokenKind::Comma) {
                break;
            }
        }
        self.notes.type_brackets.push(self.at);
        self.expect(&TokenKind::Greater, "`,` or `>`")?;
        Ok(types)
    }

    /// The pieces of a text with values in braces, behind its start, whose
    /// letters are `first`. Each value is read like one in `( )`.
    fn pieces(&mut self, first: String) -> Result<Vec<Piece>, Error> {
        let mut pieces = vec![Piece::Letters(first)];
        loop {
            if let TokenKind::TextMiddle(_) | TokenKind::TextEnd(_) = self.peek() {
                return Err(Error::at(
                    self.advance().pos,
                    "a `{ }` in a text holds a value, write `\\{` for a `{` as a letter",
                ));
            }
            let outer = replace(&mut self.bare, false);
            let line = replace(&mut self.lines, false);
            let spaced = replace(&mut self.spaced, false);
            let value = self.expr()?;
            self.bare = outer;
            self.lines = line;
            self.spaced = spaced;
            pieces.push(Piece::Value(value));
            let Token { kind, pos, .. } = self.advance();
            match kind {
                TokenKind::TextMiddle(letters) => pieces.push(Piece::Letters(letters)),
                TokenKind::TextEnd(letters) => {
                    pieces.push(Piece::Letters(letters));
                    return Ok(pieces);
                }
                other => return Err(unexpected("`}`", &other, pos)),
            }
        }
    }

    /// The values of a call, behind its `(`.
    fn args(&mut self) -> Result<Vec<Expr>, Error> {
        let outer = replace(&mut self.bare, false);
        let line = replace(&mut self.lines, false);
        let spaced = replace(&mut self.spaced, false);
        let mut args = Vec::new();
        while self.peek() != &TokenKind::RightParen {
            let pos = self.tokens[self.at].pos;
            if self.eat(&TokenKind::Let) {
                let (name, _) = self.name("a name")?;
                let ty = if self.eat(&TokenKind::Colon) {
                    Some(self.type_name("a type")?)
                } else {
                    None
                };
                args.push(Expr {
                    kind: ExprKind::Fresh { name, ty },
                    pos,
                });
            } else {
                // A value lent to the call has `&` in front of it.
                let lent = self.eat(&TokenKind::Ampersand);
                let arg = self.expr()?;
                if lent {
                    self.lent.insert(arg.pos);
                }
                args.push(arg);
            }
            if !self.eat(&TokenKind::Comma) {
                break;
            }
        }
        self.expect(&TokenKind::RightParen, "`,` or `)`")?;
        self.bare = outer;
        self.lines = line;
        self.spaced = spaced;
        Ok(args)
    }

    /// `.type` behind a type name, from the name on, which stands at `pos`,
    /// like `Point.type`, or with the library in front, like
    /// `geo.Point.type`. None when no `.type` stands here.
    fn type_of(&mut self, name: &str, pos: Pos) -> Result<Option<Expr>, Error> {
        let named = |parser: &Self, ahead: usize| {
            parser.peek_at(ahead) == &TokenKind::Dot
                && matches!(parser.peek_at(ahead + 1), TokenKind::Ident(word) if word == TYPE_OF)
                && parser.peek_at(ahead + 2) != &TokenKind::LeftParen
        };
        let library = if starts_capital(name) && named(self, 0) {
            None
        } else if !starts_capital(name)
            && self.peek() == &TokenKind::Dot
            && self.capital_at(1)
            && named(self, 2)
        {
            self.advance();
            Some(name.to_string())
        } else {
            return Ok(None);
        };
        let (name, pos) = match library {
            Some(_) => self.name("a type")?,
            None => (name.to_string(), pos),
        };
        self.advance();
        self.advance();
        let ty = TypeName {
            library,
            name,
            pos,
            args: Vec::new(),
            list: None,
        };
        Ok(Some(Expr {
            kind: ExprKind::TypeOf(ty),
            pos,
        }))
    }

    /// `Array.new(..)`, `Array.empty()`, `Dictionary.new(..)` or
    /// `Dictionary.empty()` from the dot behind its first name, which
    /// stands at `pos`: the long forms of `[1 2]`, `[]`, `["a": 1]` and
    /// `[:]`. None when no such call stands here.
    fn long_list(&mut self, name: &str, pos: Pos) -> Result<Option<Expr>, Error> {
        let made =
            matches!(self.peek_at(1), TokenKind::Ident(word) if word == NEW || word == EMPTY);
        if (name != ARRAY && name != DICTIONARY)
            || self.peek() != &TokenKind::Dot
            || !made
            || self.peek_at(2) != &TokenKind::LeftParen
        {
            return Ok(None);
        }
        self.advance();
        let (word, _) = self.name("`new` or `empty`")?;
        self.advance();
        let array = name == ARRAY;
        let kind = if word == EMPTY {
            self.expect(&TokenKind::RightParen, "`)`, an empty list takes no value")?;
            if array {
                ExprKind::Array(Vec::new())
            } else {
                ExprKind::Dict(Vec::new())
            }
        } else if array {
            ExprKind::Array(self.args()?)
        } else {
            ExprKind::Dict(self.pairs()?)
        };
        Ok(Some(Expr { kind, pos }))
    }

    /// The `key: value` pairs of `Dictionary.new(..)`, after its `(`, with
    /// a `,` between 2 of them.
    fn pairs(&mut self) -> Result<Vec<(Expr, Expr)>, Error> {
        let outer = replace(&mut self.bare, false);
        let line = replace(&mut self.lines, false);
        let spaced = replace(&mut self.spaced, false);
        let mut pairs = Vec::new();
        while self.peek() != &TokenKind::RightParen {
            let key = self.expr()?;
            self.expect(&TokenKind::Colon, "`:` and the value of the key")?;
            let value = self.expr()?;
            pairs.push((key, value));
            if !self.eat(&TokenKind::Comma) {
                break;
            }
        }
        self.expect(&TokenKind::RightParen, "`,` or `)`")?;
        self.bare = outer;
        self.lines = line;
        self.spaced = spaced;
        Ok(pairs)
    }

    /// The `field: value` pieces of a struct value, after its `{`. They
    /// have no `,` between them, each is known by its `:`.
    fn inits(&mut self) -> Result<Vec<FieldInit>, Error> {
        let line = replace(&mut self.lines, false);
        let spaced = replace(&mut self.spaced, false);
        let mut fields = Vec::new();
        while self.peek() != &TokenKind::RightBrace {
            let wanted = if fields.is_empty() {
                "a field name"
            } else {
                "a field name or `}`"
            };
            let (name, pos) = self.name(wanted)?;
            self.expect(&TokenKind::Colon, "`:`")?;
            let value = self.expr()?;
            fields.push(FieldInit { name, pos, value });
            self.no_comma("the values of a struct have no `,` between them")?;
        }
        self.expect(&TokenKind::RightBrace, "`}`")?;
        self.lines = line;
        self.spaced = spaced;
        Ok(fields)
    }
}

impl Parser<'_> {
    /// Reads a piece that a bracket holds: there a line break ends no
    /// value, and a `{` behind a name starts a struct value.
    fn inside<T>(&mut self, read: impl FnOnce(&mut Self) -> Result<T, Error>) -> Result<T, Error> {
        let outer = replace(&mut self.bare, false);
        let line = replace(&mut self.lines, false);
        let spaced = replace(&mut self.spaced, false);
        let found = read(self);
        self.bare = outer;
        self.lines = line;
        self.spaced = spaced;
        found
    }

    /// An array value, like `[3 1 4]`, or a dictionary value, like
    /// `[V4: 32 V6: 128]`, behind its `[`, which stands at `pos`. Like the
    /// values of a case they have no `,` between them, so a `-` with a
    /// space in front of it and none behind it starts the next value.
    fn list(&mut self, pos: Pos) -> Result<Expr, Error> {
        let kind = self.inside(|parser| {
            parser.spaced = true;
            if parser.eat(&TokenKind::Colon) {
                parser.expect(&TokenKind::RightBracket, "`]`")?;
                return Ok(ExprKind::Dict(Vec::new()));
            }
            if parser.eat(&TokenKind::RightBracket) {
                return Ok(ExprKind::Array(Vec::new()));
            }
            let first = parser.expr()?;
            if !parser.eat(&TokenKind::Colon) {
                let mut elements = vec![first];
                while !parser.eat(&TokenKind::RightBracket) {
                    parser.no_comma("the values of an array have no `,` between them")?;
                    elements.push(parser.expr()?);
                }
                return Ok(ExprKind::Array(elements));
            }
            let mut entries = vec![(first, parser.expr()?)];
            while !parser.eat(&TokenKind::RightBracket) {
                parser.no_comma("the values of a dictionary have no `,` between them")?;
                let key = parser.expr()?;
                parser.expect(&TokenKind::Colon, "`:`")?;
                entries.push((key, parser.expr()?));
            }
            Ok(ExprKind::Dict(entries))
        })?;
        Ok(Expr { kind, pos })
    }
}

fn logic(op: Logic, pos: Pos, left: Expr, right: Expr) -> Expr {
    Expr {
        kind: ExprKind::Logic {
            op,
            left: Box::new(left),
            right: Box::new(right),
        },
        pos,
    }
}

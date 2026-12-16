use super::{Error, Expr, ExprKind, Parser, TokenKind, TypeName, starts_capital};

impl Parser<'_> {
    /// An atom with the fields and the method calls behind it, like
    /// `line.from.length()`.
    pub(super) fn postfix(&mut self) -> Result<Expr, Error> {
        if matches!(self.peek(), TokenKind::Ident(word) if word == "spawn" || word == "detach")
            && matches!(self.peek_at(1), TokenKind::Ident(_) | TokenKind::SelfValue)
        {
            let token = self.advance();
            let detached = matches!(token.kind, TokenKind::Ident(word) if word == "detach");
            let call = Box::new(self.postfix()?);
            return Ok(Expr {
                kind: ExprKind::Schedule { call, detached },
                pos: token.pos,
            });
        }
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
}

use super::{Kind, MISSING, Read, Tree};
use crate::{
    ast::{Bind, Block, Comparison, EXPECT, Expr, ExprKind as E, FieldInit, Lambda, Link, Logic, Named, Piece, Statement as S, TypeName},
    lexer::TokenKind as T,
    parser::{cases::nested::{Pattern, Row, expand}, heads::operator},
};

impl Tree<'_> {
    fn pattern(&self, id: usize) -> Read<Pattern> {
        let n = &self.nodes[id];
        let pos = self.pos(n.token);
        let word = self.word(n.token);
        let name = (word != "_").then_some(word);
        let ty = self.optional_type(n.parts[0])?;
        if n.kind == Kind::Bind {
            return Ok(Pattern::Name(Bind { name, pos, ty }));
        }
        let binds = n.parts[1..].iter().map(|&child| self.pattern(child)).collect::<Read<_>>()?;
        Ok(Pattern::Head { case: name, owner: ty, pos, binds })
    }

    fn args(&self, group: usize) -> Read<Vec<Expr>> {
        self.nodes[group].parts.iter().map(|&child| self.expr(child)).collect()
    }

    fn call_types(&self, group: usize) -> Read<Vec<Option<TypeName>>> {
        self.nodes[group].parts.iter().map(|&child| self.optional_type(child)).collect()
    }

    fn boxed(&self, id: usize) -> Read<Box<Expr>> {
        Ok(Box::new(self.expr(id)?))
    }

    pub(super) fn expr(&self, id: usize) -> Read<Expr> {
        let node = &self.nodes[id];
        let at = node.token;
        let pos = self.pos(at);
        let token = &self.tokens[at].kind;
        let p = &node.parts;
        let kind = match node.kind {
            Kind::Atom => match token {
                T::True => E::Bool(true),
                T::False => E::Bool(false),
                T::Number(n) => E::Number(*n),
                T::Whole(n) => E::Whole(*n),
                T::Imaginary(n) => E::Imaginary(*n),
                T::Byte(byte) => E::Byte(*byte),
                T::Text(text) => E::Text(text.clone()),
                T::SelfValue => E::SelfValue,
                _ => return Err(()),
            },
            Kind::Variable => E::Variable(self.word(at)),
            Kind::TypeOf => E::TypeOf(self.ty(id)?),
            Kind::Unary => {
                let value = self.boxed(p[0])?;
                match token {
                    T::Not => E::Not(value),
                    T::Minus => E::Negate(value),
                    T::Exclamation => E::Unwrap(value),
                    T::Question => E::Try(value),
                    _ => return Err(()),
                }
            }
            Kind::Binary => {
                let left = self.boxed(p[0])?;
                let right = self.boxed(p[1])?;
                match token {
                    T::And | T::Or | T::Xor => {
                        let op = match token { T::And => Logic::And, T::Or => Logic::Or, _ => Logic::Xor };
                        E::Logic { op, left, right }
                    }
                    T::Shl | T::Shr => E::Shift { up: *token == T::Shl, value: left, by: right },
                    _ => E::Binary { op: operator(token).ok_or(())?, left, right },
                }
            }
            Kind::Comparison => {
                let mut links = Vec::new();
                for pair in p[1..].chunks_exact(2) {
                    let op = match self.tokens[pair[0]].kind {
                        T::EqualEqual => Comparison::Equal,
                        T::NotEqual => Comparison::NotEqual,
                        T::Less => Comparison::Less,
                        T::LessEqual => Comparison::LessEqual,
                        T::Greater => Comparison::Greater,
                        T::GreaterEqual => Comparison::GreaterEqual,
                        _ => return Err(()),
                    };
                    links.push(Link { op, pos: self.pos(pair[0]), right: self.expr(pair[1])? });
                }
                E::Compare { first: self.boxed(p[0])?, links }
            }
            Kind::Call => {
                let name = self.word(at);
                let mut args = self.args(p[1])?;
                if name == EXPECT && args.len() == 1 {
                    let start = self.tokens[p[2]].range.start;
                    let end = self.tokens[node.end - 1].range.start;
                    E::Expect { condition: Box::new(args.remove(0)), code: self.text[start..end].trim().to_owned() }
                } else {
                    E::Call { name, types: self.call_types(p[0])?, args }
                }
            }
            Kind::Member => E::Field { base: self.boxed(p[0])?, name: self.word(at) },
            Kind::MethodCall => E::MethodCall {
                base: self.boxed(p[0])?, name: self.word(at), types: self.call_types(p[1])?, args: self.args(p[2])?,
            },
            Kind::Index => E::Index { base: self.boxed(p[0])?, index: self.boxed(p[1])? },
            Kind::Schedule => E::Schedule { call: self.boxed(p[0])?, detached: self.word(at) == "detach" },
            Kind::Fresh => E::Fresh { name: self.word(p[0]), ty: self.optional_type(p[1])? },
            Kind::Literal => {
                let mut fields = Vec::new();
                for &child in &p[2..] {
                    let init = &self.nodes[child];
                    fields.push(FieldInit {
                        name: self.word(init.token), pos: self.pos(init.token), value: self.expr(init.parts[0])?,
                    });
                }
                E::Literal { name: self.word(at), library: self.library(p[0]), types: self.type_args(p[1])?, fields }
            }
            Kind::CaseValue => E::Case {
                ty: self.optional_type(p[0])?, name: self.word(at),
                args: (p[1] != MISSING).then(|| self.args(p[1])).transpose()?,
            },
            Kind::ArrayValue => E::Array(self.args(id)?),
            Kind::DictionaryValue => {
                let mut pairs = Vec::new();
                for pair in p.chunks_exact(2) {
                    pairs.push((self.expr(pair[0])?, self.expr(pair[1])?));
                }
                E::Dict(pairs)
            }
            Kind::Interpolated => {
                let mut pieces = vec![Piece::Letters(self.word(at))];
                for pair in p[1..].chunks_exact(2) {
                    pieces.push(Piece::Value(self.expr(pair[0])?));
                    pieces.push(Piece::Letters(self.word(pair[1])));
                }
                E::Format(pieces)
            }
            Kind::Branch => E::If {
                condition: self.boxed(p[0])?, then: self.block(p[1])?,
                otherwise: (p[2] != MISSING).then(|| self.block(p[2])).transpose()?,
            },
            Kind::Lambda => {
                let captures = (p[0] != MISSING).then(|| self.nodes[p[0]].parts.iter().map(|&name| {
                    Named { name: self.word(name), pos: self.pos(name), default: None }
                }).collect());
                E::Lambda(Box::new(Lambda {
                    captures, params: self.params(p[1])?.0, result: self.optional_type(p[2])?, body: self.block(p[3])?,
                }))
            }
            Kind::MatchValue => {
                let mut rows = Vec::new();
                for &child in &p[2..] {
                    let arm = &self.nodes[child].parts;
                    rows.push(Row::new(self.pattern(arm[0])?, self.block(arm[1])?));
                }
                E::Match {
                    value: self.boxed(p[0])?, arms: expand(rows, self.text).map_err(|_| ())?, open: self.pos(p[1]),
                }
            }
            _ => return Err(()),
        };
        Ok(Expr { kind, pos })
    }

    pub(super) fn block(&self, id: usize) -> Read<Block> {
        let node = &self.nodes[id];
        if node.kind == Kind::Tail {
            return Ok(Block { statements: vec![], tail: Some(self.boxed(node.parts[0])?), end: self.pos(node.token) });
        }
        let mut statements = Vec::new();
        let mut tail = None;
        for &child in &node.parts {
            let item = &self.nodes[child];
            let at = item.token;
            let pos = self.pos(at);
            let p = &item.parts;
            let statement = match item.kind {
                Kind::Tail => {
                    tail = Some(self.boxed(p[0])?);
                    continue;
                }
                Kind::Declare => S::Declare {
                    name: self.word(at), pos, ty: self.optional_type(p[0])?, value: self.expr(p[1])?,
                },
                Kind::Guard => S::Guard {
                    target: self.expr(p[0])?, ty: self.optional_type(p[1])?, pos,
                    value: self.expr(p[2])?, otherwise: self.block(p[3])?, fresh: self.tokens[p[4]].kind == T::Let,
                },
                Kind::Assign => S::Assign { target: self.expr(p[0])?, pos, value: self.expr(p[1])? },
                Kind::Update => S::Update {
                    target: self.expr(p[0])?, pos, value: if p[1] == MISSING {
                        Expr { pos, kind: E::Whole(1) }
                    } else { self.expr(p[1])? },
                },
                Kind::Discard => S::Drop { value: self.expr(p[0])?, pos },
                Kind::Evaluate => S::Expr(self.expr(p[0])?),
                Kind::WhileLoop => S::While { condition: self.expr(p[0])?, body: self.block(p[1])? },
                Kind::EachLoop => S::Each {
                    name: self.word(at), pos, ty: self.optional_type(p[0])?, list: self.expr(p[1])?, body: self.block(p[2])?,
                },
                Kind::ForLoop => S::For {
                    name: self.word(at), pos, ty: self.optional_type(p[0])?, from: self.expr(p[1])?,
                    to: self.expr(p[2])?, inclusive: self.tokens[p[3]].kind == T::DotDotEqual, body: self.block(p[4])?,
                },
                Kind::Leave => S::Return { value: (p[0] != MISSING).then(|| self.expr(p[0])).transpose()?, pos },
                Kind::BreakLoop => S::Break(pos),
                Kind::ContinueLoop => S::Continue(pos),
                _ => return Err(()),
            };
            statements.push(statement);
        }
        Ok(Block { statements, tail, end: self.pos(node.end - 1) })
    }
}

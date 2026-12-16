//! A guard: a value for a name or a place that unwraps an `Option` or a
//! `Result`, like `next = cur.next else { break }`. The value of the
//! `Some` or the `Ok` goes to the name, and on `None` or an `Err` the
//! `else` block runs. That block leaves, or it gives the value itself. The
//! block cannot see the error of an `Err`.
//!
//! Like a match, a guard reads a local or a field of one where it is, but
//! a local that holds a heap moves into a local no name can mean, like
//! most other values. It asks for the number of its case with an `if`.

use super::{
    body::{Kind, Local, Scope},
    cases::{case_of, number},
    expr::unknown,
    heap::{is_named, is_place},
};
use crate::{
    ast::{self, Block, Comparison, ExprKind as Source, TypeName},
    error::{Error, Pos},
    layout::case_parts,
    typed::{self, Expr, ExprKind, Place, Statement as Step, Type, heap::HeapOp},
};

impl<'a> Scope<'a> {
    /// The guard `target = value else { .. }`, or `target: ty = value
    /// else { .. }` for a new name with its type written. `fresh` says
    /// the guard has `let` in front, so its name is new.
    pub(super) fn guard(
        &mut self,
        target: &'a ast::Expr,
        written: Option<&'a TypeName>,
        fresh: bool,
        pos: Pos,
        value: &'a ast::Expr,
        otherwise: &'a Block,
    ) -> Result<Step, Error> {
        let new = match &target.kind {
            Source::Variable(name)
                if written.is_some() || fresh || self.is_new(name, target.pos)? =>
            {
                Some(name.as_str())
            }
            _ => None,
        };
        let Some(name) = new else {
            self.changes_known(target)?;
            let (place, wanted) = self.target(target, pos)?;
            let found = self.guarded(value, otherwise, Some(wanted), new.is_some())?;
            let found = self.fitted(found, wanted, value.pos)?;
            return Ok(Step::Set {
                place,
                value: found,
                first: false,
            });
        };
        self.can_declare(name, target.pos)?;
        if fresh && self.find(name).is_some() {
            return Err(Error::at(
                target.pos,
                format!("`{name}` is already defined in this function"),
            ));
        }
        let Some(written) = written else {
            let found = self.guarded(value, otherwise, None, true)?;
            let found = self.taken(found, value.pos)?;
            let ty = found.ty;
            self.note_name(target.pos, ty);
            return self.first_value(name, ty, found, Some(target.pos), value.pos);
        };
        if self.find(name).is_some() {
            return Err(Error::at(
                target.pos,
                format!("`{name}` is already defined in this function"),
            ));
        }
        let wanted = self.written(written)?;
        let found = self.guarded(value, otherwise, Some(wanted), new.is_some())?;
        let (found, fits) = self.coerce_at(found, wanted, value.pos)?;
        if !fits {
            return Err(self.declared_as(name, wanted, found.ty, value.pos));
        }
        let found = self.taken(found, value.pos)?;
        self.first_value(name, wanted, found, None, value.pos)
    }

    /// The value the `Some` or the `Ok` of `source` holds, or what the
    /// `else` block gives. `wanted` is the type of the place the value
    /// goes to, when it is known.
    fn guarded(
        &mut self,
        source: &'a ast::Expr,
        otherwise: &'a Block,
        wanted: Option<Type>,
        binding: bool,
    ) -> Result<Expr, Error> {
        let value = self.value(source)?;
        let tables = self.tables;
        let owner = match self.now(value.ty) {
            // The pass that knows the type reads the guard again.
            Type::Unknown | Type::Args(_) => {
                self.block(otherwise, wanted)?;
                return Ok(unknown());
            }
            Type::Struct(owner) => owner,
            other => return Err(not_wrapped(&self.a(other), source.pos)),
        };
        let wraps = tables.copied[owner]
            .is_some_and(|(template, _)| tables.is_option(template) || tables.is_result(template));
        if !wraps {
            return Err(not_wrapped(&self.a(value.ty), source.pos));
        }
        // `Some` and `Ok` are case 0, and each holds 1 value.
        let Some(&payload) = tables.structs[owner].cases[0].data.first() else {
            return Err(Error::at(
                source.pos,
                "a bare `Result` holds no value, so an `else` behind it has nothing to give",
            ));
        };
        // A value that moves and stands in a place other than a local is
        // read where it is, and a heap there gives a `Weak` to it. One that
        // does not move is read where it is in a local or a field of one,
        // only the `Some` or the `Ok` reads it.
        let moving = self.tables.moves(value.ty);
        let local = matches!(value.kind, ExprKind::Local(_));
        let loan = if binding && otherwise.leaves() && !matches!(payload, Type::Heap(_)) {
            self.loan_source(&value, source.pos)
        } else {
            None
        };
        let in_place = if loan.is_some() {
            false
        } else if moving {
            !local && is_place(&value)
        } else {
            is_named(&value)
        };
        let held_type = match payload {
            Type::Heap(at) if in_place => Type::Weak(at),
            other => other,
        };
        let held = (!in_place).then(|| {
            self.locals.push(Local {
                name: "",
                ty: value.ty,
                kind: if loan.is_some() {
                    Kind::Lent(None)
                } else {
                    Kind::Variable
                },
                declared: None,
                known: None,
            });
            self.locals.len() - 1
        });
        if let (Some(local), Some(root)) = (held, loan) {
            self.loans.add(local, root, source.pos);
        }
        let before = self.moved.clone();
        let block = self.block(otherwise, Some(wanted.unwrap_or(held_type)))?;
        let ended = self.branch_ends(&before);
        let mut ends = vec![before.clone()];
        if !otherwise.leaves() {
            ends.push(ended);
        }
        self.joined(&before, ends);
        if !otherwise.leaves() {
            let gives = block.ty();
            let pos = otherwise
                .tail
                .as_ref()
                .map_or(otherwise.end, |tail| tail.pos);
            if gives == Type::Unit {
                return Err(Error::at(
                    pos,
                    format!(
                        "this `else` leaves with `return`, `break`, `continue` or `exit`, or it gives {}",
                        self.a(held_type)
                    ),
                ));
            }
            if !self.meet(gives, held_type) {
                return Err(Error::at(
                    pos,
                    format!(
                        "this `else` gives {}, but the value in front of it holds {}",
                        self.a(gives),
                        self.a(held_type)
                    ),
                ));
            }
        }
        let reals = case_parts(&self.tables.structs, owner, 0);
        // A value that holds a heap is never copied: a local moves into
        // the guard, and any other value is read where it is.
        let value = if moving
            && loan.is_none()
            && (local
                || matches!(value.kind, ExprKind::Call { function, .. } if self.lookup(function)))
        {
            self.taken(value, source.pos)?
        } else {
            value
        };
        let base = match held {
            Some(held) => self.local(held),
            None => value.clone(),
        };
        let part = |reals| Expr {
            kind: ExprKind::Part {
                base: Box::new(base.clone()),
                reals,
            },
            ty: Type::Real,
        };
        let condition = Expr {
            kind: ExprKind::Compare {
                first: Box::new(case_of(base.clone())),
                links: vec![(Comparison::Equal, number(0, source.pos)?)],
                calls: Vec::new(),
            },
            ty: Type::Bool,
        };
        let given = match held {
            None => {
                let read = Expr {
                    ty: payload,
                    ..part(reals)
                };
                self.taken(read, source.pos)?
            }
            Some(held) if moving => Expr {
                kind: ExprKind::Heap(HeapOp::Move { local: held, reals }),
                ty: held_type,
            },
            Some(_) => Expr {
                ty: held_type,
                ..part(reals)
            },
        };
        let chosen = Expr {
            kind: ExprKind::If {
                condition: Box::new(condition),
                then: typed::Block {
                    drops: Vec::new(),
                    lines: None,
                    steps: Vec::new(),
                    tail: Some(Box::new(given)),
                },
                otherwise: block,
            },
            ty: held_type,
        };
        let Some(held) = held else {
            return Ok(chosen);
        };
        let place = Place {
            local: held,
            reals: 0..self.size(value.ty),
            hops: Vec::new(),
            ty: value.ty,
        };
        Ok(Expr {
            kind: ExprKind::Block(typed::Block {
                drops: Vec::new(),
                lines: None,
                steps: vec![Step::Set {
                    place,
                    value,
                    first: false,
                }],
                tail: Some(Box::new(chosen)),
            }),
            ty: held_type,
        })
    }
}

/// The error for an `else` behind a value that is no `Option` and no
/// `Result`, which is `what`.
fn not_wrapped(what: &str, pos: Pos) -> Error {
    Error::at(
        pos,
        format!("an `else` behind a value unwraps an `Option` or a `Result`, but this is {what}"),
    )
}

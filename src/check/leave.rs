//! The 2 ways out of a function before its end: `return`, and a `?`
//! behind a value, which passes an `Err` or a `None` up to the caller.

use super::{
    body::{Kind, Local, Scope},
    expr::unknown,
    names::MAIN,
};
use crate::{
    ast,
    error::{Error, Pos},
    typed::{self, Expr, ExprKind, Place, Statement as Step, Type, heap::HeapOp},
};

impl<'a> Scope<'a> {
    /// `return`, with its value when it has one. `pos` is the place of
    /// the word.
    pub(super) fn returned(
        &mut self,
        value: Option<&'a ast::Expr>,
        pos: Pos,
    ) -> Result<Step, Error> {
        if self.valued.is_some() {
            return Err(Error::at(pos, "`return` stands only in a function"));
        }
        if self.floor.is_some() {
            return Err(Error::at(
                pos,
                "`return` leaves a named function, a function written in place has none",
            ));
        }
        let name = self.signature.name;
        let wanted = self.signature.written;
        let value = match (value, wanted) {
            (Some(source), Some(wanted)) => Some(self.typed(source, wanted)?),
            (Some(source), None) => {
                // The `return` before this one says what the place wants.
                self.hint = self.returns;
                Some(self.value(source)?)
            }
            (None, Some(wanted)) if wanted != Type::Unit => {
                return Err(Error::at(
                    pos,
                    format!(
                        "`{name}` must give a `{}`, so this `return` needs a value",
                        self.type_name(wanted)
                    ),
                ));
            }
            (None, _) => None,
        };
        let ty = value.as_ref().map_or(Type::Unit, |value| value.ty);
        if wanted.is_none() {
            match self.returns {
                None => self.returns = Some(ty),
                Some(known) => {
                    if !self.meet(known, ty) {
                        return Err(Error::at(
                            pos,
                            format!(
                                "this `return` gives {}, but the one before it gives {}",
                                self.a(ty),
                                self.a(known)
                            ),
                        ));
                    }
                }
            }
        }
        Ok(Step::Return(value))
    }

    /// A value with a `?` behind it, which stands at `pos`. The value is
    /// kept in a local no name can mean. The `Ok` or the `Some` of it
    /// gives what it holds, any other case leaves the function.
    /// `hint` is the type the place of the whole has, which the `Some` or
    /// the `Ok` of the value holds.
    pub(super) fn try_value(
        &mut self,
        inner: &'a ast::Expr,
        hint: Option<Type>,
        pos: Pos,
    ) -> Result<Expr, Error> {
        if self.valued.is_some() {
            return Err(Error::at(pos, "a `?` stands only in a function"));
        }
        if self.floor.is_some() {
            return Err(Error::at(
                pos,
                "a `?` leaves a named function, a function written in place has none",
            ));
        }
        self.wrapped = hint;
        let value = self.value(inner)?;
        let tables = self.tables;
        let found = self.now(value.ty);
        let kind = match found {
            Type::Unknown => return Ok(unknown()),
            Type::Struct(owner) => tables.copied[owner].and_then(|(template, _)| {
                if tables.is_option(template) {
                    Some((owner, true))
                } else if tables.is_result(template) {
                    Some((owner, false))
                } else {
                    None
                }
            }),
            _ => None,
        };
        let Some((owner, option)) = kind else {
            return Err(Error::at(
                pos,
                format!(
                    "a `?` stands behind a `Result` or an optional value, but this is {}",
                    self.a(found)
                ),
            ));
        };
        let stops = self.signature.name == MAIN && self.signature.owner.is_none();
        if stops && option {
            return Err(Error::at(
                pos,
                "a `?` in `main` stands behind a `Result`, whose `Err` says why the program ends, use `!` to stop the program on a `None`",
            ));
        }
        self.tries.push((pos, option));
        let held = self.locals.len();
        self.locals.push(Local {
            name: "",
            ty: found,
            kind: Kind::Variable,
            declared: None,
            known: None,
        });
        let place = Place {
            local: held,
            reals: 0..self.size(found),
            hops: Vec::new(),
            ty: found,
        };
        // The first case is the `Ok` or the `Some`. Its value lies behind
        // the number of the case.
        let holds = tables.structs[owner]
            .cases
            .first()
            .and_then(|case| case.data.first());
        // A value that holds a heap moves out of the local, which is never
        // read again.
        let tail = holds.map(|ty| {
            let reals = 1..1 + self.size(*ty);
            let kind = if tables.owning(*ty) {
                ExprKind::Heap(HeapOp::Move { local: held, reals })
            } else {
                ExprKind::Part {
                    base: Box::new(self.local(held)),
                    reals,
                }
            };
            Box::new(Expr { kind, ty: *ty })
        });
        let value = self.taken(value, inner.pos)?;
        let ty = tail.as_ref().map_or(Type::Unit, |tail| tail.ty);
        let steps = vec![
            Step::Set { place, value },
            Step::Bail {
                held,
                option,
                stops,
            },
        ];
        Ok(Expr {
            kind: ExprKind::Block(typed::Block { steps, tail }),
            ty,
        })
    }

    /// Each `?` of the body passes a value up that the function can give:
    /// an `Err` needs a function that gives a `Result`, and a `None` one
    /// that gives an optional value. `gives` is what the function gives.
    pub(super) fn tries_fit(&self, gives: Type) -> Result<(), Error> {
        let tables = self.tables;
        let name = self.signature.name;
        if name == MAIN && self.signature.owner.is_none() {
            return Ok(());
        }
        let template = match gives {
            Type::Unknown => return Ok(()),
            Type::Struct(owner) => tables.copied[owner].map(|(template, _)| template),
            _ => None,
        };
        for (pos, option) in &self.tries {
            let fits = template.is_some_and(|template| {
                if *option {
                    tables.is_option(template)
                } else {
                    tables.is_result(template)
                }
            });
            if fits {
                continue;
            }
            let (passed, needed) = if *option {
                ("a `None`", "an optional value")
            } else {
                ("an `Err`", "a `Result`")
            };
            return Err(Error::at(
                *pos,
                format!(
                    "this `?` passes {passed} up, so `{name}` has to give {needed}, but it gives {}",
                    self.a(gives)
                ),
            ));
        }
        Ok(())
    }
}

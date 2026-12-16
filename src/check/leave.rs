//! The 2 ways out of a function before its end: `return`, and a `?`
//! behind a value, which passes an `Err` or a `None` up to the caller.

use super::{
    body::{Kind, Local, Scope},
    expr::unknown,
    heap::is_place,
    names::MAIN,
};
use crate::{
    ast,
    error::{Error, Pos},
    layout::case_parts,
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
            return self.lambda_return(value, pos);
        }
        let name = self.signature.name;
        let wanted = self.signature.written;
        let source = value;
        let value = match (value, wanted) {
            (Some(source), Some(wanted)) => Some(self.typed(source, wanted)?),
            (Some(source), None) => {
                // The `return` before this one says what the place wants.
                self.hint = self.returns;
                let value = self.value(source)?;
                Some(self.taken(value, source.pos)?)
            }
            (None, Some(wanted)) if wanted != Type::Unit => {
                return Err(Error::at(
                    pos,
                    format!(
                        "`{name}` must give {}, so this `return` needs a value",
                        self.a(wanted)
                    ),
                ));
            }
            (None, _) => None,
        };
        let ty = value.as_ref().map_or(Type::Unit, |value| value.ty);
        let drops = self.left_function(pos, source.zip(value.as_ref()));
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
        Ok(Step::Return(value, drops))
    }

    /// A `return` in the body of a function made in place, which leaves
    /// only that function. Only one with its head written has a `return`.
    fn lambda_return(&mut self, value: Option<&'a ast::Expr>, pos: Pos) -> Result<Step, Error> {
        let Some((written, returns)) = self.lambda else {
            return Err(Error::at(
                pos,
                "`return` leaves a function, and a function written in place leaves with its value. Write its head, like `fn(a: F64) -> F64 { return 2 * a }`",
            ));
        };
        let source = value;
        let value = match (value, written) {
            (Some(source), Some(wanted)) => Some(self.typed(source, wanted)?),
            (Some(source), None) => {
                self.hint = returns;
                let value = self.value(source)?;
                Some(self.taken(value, source.pos)?)
            }
            (None, Some(wanted)) if wanted != Type::Unit => {
                return Err(Error::at(
                    pos,
                    format!(
                        "this function must give {}, so this `return` needs a value",
                        self.a(wanted)
                    ),
                ));
            }
            (None, _) => None,
        };
        let ty = value.as_ref().map_or(Type::Unit, |value| value.ty);
        let drops = self.left_function(pos, source.zip(value.as_ref()));
        if written.is_none() {
            match returns {
                None => self.lambda = Some((None, Some(ty))),
                Some(known) if !self.meet(known, ty) => {
                    return Err(Error::at(
                        pos,
                        format!(
                            "this `return` gives {}, but the one before it gives {}",
                            self.a(ty),
                            self.a(known)
                        ),
                    ));
                }
                Some(_) => {}
            }
        }
        Ok(Step::Return(value, drops))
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
            return self.unwrap_value(value, owner, true, pos, '?');
        }
        self.tries.push((pos, option, owner));
        let loan = if option && self.loans.initializer == Some(pos) {
            self.loan_source(&value, pos)
        } else {
            None
        };
        let held = self.locals.len();
        if let Some(root) = loan {
            self.loans.add(held, root, pos);
        }
        self.locals.push(Local {
            name: "",
            ty: found,
            kind: if loan.is_some() {
                Kind::Lent(None)
            } else {
                Kind::Variable
            },
            declared: None,
            known: None,
        });
        let place = Place {
            local: held,
            reals: 0..self.size(found),
            hops: Vec::new(),
            ty: found,
        };
        // The first case is the `Ok` or the `Some`.
        let holds = tables.structs[owner]
            .cases
            .first()
            .and_then(|case| case.data.first());
        // A value that holds a heap moves out of the local, which is never
        // read again.
        let tail = holds.map(|ty| {
            let reals = case_parts(&tables.structs, owner, 0);
            let kind = if tables.moves(*ty) {
                ExprKind::Heap(HeapOp::Move { local: held, reals })
            } else {
                ExprKind::Part {
                    base: Box::new(self.local(held)),
                    reals,
                }
            };
            Box::new(Expr { kind, ty: *ty })
        });
        let temporary = !is_place(&value) && tables.holds_drop(found);
        let value = if loan.is_some() {
            value
        } else {
            self.taken(value, inner.pos)?
        };
        let ty = tail.as_ref().map_or(Type::Unit, |tail| tail.ty);
        // `main` stops the program at once and drops nothing.
        let drops = if stops {
            Vec::new()
        } else {
            self.left_function(pos, None)
        };
        if self.found.drops_at(pos) {
            let error = tables.structs[owner].cases[1].data.first().copied();
            self.found.note_try(pos, error, ty);
            if temporary && let Some(line) = self.lines.last().and_then(|line| line.pos) {
                self.found.note_temp(line, inner.pos, found);
            }
        }
        let steps = vec![
            Step::Set {
                place,
                value,
                first: false,
            },
            Step::Bail {
                held,
                option,
                stops,
                drops,
            },
        ];
        Ok(Expr {
            kind: ExprKind::Block(typed::Block {
                steps,
                tail,
                drops: Vec::new(),
                lines: None,
            }),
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
        for (pos, option, owner) in &self.tries {
            let fits = template.is_some_and(|template| {
                if *option {
                    tables.is_option(template)
                } else {
                    tables.is_result(template)
                }
            });
            if fits {
                if !*option && let Type::Struct(target) = gives {
                    let from = tables.structs[*owner].cases[1].data[0];
                    let to = tables.structs[target].cases[1].data[0];
                    if from != to && tables.settled(from) && tables.settled(to) {
                        return Err(Error::at(
                            *pos,
                            format!(
                                "this `?` passes a `{}` error, but `{name}` returns a `{}` error",
                                tables.type_name(from),
                                tables.type_name(to)
                            ),
                        ));
                    }
                }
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

//! Reflection of enums: an `EnumType` with its cases, and a `Case` that
//! tells whether a value is that case, reads the values it holds as fields
//! named by their place, and has a builder.

use super::{fields_of, methods_of, text, whole};
use crate::{
    ast::{self, Comparison},
    check::{
        body::{Kind, Local, Scope},
        builder::Made,
        call::wrong_count,
        cases::number,
        expr::{real, unknown},
    },
    error::{Error, Pos},
    meta::{Known, Meta},
    typed::{Block, Expr, ExprKind, Place, Statement, Type},
};

impl<'a> Scope<'a> {
    /// A field of an `EnumType` or a `Case`, like `info.cases`.
    pub(super) fn enum_member(
        &mut self,
        value: Known,
        meta: Meta,
        name: &str,
        pos: Pos,
    ) -> Result<Expr, Error> {
        let tables = self.tables;
        Ok(match (value, name) {
            (Known::EnumType(owner), "name") => text(&tables.labels[owner]),
            (Known::EnumType(owner), "cases") => {
                let count = tables.structs[owner].cases.len();
                let cases = (0..count).map(|case| Known::Case { owner, case }).collect();
                self.known_list(cases, Type::Meta(Meta::Case))
            }
            (Known::Case { owner, case }, "name") => text(&tables.structs[owner].cases[case].name),
            (Known::Case { case, .. }, "index") => whole(case),
            (Known::Case { owner, case }, "fields") => {
                let count = tables.structs[owner].cases[case].data.len();
                let fields = (0..count)
                    .map(|index| Known::Field {
                        owner,
                        case: Some(case),
                        index,
                    })
                    .collect();
                self.known_list(fields, Type::Meta(Meta::Field))
            }
            (Known::Case { owner, case }, "builder") => {
                self.note_bare_call(pos);
                return self.builder_value(
                    Made {
                        owner,
                        case: Some(case),
                    },
                    pos,
                );
            }
            _ => {
                return Err(Error::at(
                    pos,
                    format!("a `{}` has {}", meta.name(), fields_of(meta)),
                ));
            }
        })
    }

    /// A method of an `EnumType` or a `Case`, like `case.is(value)`.
    pub(super) fn enum_method(
        &mut self,
        value: Known,
        meta: Meta,
        name: &str,
        args: &'a [ast::Expr],
        pos: Pos,
    ) -> Result<Expr, Error> {
        let tables = self.tables;
        match (value, name, args) {
            (Known::Case { owner, case }, "builder", []) => self.builder_value(
                Made {
                    owner,
                    case: Some(case),
                },
                pos,
            ),
            (Known::EnumType(owner), "case", [arg]) => {
                let wanted = self.known_text(arg, name)?;
                let found = tables.structs[owner]
                    .cases
                    .iter()
                    .position(|case| case.name == wanted);
                let value = found.map(|case| (Known::Case { owner, case }, Type::Meta(Meta::Case)));
                self.known_option(value, Type::Meta(Meta::Case), pos)
            }
            (Known::Case { owner, case }, "is", [arg]) => {
                let value = self.value(arg)?;
                match self.now(value.ty) {
                    Type::Struct(of) if of == owner => Ok(Expr {
                        kind: ExprKind::Compare {
                            first: Box::new(tag(value)),
                            links: vec![(
                                Comparison::Equal,
                                real(ExprKind::Number(number(case, pos)?)),
                            )],
                        },
                        ty: Type::Bool,
                    }),
                    Type::Unknown => Ok(unknown()),
                    other => Err(Error::at(
                        arg.pos,
                        format!(
                            "`{}` is a case of `{}`, but this is {}",
                            tables.structs[owner].cases[case].name,
                            tables.labels[owner],
                            self.a(other)
                        ),
                    )),
                }
            }
            (Known::EnumType(_), "case", _) | (Known::Case { .. }, "is", _) => {
                Err(wrong_count(name, 1, args.len(), pos))
            }
            _ => Err(Error::at(
                pos,
                format!("a `{}` has {}", meta.name(), methods_of(meta)),
            )),
        }
    }

    /// `field.get(value)` of a field of a case: the value at `index` that
    /// the case holds. A value of another case stops the program, since
    /// its reals hold other values.
    pub(super) fn case_part(
        &mut self,
        value: Expr,
        made: (usize, usize),
        index: usize,
        pos: Pos,
    ) -> Result<Expr, Error> {
        let tables = self.tables;
        let (owner, case) = made;
        let found = &tables.structs[owner].cases[case];
        let name = format!("{}.{}", tables.labels[owner], found.name);
        match self.now(value.ty) {
            Type::Struct(of) if of == owner => {}
            Type::Unknown => return Ok(unknown()),
            other => {
                return Err(Error::at(
                    pos,
                    format!(
                        "`{index}` is a field of `{name}`, but this is {}",
                        self.a(other)
                    ),
                ));
            }
        }
        let ty = found.data[index];
        let start = 1 + found.data[..index]
            .iter()
            .map(|before| self.size(*before))
            .sum::<usize>();
        let mut steps = Vec::new();
        let base = if let ExprKind::Local(_) = value.kind {
            value
        } else {
            let held = self.locals.len();
            self.locals.push(Local {
                name: "",
                ty: value.ty,
                kind: Kind::Variable,
                declared: None,
                known: None,
            });
            let place = Place {
                local: held,
                reals: 0..self.size(value.ty),
                hops: Vec::new(),
                ty: value.ty,
            };
            steps.push(Statement::Set { place, value });
            self.local(held)
        };
        let other = Expr {
            kind: ExprKind::Compare {
                first: Box::new(tag(base.clone())),
                links: vec![(
                    Comparison::NotEqual,
                    real(ExprKind::Number(number(case, pos)?)),
                )],
            },
            ty: Type::Bool,
        };
        let place = tables.world.place(pos);
        steps.push(Statement::Run(Expr {
            kind: ExprKind::Expect {
                condition: Box::new(Expr {
                    kind: ExprKind::Not(Box::new(other)),
                    ty: Type::Bool,
                }),
                message: format!(
                    "{place}: `get` reads the field `{index}` of `{name}`, but the value is another case"
                ),
            },
            ty: Type::Unit,
        }));
        let part = Expr {
            kind: ExprKind::Part {
                base: Box::new(base),
                reals: start..start + self.size(ty),
            },
            ty,
        };
        Ok(Expr {
            kind: ExprKind::Block(Block {
                drops: Vec::new(),
                steps,
                tail: Some(Box::new(part)),
            }),
            ty,
        })
    }
}

/// The number of the case of a value of an enum.
fn tag(value: Expr) -> Expr {
    real(ExprKind::Part {
        base: Box::new(value),
        reals: 0..1,
    })
}

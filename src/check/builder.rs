//! The builder of a struct, which `info.builder` gives: a struct the
//! checker makes, with an optional slot for each field. A reader fills the
//! slots in any order with `set`, and `build` makes the struct once every
//! slot is set. A slot of a field that is optional itself may stay empty,
//! the field is `None` then. A case of an enum has a builder too, which
//! `case.builder` gives, with a slot for each value the case holds.

use super::{
    Tables,
    body::{Kind, Local, Scope},
    cases::{CASE_NUMBER, case_of},
    expr::{live, unknown},
    heap::is_named,
    known::constant,
    template::Want,
};
use crate::{
    ast::{self, Comparison, Logic},
    error::{Error, Pos},
    layout::{case_parts, live_part},
    library::shared_type,
    meta::{BUILDER, Known},
    typed::{Block, Expr, ExprKind, Field, Place, Statement, Struct, Type, heap::HeapOp, part},
};

/// What a builder makes: the struct at `owner`, or with `case` that case
/// of the enum at `owner`.
#[derive(Clone, Copy, PartialEq, Eq, Hash)]
pub(super) struct Made {
    pub(super) owner: usize,
    pub(super) case: Option<usize>,
}

impl Tables<'_> {
    /// The name and the type of each value a builder sets: the fields of a
    /// struct, or the values of a case, named by their place.
    pub(super) fn slots(&self, made: Made) -> Vec<(String, Type)> {
        let owner = &self.structs[made.owner];
        match made.case {
            None => owner
                .fields
                .iter()
                .map(|field| (field.name.clone(), field.ty))
                .collect(),
            Some(case) => owner.cases[case]
                .data
                .iter()
                .enumerate()
                .map(|(at, ty)| (at.to_string(), *ty))
                .collect(),
        }
    }

    /// What a builder makes, as a message names it, like `Point` or
    /// `Move.Step`.
    pub(super) fn made_name(&self, made: Made) -> String {
        let owner = &self.labels[made.owner];
        match made.case {
            None => owner.clone(),
            Some(case) => format!("{owner}.{}", self.structs[made.owner].cases[case].name),
        }
    }

    /// Makes the builder of a struct or of a case. False when it is there.
    pub(super) fn grant_builder(&mut self, made: Made, pos: Pos) -> Result<bool, Error> {
        if self.builders.contains_key(&made) {
            return Ok(false);
        }
        let option = self
            .option()
            .ok_or_else(|| Error::at(pos, "the standard library has no `Option`"))?;
        let slots = self.slots(made);
        let mut fields = Vec::with_capacity(slots.len());
        for (name, ty) in slots {
            let slot = self.struct_copy(option, ty, pos)?;
            fields.push(Field {
                source: None,
                name,
                ty: Type::Struct(slot),
            });
        }
        let index = self.structs.len();
        self.structs.push(Struct {
            name: BUILDER.to_string(),
            fields,
            cases: Vec::new(),
            unit: self.structs[made.owner].unit,
            origin: self.structs[made.owner].origin,
            of: Vec::new(),
            text: None,
            live: false,
            drop: None,
            same: None,
            less: None,
            hash: None,
            copy: None,
            parent: None,
            written: None,
        });
        self.labels
            .push(format!("{BUILDER}<{}>", self.made_name(made)));
        self.copied.push(None);
        self.builders.insert(made, index);
        self.built.insert(index, made);
        Ok(true)
    }

    /// What the builder of the struct at `owner` makes, or the one of its
    /// case named `case`.
    pub(super) fn made_of(
        &self,
        owner: usize,
        case: Option<&str>,
        pos: Pos,
    ) -> Result<Made, Error> {
        if shared_type(&self.structs[owner].name) {
            return Err(Error::at(pos, "a shared value has no builder"));
        }
        let Some(name) = case else {
            return Ok(Made { owner, case: None });
        };
        let cases = &self.structs[owner].cases;
        match cases.iter().position(|found| found.name == name) {
            Some(at) => Ok(Made {
                owner,
                case: Some(at),
            }),
            None => Err(Error::at(
                pos,
                format!("`{}` has no case `{name}`", self.labels[owner]),
            )),
        }
    }

    /// The field is an option, which may be missing.
    fn optional(&self, ty: Type) -> bool {
        matches!(ty, Type::Struct(index)
            if self.copied[index].is_some_and(|(template, _)| self.is_option(template)))
    }
}

/// The option slot is filled: its case is `Some`, case 0.
fn holds(slot: Expr) -> Expr {
    Expr {
        kind: ExprKind::Compare {
            first: Box::new(case_of(slot)),
            links: vec![(
                Comparison::Equal,
                Expr {
                    kind: ExprKind::Whole(0),
                    ty: CASE_NUMBER,
                },
            )],
            calls: Vec::new(),
        },
        ty: Type::Bool,
    }
}

impl<'a> Scope<'a> {
    pub(super) fn builder_value(&mut self, made: Made, pos: Pos) -> Result<Expr, Error> {
        let tables = self.tables;
        let Some(&builder) = tables.builders.get(&made) else {
            self.wants.push(Want::Builder { made, pos });
            return Ok(unknown());
        };
        let slots = &tables.structs[builder].fields;
        let mut values = Vec::with_capacity(slots.len());
        for (at, slot) in slots.iter().enumerate() {
            let Type::Struct(option) = slot.ty else {
                return Ok(unknown());
            };
            let initial = if made.case.is_none()
                && let Some((_, Some(default))) = tables.field_at(made.owner, at)
            {
                let value = self.constant_value(default, pos)?;
                self.tagged(option, 0, vec![value], pos)?
            } else {
                self.tagged(option, 1, Vec::new(), pos)?
            };
            values.push((part(&tables.structs, builder, at).start, initial));
        }
        Ok(Expr {
            kind: ExprKind::Literal(values),
            ty: Type::Struct(builder),
        })
    }

    /// The field a builder method takes, which has to be one of what the
    /// builder makes.
    fn slot_of(&mut self, arg: &'a ast::Expr, made: Made) -> Result<usize, Error> {
        let tables = self.tables;
        let value = self.value(arg)?;
        match constant(&value) {
            Some(Known::Field { owner, case, index }) if (Made { owner, case }) == made => {
                Ok(index)
            }
            Some(Known::Field { owner, case, index }) => {
                let of = Made { owner, case };
                Err(Error::at(
                    arg.pos,
                    format!(
                        "`{}` is a field of `{}`, but this builder makes a `{}`",
                        tables.slots(of)[index].0,
                        tables.made_name(of),
                        tables.made_name(made)
                    ),
                ))
            }
            _ if self.trying() => Ok(0),
            _ => Err(Error::at(
                arg.pos,
                format!(
                    "a field of `{}` known while the program is built is needed here, like `info.fields[0]`",
                    tables.made_name(made)
                ),
            )),
        }
    }

    /// `b.set(field, value)`, `b.get(field)` and `b.build()` of a builder.
    pub(super) fn builder_method(
        &mut self,
        base: Expr,
        builder: usize,
        name: &str,
        args: &'a [ast::Expr],
        pos: Pos,
    ) -> Result<Expr, Error> {
        let tables = self.tables;
        let made = tables.built[&builder];
        let slot_part = |index: usize, base: Expr| Expr {
            kind: ExprKind::Part {
                base: Box::new(base),
                reals: part(&tables.structs, builder, index),
            },
            ty: tables.structs[builder].fields[index].ty,
        };
        match (name, args) {
            ("set", [field, value]) => {
                let index = self.slot_of(field, made)?;
                let wanted = tables.slots(made)[index].1;
                let value = self.typed(value, wanted)?;
                let slot = slot_part(index, base);
                let Type::Struct(option) = slot.ty else {
                    return Ok(unknown());
                };
                let filled = self.tagged(option, 0, vec![value], pos)?;
                let Some(place) = self.place(&slot) else {
                    return Err(Error::at(
                        pos,
                        "`set` changes the builder, so it is called on a name that holds one, like `b.set(field, value)`",
                    ));
                };
                if let Some(what) = self.fixed(&place, pos) {
                    return Err(Error::at(
                        pos,
                        format!("`set` changes the builder, and {what}, which cannot change"),
                    ));
                }
                Ok(Expr {
                    kind: ExprKind::Block(Block {
                        drops: Vec::new(),
                        lines: None,
                        steps: vec![Statement::Set {
                            place,
                            value: filled,
                            first: false,
                        }],
                        tail: None,
                    }),
                    ty: Type::Unit,
                })
            }
            ("get", [field]) => {
                let index = self.slot_of(field, made)?;
                Ok(slot_part(index, base))
            }
            ("build", []) => self.build(base, builder, pos),
            ("set" | "get" | "build", _) => Err(super::call::wrong_count(
                name,
                match name {
                    "set" => 2,
                    "get" => 1,
                    _ => 0,
                },
                args.len(),
                pos,
            )),
            _ => Err(Error::at(
                pos,
                format!("a `{BUILDER}` has the methods `set`, `get` and `build`"),
            )),
        }
    }

    /// `b.build`: the struct or the case as an option, `Some` when every
    /// slot is set. A slot of an optional field that is not set gives
    /// `None`.
    pub(super) fn build(&mut self, base: Expr, builder: usize, pos: Pos) -> Result<Expr, Error> {
        let tables = self.tables;
        let made = tables.built[&builder];
        let owner = made.owner;
        let Some(Type::Struct(result)) = self.option_of(Type::Struct(owner), pos)? else {
            return Ok(unknown());
        };
        // A builder that holds no heap is read where it is in a local or a
        // field of one, nothing runs between the reads of its slots.
        let held = (tables.moves(base.ty) || !is_named(&base)).then(|| {
            self.locals.push(Local {
                name: "",
                ty: base.ty,
                kind: Kind::Variable,
                declared: None,
                known: None,
            });
            self.locals.len() - 1
        });
        let whole = match held {
            Some(held) => self.local(held),
            None => base.clone(),
        };
        let slots = &tables.structs[builder].fields;
        let mut set: Option<Expr> = None;
        let mut values = Vec::with_capacity(slots.len());
        for (at, slot) in slots.iter().enumerate() {
            let reals = part(&tables.structs, builder, at);
            let slot_value = Expr {
                kind: ExprKind::Part {
                    base: Box::new(whole.clone()),
                    reals: reals.clone(),
                },
                ty: slot.ty,
            };
            let field = tables.slots(made)[at].1;
            let some = match slot.ty {
                Type::Struct(option) => case_parts(&tables.structs, option, 0),
                _ => return Ok(unknown()),
            };
            let inner = reals.start + some.start..reals.start + some.end;
            // A value that holds a heap moves out of the builder, which then
            // holds a heap too and has its local.
            let kind = match held {
                Some(held) if tables.moves(field) => ExprKind::Heap(HeapOp::Move {
                    local: held,
                    reals: inner,
                }),
                _ => ExprKind::Part {
                    base: Box::new(whole.clone()),
                    reals: inner,
                },
            };
            let inside = Expr { kind, ty: field };
            let value = if tables.optional(field) {
                let Type::Struct(option) = field else {
                    return Ok(unknown());
                };
                Expr {
                    kind: ExprKind::If {
                        condition: Box::new(holds(slot_value)),
                        then: Block {
                            drops: Vec::new(),
                            lines: None,
                            steps: Vec::new(),
                            tail: Some(Box::new(inside)),
                        },
                        otherwise: Block {
                            drops: Vec::new(),
                            lines: None,
                            steps: Vec::new(),
                            tail: Some(Box::new(self.tagged(option, 1, Vec::new(), pos)?)),
                        },
                    },
                    ty: field,
                }
            } else {
                let test = holds(slot_value);
                set = Some(match set {
                    Some(before) => Expr {
                        kind: ExprKind::Logic {
                            op: Logic::And,
                            left: Box::new(before),
                            right: Box::new(test),
                        },
                        ty: Type::Bool,
                    },
                    None => test,
                });
                inside
            };
            values.push(value);
        }
        let value = match made.case {
            None => {
                let mut parts: Vec<(usize, Expr)> = values
                    .into_iter()
                    .enumerate()
                    .map(|(at, value)| (part(&tables.structs, owner, at).start, value))
                    .collect();
                if tables.structs[owner].live {
                    parts.push((live_part(&tables.structs, owner), live()));
                }
                Expr {
                    kind: ExprKind::Literal(parts),
                    ty: Type::Struct(owner),
                }
            }
            Some(case) => self.tagged(owner, case, values, pos)?,
        };
        let some = self.tagged(result, 0, vec![value], pos)?;
        let tail = match set {
            Some(condition) => Expr {
                kind: ExprKind::If {
                    condition: Box::new(condition),
                    then: Block {
                        drops: Vec::new(),
                        lines: None,
                        steps: Vec::new(),
                        tail: Some(Box::new(some)),
                    },
                    otherwise: Block {
                        drops: Vec::new(),
                        lines: None,
                        steps: Vec::new(),
                        tail: Some(Box::new(self.tagged(result, 1, Vec::new(), pos)?)),
                    },
                },
                ty: Type::Struct(result),
            },
            None => some,
        };
        let Some(held) = held else {
            return Ok(tail);
        };
        let place = Place {
            local: held,
            reals: 0..self.size(base.ty),
            hops: Vec::new(),
            ty: base.ty,
        };
        let base = self.taken(base, pos)?;
        Ok(Expr {
            kind: ExprKind::Block(Block {
                drops: Vec::new(),
                lines: None,
                steps: vec![Statement::Set {
                    place,
                    value: base,
                    first: false,
                }],
                tail: Some(Box::new(tail)),
            }),
            ty: Type::Struct(result),
        })
    }
}

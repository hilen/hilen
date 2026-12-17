//! The statements of a block: a new name, a change of a place, a loop, a
//! guard and a value that runs.

use super::{
    super::{known::nothing, numbers::to, typing::{ExpressionRule, Operation}},
    Kind, Scope, ran,
};
use crate::{
    ast::{BinaryOp, ExprKind as Source, Statement},
    error::{Error, Pos, Unit},
    meta::Known,
    number::common,
    typed::{self, ExprKind, Place, Statement as Step, Type},
};

impl<'a> Scope<'a> {
    pub(in crate::check) fn statement(&mut self, statement: &'a Statement) -> Result<Step, Error> {
        match statement {
            Statement::Declare {
                name,
                pos,
                ty: None,
                value,
            } => {
                // `let` with no type: a new name whose value says its type.
                self.can_declare(name, *pos)?;
                if self.find(name).is_some() {
                    return Err(Error::at(
                        *pos,
                        format!("`{name}` is already defined in this function"),
                    ));
                }
                let wished = self.wished(*pos);
                self.hint = wished;
                let mut found = self.initial(value)?;
                if let Some(wanted) = wished {
                    found = self.coerce(found, wanted, value.pos)?.0;
                }
                let found = self.binding_value(found, value.pos)?;
                let ty = found.ty;
                self.note_name(*pos, ty);
                self.first_value(name, ty, found, Some(*pos), value.pos)
            }
            Statement::Declare {
                name,
                pos,
                ty: Some(ty),
                value,
            } => {
                self.can_declare(name, *pos)?;
                let wanted = self.written(ty)?;
                self.hint = Some(wanted);
                let found = self.initial(value)?;
                let (found, fits) = self.coerce_at(found, wanted, value.pos)?;
                if !fits {
                    return Err(self.declared_as(name, wanted, found.ty, value.pos));
                }
                let found = self.binding_value(found, value.pos)?;
                if self.find(name).is_some() {
                    return Err(Error::at(
                        *pos,
                        format!("`{name}` is already defined in this function"),
                    ));
                }
                self.first_value(name, wanted, found, None, value.pos)
            }
            Statement::Assign { target, pos, value } => {
                if let Source::Variable(name) = &target.kind
                    && self.is_new(name, target.pos)?
                {
                    self.can_declare(name, target.pos)?;
                    // A later line that needs the name as another type
                    // says what type the value has.
                    let wished = self.wished(target.pos);
                    self.hint = wished;
                    let mut found = self.initial(value)?;
                    if let Some(wanted) = wished {
                        found = self.coerce(found, wanted, value.pos)?.0;
                    }
                    let found = self.binding_value(found, value.pos)?;
                    let ty = found.ty;
                    self.note_name(target.pos, ty);
                    return self.first_value(name, ty, found, Some(target.pos), value.pos);
                }
                self.changes_known(target)?;
                self.refilled(target);
                if let Some(call) = self.index_assign(target, value, *pos)? {
                    return Ok(ran(call));
                }
                let (place, ty) = self.target(target, *pos)?;
                let value = self.typed(value, ty)?;
                let place = self.assigned(place, target.pos)?;
                Ok(Step::Set {
                    place,
                    value,
                    first: false,
                })
            }
            Statement::Guard {
                target,
                ty,
                pos,
                value,
                otherwise,
                fresh,
            } => self.guard(target, ty.as_ref(), *fresh, *pos, value, otherwise),
            Statement::Update { target, pos, value } => {
                // Only the refusal counts here: a constant cannot change.
                // A name that is not there yet is unknown, `+=` starts none.
                if let Source::Variable(name) = &target.kind {
                    self.is_new(name, target.pos)?;
                }
                self.changes_known(target)?;
                let (place, ty) = self.target(target, *pos)?;
                if let Some(call) = self.add_assign(target, value, self.now(ty), *pos)? {
                    return Ok(ran(call));
                }
                // The 1 of `x++` stands at the place of the `++` and is
                // never written, so it has no type to write.
                if value.pos == *pos {
                    self.note_converted(value.pos);
                }
                let sum = self.binary(BinaryOp::Add, target, value, *pos)?;
                if !self.meet(sum.ty, ty) {
                    return Err(Error::at(
                        *pos,
                        format!(
                            "{} is needed here, but `+` gives {}",
                            self.a(ty),
                            self.a(sum.ty)
                        ),
                    ));
                }
                Ok(Step::Set {
                    place,
                    value: sum,
                    first: false,
                })
            }
            Statement::Expr(expr) => {
                let value = self.expr(expr)?;
                self.check_unused_task(value.ty, expr.pos)?;
                self.unused(expr, &value);
                Ok(ran(value))
            }
            Statement::Drop { value: source, pos } => {
                let value = self.expr(source)?;
                self.check_unused_task(value.ty, source.pos)?;
                self.unused(source, &value);
                if value.ty == Type::Unit {
                    return Err(Error::at(
                        *pos,
                        "this gives no value, so no `;` stands behind it",
                    ));
                }
                Ok(ran(value))
            }
            Statement::While { condition, body } => {
                let condition = self.condition(condition)?;
                let body = self.looped(body)?;
                Ok(Step::While { condition, body })
            }
            Statement::For {
                name,
                pos,
                ty,
                from,
                to,
                inclusive,
                body,
            } => {
                // A counter with its type written takes both ends as that
                // type, like `for i: I64 = 1..n`.
                let (start, end) = match ty {
                    Some(ty) => {
                        let wanted = self.written(ty)?;
                        (self.typed(from, wanted)?, self.typed(to, wanted)?)
                    }
                    None => (self.value(from)?, self.value(to)?),
                };
                let (first, last) = (self.now(start.ty), self.now(end.ty));
                let rule = self.tables.expression_rule(Operation::RangeEnds, first, last);
                let counted = match rule {
                    ExpressionRule::InvalidLeft | ExpressionRule::InvalidRight => {
                        let (side, value) = if rule == ExpressionRule::InvalidLeft {
                            (from, &start)
                        } else {
                            (to, &end)
                        };
                        return Err(Error::at(side.pos, format!(
                            "the end of a range is a number, but this is {}", self.a(value.ty)
                        )));
                    }
                    ExpressionRule::NumbersDiffer => return Err(Error::at(to.pos, format!(
                        "the 2 ends of a range are numbers of 1 type, but these are {} and {}",
                        self.a(start.ty), self.a(end.ty)
                    ))),
                    ExpressionRule::Infer => {
                        self.meet(first, last);
                        let first = self.now(first);
                        common(first, self.now(last)).unwrap_or(first)
                    }
                    ExpressionRule::UseLeft | ExpressionRule::Wait => first,
                    ExpressionRule::UseRight => last,
                    _ => unreachable!("invalid range rule"),
                };
                let (from, to) = (self::to(start, counted), self::to(end, counted));
                self.can_declare(name, *pos)?;
                if self.find(name).is_some() {
                    return Err(Error::at(
                        *pos,
                        format!("`{name}` is already defined in this function"),
                    ));
                }
                // The counter is known only inside its loop.
                let outer = self.visible.len();
                if ty.is_none() {
                    self.note_name(*pos, counted);
                }
                let counter = self.declare(name, counted, Kind::Counter);
                let body = self.looped(body)?;
                self.visible.truncate(outer);
                Ok(Step::For {
                    counter,
                    from,
                    to,
                    inclusive: *inclusive,
                    body,
                })
            }
            Statement::Each {
                name,
                pos,
                ty,
                list,
                body,
            } => {
                let source = list;
                let consuming = self.loans.owned.contains(pos);
                if !consuming {
                    self.read_branch(source);
                }
                let list = self.value(list)?;
                let list_pos = source.pos;
                let list = if let Type::Struct(owner) = list.ty
                    && let Some((template, _)) = self.tables.copied[owner]
                    && self.tables.structs[owner].unit == Unit::Std
                    && self.tables.struct_templates[template].source.name == "Set"
                    && let Some(values) = self.tables.method(owner, "values")
                {
                    self.read(values, Some(list), list_pos)?
                } else {
                    list
                };
                if let ExprKind::Known(Known::List(items)) = &list.kind {
                    return self.unrolled(name, (*pos, ty.is_some()), items.clone(), list.ty, body);
                }
                let element = match list.ty {
                    Type::Array(at) => self.tables.element(at),
                    Type::Unknown => Type::Unknown,
                    _ => {
                        return Err(Error::at(
                            list_pos,
                            format!(
                                "`for .. in` walks the elements of an array, but this is {}",
                                self.a(list.ty)
                            ),
                        ));
                    }
                };
                self.can_declare(name, *pos)?;
                if self.find(name).is_some() {
                    return Err(Error::at(
                        *pos,
                        format!("`{name}` is already defined in this function"),
                    ));
                }
                // The element is known only inside its loop.
                let outer = self.visible.len();
                let mut element = self.now(element);
                if let Some(ty) = ty {
                    let wanted = self.written(ty)?;
                    if !consuming && matches!(element, Type::Heap(at) if wanted == Type::Weak(at)) {
                        element = wanted;
                    }
                    if !self.meet(element, wanted) {
                        return Err(Error::at(
                            ty.pos,
                            format!(
                                "`{name}` is {}, but it is written as {}",
                                self.a(element),
                                self.a(wanted)
                            ),
                        ));
                    }
                }
                if ty.is_none() {
                    self.note_name(*pos, element);
                }
                let (kind, list) = if consuming {
                    (Kind::Variable, self.taken(list, list_pos)?)
                } else {
                    (Kind::Element(*pos), list)
                };
                let element = self.declare(name, element, kind);
                let walked = self.walked.len();
                if consuming {
                    self.loans.moved_elements.push(element);
                } else {
                    self.walk(&list, source);
                }
                let body = self.loop_body(body, consuming);
                self.walked.truncate(walked);
                let body = body?;
                self.visible.truncate(outer);
                Ok(Step::Each {
                    consuming,
                    element,
                    list,
                    body,
                })
            }
            Statement::Return { value, pos } => self.returned(value.as_ref(), *pos),
            Statement::Break(pos) => self.left_loop("break", *pos).map(Step::Break),
            Statement::Continue(pos) => self.left_loop("continue", *pos).map(Step::Continue),
        }
    }

    /// A new local of type `ty` with its first value. `declared` is the
    /// place of its name when that value alone told its type. A value the
    /// checker knows gives a name the program holds nothing for.
    pub(in crate::check) fn first_value(
        &mut self,
        name: &'a str,
        ty: Type,
        value: typed::Expr,
        declared: Option<Pos>,
        pos: Pos,
    ) -> Result<Step, Error> {
        if let ExprKind::Known(known) = value.kind {
            self.declare_known(name, known, ty);
            return Ok(nothing());
        }
        if let ExprKind::Closure { symbol, .. } = &value.kind
            && let Some(made) = self.closures.iter_mut().find(|made| made.symbol == *symbol)
        {
            made.label.get_or_insert_with(|| name.to_string());
        }
        if let Some(meta) = self.tables.meta_in(ty)
            && self.tables.settled(ty)
        {
            return Err(Error::at(
                pos,
                format!(
                    "a `{}` exists only while the program is built, so `{name}` needs a value known then",
                    meta.name()
                ),
            ));
        }
        let source = self.loan_source(&value, pos);
        let kind = if source.is_some() {
            Kind::Lent(None)
        } else {
            Kind::Variable
        };
        let local = self.declare(name, ty, kind);
        if let Some(root) = source {
            self.loans.add(local, root, pos);
            if let Some(source) = self.slice_source(&value) {
                self.loans.slices.insert(local, source);
            }
        } else if self.loans.owned.contains(&pos) {
            self.loans.moved_elements.push(local);
        }
        self.locals[local].declared = declared;
        let place = Place {
            local,
            reals: 0..self.size(ty),
            hops: Vec::new(),
            ty,
        };
        Ok(Step::Set {
            place,
            value,
            first: true,
        })
    }
}

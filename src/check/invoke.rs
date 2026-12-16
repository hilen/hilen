use std::ptr;

use super::{
    RECEIVER,
    body::Scope,
    captures::renumber,
    heap::is_place,
    known::{constant, joined_text, known, known_call},
    lists::list_kind,
    places::meet,
    slices::needs_copy,
};
use crate::{
    error::{Error, Pos},
    typed::{Expr, ExprKind, Inside, Place, Type},
};

impl Scope<'_> {
    /// A call whose values have their types already. `places` are where
    /// the values stand, when the source writes them.
    pub(super) fn invoke_values(
        &mut self,
        function: usize,
        receiver: Option<Expr>,
        mut values: Vec<Expr>,
        places: &[Pos],
        pos: Pos,
    ) -> Result<Expr, Error> {
        let tables = self.tables;
        let signature = &tables.signatures[function];
        let name = signature.name;
        let launch = self.launch.filter(|(at, _)| *at == pos);
        let deferred = launch.is_some() || tables.sources[function].asynchronous;
        if let Some(symbol) = &signature.import_c {
            self.check_task_call(symbol, pos)?;
            tables.check_shared_call(symbol, signature, &mut values, pos)?;
        }
        // A call of known values gives what the body of the function
        // gives, when the checker knows that.
        let all_known = values
            .iter()
            .chain(&receiver)
            .all(|value| constant(value).is_some());
        if !deferred
            && let Some(value) = &signature.known
            && all_known
        {
            return Ok(known(value.clone(), signature.result));
        }
        // A joined text is a text in quotes, which a local keeps in its C.
        if !deferred
            && let Some(symbol) = &signature.import_c
            && let Some(joined) = joined_text(symbol, receiver.iter().chain(&values))
        {
            return Ok(Expr {
                kind: ExprKind::Text(joined),
                ty: Type::Text,
            });
        }
        if !deferred
            && let Some(symbol) = &signature.import_c
            && let Some(value) = known_call(symbol, receiver.iter().chain(&values))
        {
            return Ok(known(value, signature.result));
        }
        if let Some(meta) = tables.meta_in(signature.result)
            && !self.trying()
        {
            let needs = if all_known {
                "its body has to give a value known then"
            } else {
                "each value of this call has to be known then"
            };
            return Err(Error::at(
                pos,
                format!(
                    "`{name}` gives a `{}`, which exists only while the program is built, so {needs}",
                    meta.name()
                ),
            ));
        }
        if !signature.mutates.is_empty() {
            if deferred {
                return Err(Error::at(
                    pos,
                    "a scheduled call cannot borrow a value to change it",
                ));
            }
            self.mutable_arguments(
                &signature.mutates,
                receiver.as_ref(),
                &mut values,
                places,
                pos,
            )?;
        }
        // The values of reflection of a copy are known in it, so no call
        // passes them.
        let values: Vec<Expr> = if signature.copy.is_some_and(|copy| copy.knowns != 0) {
            values
                .into_iter()
                .zip(&signature.params)
                .filter(|(_, ty)| tables.meta_in(**ty).is_none())
                .map(|(value, _)| value)
                .collect()
        } else {
            values
        };
        if !deferred
            && let Some(projection) = &signature.projection
            && let Some(base) = receiver.as_ref().or_else(|| values.first())
            && is_place(base)
        {
            return Ok(projection.read(base.clone(), signature.result));
        }
        // A parameter the function takes moves the value of the call.
        let mut taken = Vec::with_capacity(values.len());
        for (at, value) in values.into_iter().enumerate() {
            taken.push(if signature.takes.contains(&at) {
                self.taken(value, places.get(at).copied().unwrap_or(pos))?
            } else {
                value
            });
        }
        let values = taken;
        let mut gives = signature.result;
        if gives == Type::Unknown {
            self.waits.push(function);
            if ptr::eq(signature, self.signature) {
                gives = self.own_result();
            }
        }
        let mut args = Vec::with_capacity(values.len() + 1);
        let mut changed = None;
        // A method that takes its `self` moves the value it is called on.
        let receiver = match receiver {
            Some(receiver)
                if matches!(
                    signature.import_c.as_deref(),
                    Some("Array_slice" | "Text_part")
                ) =>
            {
                Some(self.slice_base(receiver, pos))
            }
            Some(receiver) if signature.import_c.as_deref() == Some("Heap_take") => {
                Some(self.take_heap(receiver, pos)?)
            }
            Some(receiver) if signature.takes.contains(&RECEIVER) => {
                Some(self.taken(receiver, pos)?)
            }
            receiver => receiver,
        };
        if let Some(receiver) = receiver {
            if let Some(change) = signature.changes {
                if self.is_slice(&receiver) {
                    return Err(needs_copy(pos));
                }
                // The method has no mark that says it changes its struct,
                // so the message names the line that does. A method in C
                // has no such line.
                let why = match signature.owner {
                    Some(ty @ (Type::Array(_) | Type::Dict(_))) if signature.import_c.is_some() => {
                        format!("`{name}` changes {}", list_kind(ty))
                    }
                    _ => format!("`{name}` changes its struct in line {}", change.line),
                };
                let Some(place) = self.place(&receiver) else {
                    return Err(Error::at(
                        pos,
                        format!("{why} and can only be called on a variable"),
                    ));
                };
                if let Some(what) = self.fixed(&place, pos) {
                    return Err(Error::at(
                        pos,
                        format!("{why}, and {what}, which cannot change"),
                    ));
                }
                changed = Some(place);
            }
            args.push(receiver);
        }
        args.extend(values);
        if deferred {
            if changed.is_some() {
                return Err(Error::at(
                    pos,
                    "a scheduled method cannot change its receiver",
                ));
            }
            if self.immediate == Some(pos) && launch.is_none() {
                self.immediate = None;
            } else {
                return self.deferred(function, args, gives, launch.map(|(_, detach)| detach), pos);
            }
        }
        Ok(Expr {
            kind: ExprKind::Call {
                function,
                args,
                changed,
            },
            ty: gives,
        })
    }
}

impl Scope<'_> {
    fn mutable_arguments(
        &mut self,
        mutates: &[usize],
        receiver: Option<&Expr>,
        values: &mut [Expr],
        positions: &[Pos],
        call: Pos,
    ) -> Result<(), Error> {
        for &at in mutates {
            let pos = positions.get(at).copied().unwrap_or(call);
            let value = &values[at];
            if self.is_slice(value) {
                return Err(needs_copy(pos));
            }
            if self.tables.written_lent.contains(&pos) {
                return Err(Error::at(
                    pos,
                    "this argument changes, so it cannot be lent with `&`",
                ));
            }
            if let ExprKind::Borrowed(_, origin) = value.kind {
                self.loans.retry = Some(origin);
                continue;
            }
            let Some(place) = self.place(value) else {
                if self.loan_source(value, pos).is_some() || is_place(value) {
                    return Err(Error::at(pos, "this value is borrowed and cannot change"));
                }
                continue;
            };
            if let Some(why) = self.fixed(&place, pos) {
                return Err(Error::at(pos, format!("{why} and cannot change")));
            }
            let others = values
                .iter()
                .enumerate()
                .filter_map(|(other, value)| (other != at).then_some(value));
            if receiver
                .into_iter()
                .chain(others)
                .any(|other| self.overlaps(&place, other))
            {
                let name = self.locals[place.local].name;
                return Err(Error::at(
                    pos,
                    format!("`{name}` cannot change while another argument uses the same value"),
                ));
            }
            values[at].kind = ExprKind::Mutable(place);
        }
        Ok(())
    }

    fn overlaps(&self, place: &Place, other: &Expr) -> bool {
        let conflicts = |other: &Place| {
            meet(place, other)
                || self
                    .loans
                    .source(other.local)
                    .is_some_and(|(root, _)| root == place.local)
                || other.hops.iter().any(|hop| match &hop.into {
                    Inside::Element(index) | Inside::Value(index) => self.overlaps(place, index),
                    Inside::Heap { .. } => false,
                })
        };
        if let ExprKind::Mutable(other) = &other.kind {
            return conflicts(other);
        }
        if let Some(other) = self.place(other) {
            return conflicts(&other);
        }
        if let ExprKind::Cloned(inner) = &other.kind
            && let Some(source) = self.place(inner)
            && source.hops.is_empty()
        {
            return false;
        }
        let mut found = false;
        renumber(&mut other.clone(), &mut |local| {
            found |= local == place.local;
            local
        });
        found
    }
}

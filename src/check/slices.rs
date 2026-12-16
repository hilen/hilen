use super::{body::Scope, heap::is_place};
use crate::{
    error::{Error, Pos},
    typed::{Expr, ExprKind, Inside, Place, Type},
};

pub(super) fn needs_copy(pos: Pos) -> Error {
    Error::at(
        pos,
        "a slice is borrowed, use `.clone()` to keep or change it",
    )
}

impl Scope<'_> {
    fn slice_call(&self, value: &Expr) -> bool {
        matches!(&value.kind, ExprKind::Call { function, .. }
            if matches!(self.tables.signatures[*function].import_c.as_deref(),
                Some("Array_slice" | "Text_part")))
    }

    pub(super) fn is_slice(&self, value: &Expr) -> bool {
        self.slice_call(value) || self.slice_source(value).is_some()
    }

    pub(super) fn slice_source(&self, value: &Expr) -> Option<Place> {
        let mut current = value;
        let mut sliced = false;
        loop {
            match &current.kind {
                ExprKind::Call { args, .. } if self.slice_call(current) => {
                    sliced = true;
                    current = args.first()?;
                }
                ExprKind::Call { function, args, .. } if !sliced && self.lookup(*function) => {
                    current = args.first()?;
                }
                ExprKind::Local(local) if self.loans.slices.contains_key(local) => {
                    return self.loans.slices.get(local).cloned();
                }
                ExprKind::Block(block) if sliced && block.drops.is_empty() => {
                    current = block.tail.as_deref()?;
                }
                ExprKind::Part { base, .. }
                | ExprKind::Element { base, .. }
                | ExprKind::Value { base, .. }
                | ExprKind::Unwrap { value: base, .. }
                    if !sliced || self.place(current).is_none() =>
                {
                    current = base
                }
                _ if sliced => {
                    let place = self.place(current)?;
                    if let Some((root, _)) = self.loans.source(place.local) {
                        return self.place(&self.local(root));
                    }
                    return Some(place);
                }
                _ => return None,
            }
        }
    }

    pub(super) fn compare_operand(&mut self, value: Expr, pos: Pos) -> Expr {
        self.hold_argument(&value, pos);
        if value.ty == Type::Text
            && let Some(place) = self.slice_source(&value)
            && !place
                .hops
                .iter()
                .any(|hop| matches!(hop.into, Inside::Heap { .. }))
        {
            Expr {
                ty: value.ty,
                kind: ExprKind::Borrowed(Box::new(value), pos),
            }
        } else {
            value
        }
    }

    pub(super) fn slice_base(&mut self, base: Expr, pos: Pos) -> Expr {
        if self.lines.is_empty()
            || is_place(&base)
            || self.is_waiting(&base)
            || self.is_slice(&base)
            || base.borrowed_branch()
        {
            return base;
        }
        self.keep_for_line(base, pos)
    }

    pub(super) fn bind_slice(&mut self, value: &Expr, pos: Pos) -> Result<(), Error> {
        if let Some(place) = self.slice_source(value) {
            if place
                .hops
                .iter()
                .any(|hop| matches!(hop.into, Inside::Heap { .. }))
            {
                return Err(needs_copy(pos));
            }
            if self.tables.moves(self.now(value.ty)) {
                self.keep_until_block_end(place.local);
            }
        } else if self.slice_call(value) {
            return Err(needs_copy(pos));
        }
        Ok(())
    }
}

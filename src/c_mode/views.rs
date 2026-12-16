//! Views of parts of a text. `part`, `trim`, `split`, `lines` and `words`
//! of a text that stays where it is give a view into it, or a list of
//! texts with no block that point into it, where the code only reads the
//! result while the text lives unchanged. Anywhere else they copy.

use super::{
    Writer,
    emit::{CExpr, Frame},
    numbers::letters_of,
    quoted::changes,
    texts::{VIEW, view_of},
};
use crate::{
    error::Error,
    typed::{Block, Expr, ExprKind, Type},
};

/// The C functions of `std/text.c` that copy a part of a text, each with
/// the one that gives a view of it.
const FORMS: [(&str, &str); 5] = [
    ("Text_part", "Text_part_view"),
    ("Text_trim", "Text_trim_view"),
    ("Text_split", "Text_split_views"),
    ("Text_lines", "Text_lines_views"),
    ("Text_words", "Text_words_views"),
];

impl Writer<'_> {
    /// The locals whose texts the view of `expr` points into, when `expr`
    /// has one: a call of a form of `FORMS` on a text that stays where it
    /// is, a local, a part or an element of one, or a text the program
    /// keeps. None for any other value.
    pub(super) fn view_roots(&self, expr: &Expr, f: &Frame) -> Option<Vec<usize>> {
        let ExprKind::Call {
            function,
            args,
            changed: None,
        } = &expr.kind
        else {
            return None;
        };
        let symbol = self.function_at(*function).import_c.as_deref()?;
        FORMS.iter().find(|(copy, _)| *copy == symbol)?;
        let (receiver, rest) = args.split_first()?;
        let roots = self.staying(receiver, f)?;
        if changes(rest, &[], &roots, f.types.len()) {
            return None;
        }
        Some(roots)
    }

    /// The locals a text that stays where it is lies in. Empty for a text
    /// the program keeps.
    fn staying(&self, expr: &Expr, f: &Frame) -> Option<Vec<usize>> {
        if letters_of(expr).is_some() {
            return Some(Vec::new());
        }
        match &expr.kind {
            ExprKind::Constant { value, .. } => self.staying(value, f),
            ExprKind::Local(local) => Some(vec![*local]),
            ExprKind::Block(block) if block.drops.is_empty() => {
                match &block.tail.as_deref()?.kind {
                    ExprKind::Local(local) => Some(vec![*local]),
                    _ => None,
                }
            }
            ExprKind::Call { function, args, .. }
                if self.function_at(*function).import_c.as_deref() == Some("Array_slice") =>
            {
                self.staying(args.first()?, f)
            }
            ExprKind::Part { base, .. }
            | ExprKind::Element { base, .. }
            | ExprKind::Value { base, .. }
            | ExprKind::Unwrap { value: base, .. } => self.staying(base, f),
            _ => self.view_roots(expr, f),
        }
    }

    /// No code of `others` and `blocks` changes a text the view of `expr`
    /// points into, so a reader of `expr` can take the view.
    pub(super) fn viewable<'e>(
        &self,
        expr: &Expr,
        others: impl IntoIterator<Item = &'e Expr>,
        blocks: &[&Block],
        f: &Frame,
    ) -> bool {
        self.view_roots(expr, f)
            .is_some_and(|roots| !changes(others, blocks, &roots, f.types.len()))
    }

    /// `operand` for a reader that only reads the value, while no code
    /// changes the text it lies in: a call of a form of `FORMS` gives its
    /// view, as a text with no block, or its list of texts with no block.
    /// The reader checks with `viewable` first.
    pub(super) fn operand_read(
        &mut self,
        expr: &Expr,
        f: &mut Frame,
    ) -> Result<(CExpr, bool), Error> {
        let ExprKind::Call { function, args, .. } = &expr.kind else {
            return self.operand(expr, f);
        };
        let symbol = self.function_at(*function).import_c.clone();
        let Some((copy, view)) = FORMS
            .iter()
            .find(|(copy, _)| Some(*copy) == symbol.as_deref())
            .copied()
        else {
            return self.operand(expr, f);
        };
        if self.view_roots(expr, f).is_none() {
            return self.operand(expr, f);
        }
        let Some((receiver, rest)) = args.split_first() else {
            return self.operand(expr, f);
        };
        let (text, owned) = self.operand_read(receiver, f)?;
        let mut values = vec![view_of(&text.text, f)];
        let mut done = Vec::new();
        for arg in rest {
            let (value, own) = self.operand(arg, f)?;
            let value = if own && self.counted(arg.ty) {
                self.fixed(value, arg.ty, "value", f)
            } else {
                value
            };
            values.push(if arg.ty == Type::Text {
                view_of(&value.text, f)
            } else {
                value.text.clone()
            });
            done.push((arg.ty, value.text, own));
        }
        let values = values.join(", ");
        // A text that is a copy of its own cannot hold a view past its
        // drop, so its part is a copy too.
        let made = if owned {
            let made = self.c_type(expr.ty);
            f.temp(&made, "part", &format!("{copy}({values})"), false)
        } else if expr.ty == Type::Text {
            let part = f.temp(VIEW, "part", &format!("{view}({values})"), text.memory);
            CExpr::fixed(format!("(Text){{{}, 0}}", part.text))
        } else {
            let made = self.c_type(expr.ty);
            f.temp(&made, "pieces", &format!("{view}({values})"), text.memory)
        };
        for (ty, value, own) in done {
            self.done_with(ty, &value, own, f);
        }
        self.done_with(receiver.ty, &text.text, owned, f);
        Ok((made, owned || expr.ty != Type::Text))
    }
}

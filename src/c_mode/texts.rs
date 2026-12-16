//! Texts in quotes and with values in braces, `+=` and comparisons of
//! texts, `print`, `expect` and the `!` behind a value. A text is a text of
//! the standard library, which owns its bytes.

use std::ptr;

use super::{
    Writer,
    emit::{CExpr, Frame},
    numbers::letters_of,
    places::{Spot, c_string},
    print::Line,
    value::{refused, wrapped},
};
use crate::{
    ast::Comparison,
    error::Error,
    typed::{Expr, ExprKind, Out, Piece, Place, Type},
};

/// The C type of a text that a function only reads.
pub(super) const VIEW: &str = "TextView";

/// The C text `text` names a local that is a `TextView`.
pub(super) fn is_view_local(text: &str, f: &Frame) -> bool {
    f.locals
        .iter()
        .zip(&f.views)
        .any(|(name, view)| *view && name == text)
}

/// The `TextView` of the text `text`: a local that is one already as it
/// is, else the view inside the text.
pub(super) fn view_of(text: &str, f: &Frame) -> String {
    if is_view_local(text, f) {
        text.to_string()
    } else if let Some(view) = text
        .strip_prefix("(Text){")
        .and_then(|rest| rest.strip_suffix(", 0}"))
    {
        if view.starts_with('{') {
            format!("({VIEW}){view}")
        } else {
            view.to_string()
        }
    } else if text.starts_with(['*', '&', '!', '-']) {
        format!("({text}).view")
    } else {
        format!("{text}.view")
    }
}

/// A text in quotes as a `TextView`, which needs no block.
pub(super) fn literal_view(letters: &str) -> String {
    format!("({VIEW}){{{}, {}}}", c_string(letters), letters.len())
}

/// A text in quotes as a `Text`. Its capacity is 0, so it needs no block
/// and no drop.
pub(super) fn literal_text(letters: &str) -> String {
    format!("(Text){{{{{}, {}}}, 0}}", c_string(letters), letters.len())
}

/// The C text is a text with capacity 0 written in place, like a text in
/// quotes as `literal_text` writes it. Such a text needs no drop.
pub(super) fn is_literal_text(text: &str) -> bool {
    text.starts_with("(Text){") && text.ends_with(", 0}")
}

/// A value in braces, computed: its C, its type, and whether the C is a
/// value of its own that is dropped after the writes.
struct Computed {
    text: String,
    ty: Type,
    owned: bool,
}

impl Writer<'_> {
    /// The parameter `local` of the function at `at` is a text that the
    /// function neither changes nor keeps, so it comes as a `TextView`.
    pub(super) fn is_view(&self, at: usize, local: usize) -> bool {
        let function = self.function_at(at);
        // A method that changes its text gets it and gives it back.
        let changed_self = local == 0 && function.changing;
        local < function.params
            && function.locals[local] == Type::Text
            && !function.owns(local)
            && !function.mutates(local)
            && !changed_self
    }

    /// Writes a piece of text.
    pub(super) fn write_text(&self, text: &str, f: &mut Frame) {
        if !text.is_empty() {
            f.call(format!("hilen_print_c({});", c_string(text)));
        }
    }

    /// `+=` of a text: the standard library grows the text of the place. A
    /// text in quotes adds its bytes with no text made for it.
    pub(super) fn text_append(
        &mut self,
        args: &[Expr],
        place: &Place,
        f: &mut Frame,
    ) -> Result<CExpr, Error> {
        let [piece] = args else {
            return Err(refused());
        };
        if let Some(letters) = letters_of(piece) {
            let bytes = if letters.is_empty() {
                "nullptr".to_string()
            } else {
                c_string(letters)
            };
            let spot = self.reach(place, false, f)?;
            let line = format!(
                "Text_add_assign_bytes(&{}, {bytes}, {});",
                spot.text(),
                letters.len()
            );
            self.grown(&spot, line, f);
            return Ok(CExpr::none());
        }
        let viewed = self
            .view_roots(piece, f)
            .is_some_and(|roots| !roots.contains(&place.local));
        let (held, owned) = if viewed {
            self.operand_read(piece, f)?
        } else {
            self.operand(piece, f)?
        };
        let held = self.named(held, piece.ty, "piece", f);
        let waiting = f.waiting.len();
        if owned {
            self.wait(piece.ty, &held, f);
        }
        let spot = self.reach(place, false, f)?;
        let line = format!(
            "Text_add_assign(&{}, {});",
            spot.text(),
            view_of(&held.text, f)
        );
        self.grown(&spot, line, f);
        f.waiting.truncate(waiting);
        self.done_with(piece.ty, &held.text, owned, f);
        Ok(CExpr::none())
    }

    fn grown(&self, spot: &Spot, line: String, f: &mut Frame) {
        match spot.local() {
            Some(local) => f.assign(local, line),
            None => f.call(line),
        }
    }

    /// Whether 2 values hold the operator of a comparison, as a condition
    /// of C. `call` is the function of the `==` or the `<` that gives the
    /// operator its meaning, and the others are built from those 2. With
    /// none, 2 numbers or `Bool` values compare as C compares them, and 2
    /// structs field by field.
    pub(super) fn pair_holds(
        &mut self,
        op: Comparison,
        (left, ty): (&str, Type),
        (right, right_type): (&str, Type),
        call: Option<usize>,
        f: &mut Frame,
    ) -> String {
        if let Some(function) = call {
            self.ask(function);
            let name = self.functions[function].clone();
            let (one, other, flip) = match op {
                Comparison::Equal | Comparison::Less => (left, right, false),
                Comparison::NotEqual | Comparison::GreaterEqual => (left, right, true),
                Comparison::Greater => (right, left, false),
                Comparison::LessEqual => (right, left, true),
            };
            let take = |at: usize, value: &str| {
                if self.is_view(function, at) {
                    view_of(value, f)
                } else {
                    value.to_string()
                }
            };
            let (one, other) = (take(0, one), take(1, other));
            let one = self.receiver(function, &one, f);
            let holds = f
                .temp("bool", "holds", &format!("{name}({one}, {other})"), false)
                .text;
            return if flip { format!("!{holds}") } else { holds };
        }
        if ty.is_number() {
            return self.number_holds(op, (left, ty), (right, right_type));
        }
        if matches!(ty, Type::Struct(_)) {
            let same = self.same_helper(ty);
            let c_type = self.c_type(ty);
            let one = f.temp(&c_type, "one", left, false).text;
            let other = f.temp(&c_type, "other", right, false).text;
            let holds = f
                .temp(
                    "int64_t",
                    "same",
                    &format!("{same}(&{one}, &{other})"),
                    false,
                )
                .text;
            return if op == Comparison::NotEqual {
                format!("!{holds}")
            } else {
                holds
            };
        }
        format!("{left} {} {right}", op.written())
    }

    /// `==` or `!=` of a text and a text in quotes, as a condition of C.
    /// The text in quotes is compared from its letters, with no text made
    /// for it.
    pub(super) fn text_is(
        &mut self,
        value: &Expr,
        letters: &str,
        differ: bool,
        f: &mut Frame,
    ) -> Result<CExpr, Error> {
        let (held, owned) = self.operand_read(value, f)?;
        let held = self.named(held, value.ty, "text", f);
        let bytes = if letters.is_empty() {
            "nullptr".to_string()
        } else {
            c_string(letters)
        };
        let same = f
            .temp(
                "int64_t",
                "same",
                &format!(
                    "Text_eq_bytes({}, {bytes}, {})",
                    view_of(&held.text, f),
                    letters.len()
                ),
                false,
            )
            .text;
        self.done_with(value.ty, &held.text, owned, f);
        let operator = if differ { "!=" } else { "==" };
        Ok(CExpr::fixed(format!("{same} {operator} 1")))
    }

    /// A text with values in braces. Each value is computed first, and then
    /// the pieces are written into the new text.
    pub(super) fn format(&mut self, pieces: &[Piece], f: &mut Frame) -> Result<CExpr, Error> {
        let values = self.piece_values(pieces, f)?;
        f.open();
        let mut line = Line::default();
        self.write_pieces(pieces, &values, &mut line, f);
        let apart = f.close();
        let made = if apart.is_empty() {
            f.temp("Text", "made", &line.call("hilen_format"), true)
        } else {
            f.call("hilen_print_begin();");
            f.extend(apart);
            line.flush(f);
            f.temp("Text", "made", "hilen_print_end()", true)
        };
        for value in &values {
            self.done_with(value.ty, &value.text, value.owned, f);
        }
        Ok(made)
    }

    /// The pieces of a text can go straight to a stream: no value runs a
    /// method `text`, whose own prints go out before the text it is in.
    pub(super) fn writes_straight(&self, pieces: &[Piece]) -> bool {
        pieces.iter().all(|piece| match piece {
            Piece::Value(expr) => !self.runs_text_method(expr.ty),
            Piece::Letters(_) => true,
        })
    }

    /// `print` of a text with values in braces. The pieces go straight to
    /// the stream, with no text made for them.
    pub(super) fn print_format(
        &mut self,
        pieces: &[Piece],
        out: Out,
        f: &mut Frame,
    ) -> Result<(), Error> {
        let values = self.piece_values(pieces, f)?;
        self.begin_out(out, f);
        let mut line = Line::default();
        self.write_pieces(pieces, &values, &mut line, f);
        line.letters("\n");
        line.flush(f);
        self.end_out(out, f);
        for value in &values {
            self.done_with(value.ty, &value.text, value.owned, f);
        }
        Ok(())
    }

    /// Each value in braces, computed.
    fn piece_values(&mut self, pieces: &[Piece], f: &mut Frame) -> Result<Vec<Computed>, Error> {
        let mut held = Vec::new();
        let mut kinds = Vec::new();
        let waiting = f.waiting.len();
        let values: Vec<&Expr> = pieces
            .iter()
            .filter_map(|piece| match piece {
                Piece::Value(expr) => Some(expr),
                Piece::Letters(_) => None,
            })
            .collect();
        for piece in pieces {
            if let Piece::Value(expr) = piece {
                let others = values
                    .iter()
                    .filter(|other| !ptr::eq(**other, expr))
                    .copied();
                let (read, owned) = if self.viewable(expr, others, &[], f) {
                    self.operand_read(expr, f)?
                } else {
                    self.operand(expr, f)?
                };
                if owned {
                    self.wait(expr.ty, &read, f);
                }
                kinds.push((expr.ty, owned));
                held.push(f.hold(read, self.c_type(expr.ty)));
            }
        }
        f.waiting.truncate(waiting);
        let texts = f.settle(held);
        Ok(texts
            .into_iter()
            .zip(kinds)
            .map(|(text, (ty, owned))| Computed { text, ty, owned })
            .collect())
    }

    fn write_pieces(
        &mut self,
        pieces: &[Piece],
        values: &[Computed],
        line: &mut Line,
        f: &mut Frame,
    ) {
        let mut computed = values.iter();
        for piece in pieces {
            match piece {
                Piece::Letters(letters) => line.letters(letters),
                Piece::Value(_) => {
                    if let Some(value) = computed.next() {
                        self.write_alone(value.ty, &value.text, line, f);
                    }
                }
            }
        }
    }

    /// The writes go to the stream `out` from here on.
    pub(super) fn begin_out(&self, out: Out, f: &mut Frame) {
        if out == Out::Stderr {
            f.call("hilen_print_error_begin();");
        }
    }

    /// The writes go back to where they went before `begin_out`.
    pub(super) fn end_out(&self, out: Out, f: &mut Frame) {
        if out == Out::Stderr {
            f.call("hilen_print_error_end();");
        }
    }

    /// `expect`: when the condition does not hold, the message goes to
    /// stderr and the program ends. A comparison writes the values it
    /// computed behind the message.
    pub(super) fn expect(
        &mut self,
        condition: &Expr,
        message: &str,
        f: &mut Frame,
    ) -> Result<(), Error> {
        if let ExprKind::Compare {
            first,
            links,
            calls,
        } = &condition.kind
        {
            return self.expect_chain(first, links, calls, message, f);
        }
        let holds = self.truth(condition, f)?;
        self.fail_unless(&holds.text, message, &[], false, f);
        Ok(())
    }

    /// `expect` of a comparison, like `a < b` or `0 <= x < 1`. Each value is
    /// computed once and kept for the message. The chain stops at the first
    /// pair that does not hold, so a value behind it is never computed.
    fn expect_chain(
        &mut self,
        first: &Expr,
        links: &[(Comparison, Expr)],
        calls: &[Option<usize>],
        message: &str,
        f: &mut Frame,
    ) -> Result<(), Error> {
        let chain = links.len() > 1;
        let waiting = f.waiting.len();
        let left = self.value(first, f)?;
        let left = self.fixed(left, first.ty, "left", f);
        if !first.borrowed_branch() {
            self.wait(first.ty, &left, f);
        }
        let mut values = vec![(first.ty, left.text)];
        for (at, (op, right)) in links.iter().enumerate() {
            let computed = self.value(right, f)?;
            let computed = self.fixed(computed, right.ty, "right", f);
            if !right.borrowed_branch() {
                self.wait(right.ty, &computed, f);
            }
            values.push((right.ty, computed.text));
            let [.., (left_type, left), (right_type, right)] = values.as_slice() else {
                return Err(refused());
            };
            let (left, right) = (left.clone(), right.clone());
            let call = calls.get(at).copied().flatten();
            let holds = self.pair_holds(*op, (&left, *left_type), (&right, *right_type), call, f);
            let values_now = values.clone();
            self.fail_unless(&holds, message, &values_now, chain, f);
        }
        f.waiting.truncate(waiting);
        for (at, (ty, value)) in values.iter().enumerate() {
            let source = if at == 0 { first } else { &links[at - 1].1 };
            self.done_with(*ty, value, !source.borrowed_branch(), f);
        }
        Ok(())
    }

    /// Ends the program when the condition does not hold, with the message
    /// of an `expect` on stderr. A comparison of 2 values writes them as
    /// left and right, a `chain` writes every value it computed.
    fn fail_unless(
        &mut self,
        holds: &str,
        message: &str,
        values: &[(Type, String)],
        chain: bool,
        f: &mut Frame,
    ) {
        f.open();
        f.call("hilen_print_error_begin();");
        let mut line = Line::default();
        line.letters(message);
        let count = values.len();
        for (at, (ty, value)) in values.iter().enumerate() {
            let before = match (chain, at) {
                (false, 0) => ", left is ",
                (false, _) => ", right is ",
                (true, 0) => ", the values are ",
                (true, _) if at + 1 == count => " and ",
                (true, _) => ", ",
            };
            line.letters(before);
            self.write_inside(*ty, value, &mut line, f);
        }
        line.letters("\n");
        line.flush(f);
        f.call("hilen_expect_failed();");
        let fail = f.close();
        f.nest(vec![(format!("if (!{})", wrapped(holds)), fail)]);
    }

    /// The `!` behind a value: what its `Some` or its `Ok` holds, a value
    /// of the type `ty`. Any other case writes `message` and the value to
    /// stderr and ends the program.
    pub(super) fn unwrap(
        &mut self,
        value: &Expr,
        option: bool,
        message: &str,
        ty: Type,
        f: &mut Frame,
    ) -> Result<CExpr, Error> {
        // A local or a field of it is read in place, and its part is a copy.
        // Any other value is a copy of its own, whose first case holds only
        // its part, so the part takes over what the whole holds.
        if let Some(whole) = self.borrowed(value, f)? {
            let part = self.unwrapped_part(value, &whole, option, message, ty, f);
            return Ok(self.cloned(ty, part, f));
        }
        let whole = self.value(value, f)?;
        let whole = self.fixed(whole, value.ty, "whole", f);
        Ok(self.unwrapped_part(value, &whole, option, message, ty, f))
    }

    /// What the `Some` or the `Ok` of the value `whole` holds. Any other
    /// case writes `message` and the value to stderr and ends the program.
    pub(super) fn unwrapped_part(
        &mut self,
        value: &Expr,
        whole: &CExpr,
        option: bool,
        message: &str,
        ty: Type,
        f: &mut Frame,
    ) -> CExpr {
        let failed = self.is_case(value.ty, &whole.text, 1);
        f.open();
        f.call("hilen_print_error_begin();");
        let mut line = Line::default();
        line.letters(message);
        if option {
            line.letters("`None`");
        } else {
            self.write_inside(value.ty, &whole.text, &mut line, f);
        }
        line.letters("\n");
        line.flush(f);
        f.call("hilen_expect_failed();");
        let fail = f.close();
        f.nest(vec![(format!("if ({failed})"), fail)]);
        if ty == Type::Unit {
            return CExpr::none();
        }
        let path = self.case_value(value.ty, 0, 0);
        whole.with(format!("{}{path}", whole.text))
    }
}

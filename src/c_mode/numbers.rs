//! Numbers and comparisons. An operator of whole numbers checks its result, and
//! a result that leaves the range of its type stops the program with the
//! message of the machine code. A comparison, `not`, `and` and `or` give a
//! condition of C.

use super::{
    Writer,
    emit::{CExpr, Frame},
    value::{refused, wrapped},
};
use crate::{
    ast::{BinaryOp, Comparison, Logic},
    error::Error,
    number::{self, Whole, common, fits},
    typed::{BitOp, Expr, ExprKind, Type},
};

/// The number the standard library knows an operator of 128 bit numbers by.
fn wide_code(op: BinaryOp) -> i64 {
    match op {
        BinaryOp::Add => 0,
        BinaryOp::Subtract => 1,
        BinaryOp::Multiply => 2,
        BinaryOp::Divide => 3,
        BinaryOp::Remainder => 4,
        BinaryOp::Power => 5,
    }
}

/// The message for an operator whose result left the range of its type.
fn left_range(op: BinaryOp, whole: Whole) -> String {
    format!(
        "the result of `{}` does not fit {}, which holds {} to {}",
        op.written(),
        number::a(&whole.name()),
        whole.least(),
        whole.most()
    )
}

/// The message for a number that a change of type cannot keep.
fn does_not_fit(whole: Whole) -> String {
    format!(
        "a number does not fit {}, which holds {} to {}",
        number::a(&whole.name()),
        whole.least(),
        whole.most()
    )
}

/// A real number as C writes it, which reads back as the same number.
pub(super) fn real_literal(number: f64) -> String {
    if number.is_nan() {
        return "__builtin_nan(\"\")".to_string();
    }
    if number.is_infinite() {
        return if number > 0.0 {
            "__builtin_inf()".to_string()
        } else {
            "(-__builtin_inf())".to_string()
        };
    }
    let text = format!("{number:?}");
    if number < 0.0 || text.starts_with('-') {
        format!("({text})")
    } else {
        text
    }
}

/// A whole number of 128 bits as C writes it.
fn wide_literal(bits: u128, signed: bool) -> String {
    let c_type = if signed {
        "__int128"
    } else {
        "unsigned __int128"
    };
    let value = bits.cast_signed();
    if signed && let Ok(small) = i64::try_from(value) {
        return format!("(({c_type}){})", int64_literal(small));
    }
    if !signed && let Ok(small) = u64::try_from(bits) {
        return format!("(({c_type}){small}u)");
    }
    let high = u64::try_from(bits >> 64).unwrap_or(u64::MAX);
    let low = u64::try_from(bits & u128::from(u64::MAX)).unwrap_or(u64::MAX);
    format!("((({c_type}){high}u << 64) | {low}u)")
}

/// A whole number of 64 bits with a sign as C writes it.
fn int64_literal(value: i64) -> String {
    if value == i64::MIN {
        "INT64_MIN".to_string()
    } else if value < 0 {
        format!("({value})")
    } else {
        value.to_string()
    }
}

/// `value` as the C type of `whole`. A value of 64 bits has that type
/// already, or the `int` of a written number, which holds the same value.
/// C computes a smaller number as an `int`.
fn narrowed(whole: Whole, value: &str) -> String {
    if whole.bits == 64 {
        value.to_string()
    } else {
        format!("({}){value}", super::types::whole_type(whole))
    }
}

/// The header of C that declares `pow`.
pub(super) const MATH_H: &str = "math.h";

/// An operator between 2 real numbers.
fn real_operator(op: BinaryOp, left: &str, right: &str) -> CExpr {
    CExpr::fixed(match op {
        BinaryOp::Add => format!("({left} + {right})"),
        BinaryOp::Subtract => format!("({left} - {right})"),
        BinaryOp::Multiply => format!("({left} * {right})"),
        BinaryOp::Divide => format!("({left} / {right})"),
        BinaryOp::Remainder => format!("hilen_rest({left}, {right})"),
        BinaryOp::Power => format!("pow({left}, {right})"),
    })
}

/// A side of `&&` or `||`: a name, a field or a word of C for a value as
/// it is, any other value in `( )`.
fn logic_side(value: &CExpr) -> String {
    if value.is_place() || matches!(value.text.as_str(), "true" | "false") {
        value.text.clone()
    } else {
        wrapped(&value.text)
    }
}

/// The value of a whole number of up to 64 bits written as C writes it,
/// like `2`, `(-7)` or `5u`. None for any other text.
fn written_whole(text: &str) -> Option<i128> {
    let text = text
        .strip_prefix('(')
        .and_then(|inner| inner.strip_suffix(')'))
        .unwrap_or(text);
    text.strip_suffix('u').unwrap_or(text).parse().ok()
}

impl Writer<'_> {
    /// A written number of the type `ty`: a real, a `Bool` as 1 or 0, or
    /// an address that is 0.
    pub(super) fn number(&self, number: f64, ty: Type) -> String {
        match ty {
            Type::Real => real_literal(number),
            Type::Float32 => {
                let single = number as f32;
                if single.is_nan() || single.is_infinite() {
                    format!("(float){}", real_literal(f64::from(single)))
                } else if single < 0.0 {
                    format!("({single:?}f)")
                } else {
                    format!("{single:?}f")
                }
            }
            Type::Bool => (if number == 0.0 { "false" } else { "true" }).to_string(),
            Type::Whole(whole) => {
                self.whole((number as i64).cast_unsigned().into(), Type::Whole(whole))
            }
            _ => self.zero(ty),
        }
    }

    /// A written whole number of the type `ty`, from its bits.
    pub(super) fn whole(&self, bits: u128, ty: Type) -> String {
        let Type::Whole(whole) = ty else {
            return "0".to_string();
        };
        if whole.wide() {
            return wide_literal(bits, whole.signed);
        }
        let mask = if whole.bits >= 64 {
            u64::MAX
        } else {
            (1_u64 << whole.bits) - 1
        };
        let low = u64::try_from(bits & u128::from(u64::MAX)).unwrap_or(0) & mask;
        if whole.signed {
            let shift = 64 - u32::from(whole.bits);
            let value = (low.cast_signed() << shift) >> shift;
            int64_literal(value)
        } else if low > i64::MAX.cast_unsigned() {
            format!("{low}u")
        } else {
            low.to_string()
        }
    }

    /// An operator between 2 numbers of the type `ty`.
    pub(super) fn arithmetic(
        &mut self,
        op: BinaryOp,
        ty: Type,
        left: &str,
        right: &str,
        f: &mut Frame,
    ) -> CExpr {
        if matches!(op, BinaryOp::Power) && matches!(ty, Type::Real | Type::Float32) {
            self.include(MATH_H);
        }
        match ty {
            Type::Real => real_operator(op, left, right),
            Type::Float32 => match op {
                // C has these for 64 bits, so they run there.
                BinaryOp::Remainder | BinaryOp::Power => {
                    let real =
                        real_operator(op, &format!("(double){left}"), &format!("(double){right}"));
                    CExpr::fixed(format!("(float){}", real.text))
                }
                _ => real_operator(op, left, right),
            },
            Type::Whole(whole) if whole.wide() => self.wide_operator(op, whole, left, right, f),
            Type::Whole(whole) => self.whole_operator(op, whole, left, right, f),
            _ => CExpr::fixed("0"),
        }
    }

    /// An operator between 2 whole numbers of up to 64 bits. A function of
    /// `std/number.h` computes it and checks its result.
    fn whole_operator(
        &mut self,
        op: BinaryOp,
        whole: Whole,
        left: &str,
        right: &str,
        f: &mut Frame,
    ) -> CExpr {
        let c_type = super::types::whole_type(whole);
        let checked = |method: &str, f: &mut Frame| {
            f.given(
                c_type,
                &format!("{}_{method}({left}, {right})", whole.c_word()),
            )
        };
        match op {
            BinaryOp::Add => checked("add", f),
            BinaryOp::Subtract => checked("sub", f),
            BinaryOp::Multiply => checked("mul", f),
            BinaryOp::Divide | BinaryOp::Remainder => {
                // A written divisor that no check can fail on divides in
                // place. Only the smallest number divided by -1 does not
                // fit, and a rest of a division by -1 is 0.
                let divisor = written_whole(right);
                let safe =
                    divisor.is_some_and(|value| value != 0 && (!whole.signed || value != -1));
                let (method, operator) = if op == BinaryOp::Divide {
                    ("div", "/")
                } else {
                    ("rem", "%")
                };
                if safe {
                    CExpr::fixed(narrowed(whole, &format!("({left} {operator} {right})")))
                } else {
                    checked(method, f)
                }
            }
            BinaryOp::Power => {
                let power = format!(
                    "hilen_power({left}, {right}, {}, {}, {})",
                    i64::from(whole.signed),
                    whole.bits,
                    super::places::c_string(&left_range(op, whole))
                );
                // `hilen_power` gives an `int64_t`.
                CExpr::fixed(if c_type == "int64_t" {
                    power
                } else {
                    format!("({c_type}){power}")
                })
            }
        }
    }

    /// An operator between 2 whole numbers of 128 bits, which the standard
    /// library computes.
    fn wide_operator(
        &mut self,
        op: BinaryOp,
        whole: Whole,
        left: &str,
        right: &str,
        f: &mut Frame,
    ) -> CExpr {
        let c_type = super::types::whole_type(whole);
        let first = f.temp(c_type, "left", left, false).text;
        let second = f.temp(c_type, "right", right, false).text;
        let out = f.slot(c_type, "result", "0");
        f.call(format!(
            "hilen_int128_operator({}, {}, (const uint64_t *)&{first}, (const uint64_t *)&{second}, (uint64_t *)&{out}, {});",
            wide_code(op),
            i64::from(whole.signed),
            super::places::c_string(&left_range(op, whole))
        ));
        CExpr::fixed(out)
    }

    /// A minus in front of a number of the type `ty`.
    pub(super) fn negated(&mut self, ty: Type, value: CExpr, f: &mut Frame) -> CExpr {
        match ty {
            Type::Real | Type::Float32 => value.with(format!("(-{})", value.text)),
            Type::Whole(_) => {
                let zero = self.whole(0, ty);
                self.arithmetic(BinaryOp::Subtract, ty, &zero, &value.text, f)
            }
            _ => value,
        }
    }

    /// The value of a number of the type `from` as a number of the type
    /// `to`. A change that cannot keep the number stops the program.
    pub(super) fn convert(&mut self, from: Type, to: Type, value: CExpr, f: &mut Frame) -> CExpr {
        if from == to {
            return value;
        }
        let text = value.text.clone();
        match (from, to) {
            (Type::Float32, Type::Real) => value.with(format!("(double){text}")),
            (Type::Real, Type::Float32) => value.with(format!("(float){text}")),
            (Type::Whole(whole), Type::Real | Type::Float32) => {
                let real = if whole.wide() {
                    format!(
                        "hilen_int128_to_double((uint64_t){text}, (uint64_t)({text} >> 64), {})",
                        i64::from(whole.signed)
                    )
                } else {
                    format!("(double){text}")
                };
                if to == Type::Float32 {
                    value.with(format!("(float){real}"))
                } else {
                    value.with(real)
                }
            }
            (Type::Real | Type::Float32, Type::Whole(whole)) => {
                let real = if from == Type::Float32 {
                    format!("(double){text}")
                } else {
                    text
                };
                self.real_to_whole(&real, whole, f)
            }
            (Type::Whole(old), Type::Whole(new)) => self.whole_to_whole(old, new, value, f),
            _ => value,
        }
    }

    /// A real as a whole number, with what stands behind its dot dropped.
    fn real_to_whole(&mut self, real: &str, whole: Whole, f: &mut Frame) -> CExpr {
        let c_type = super::types::whole_type(whole);
        if whole.wide() {
            let out = f.slot(c_type, "whole", "0");
            f.call(format!(
                "hilen_double_to_int128({real}, {}, (uint64_t *)&{out}, {});",
                i64::from(whole.signed),
                super::places::c_string(&does_not_fit(whole))
            ));
            return CExpr::fixed(out);
        }
        f.given(c_type, &format!("{}_from_double({real})", whole.c_word()))
    }

    /// A whole number of the type `old` as one of the type `new`, which
    /// stops the program when the number does not fit.
    fn whole_to_whole(&mut self, old: Whole, new: Whole, value: CExpr, f: &mut Frame) -> CExpr {
        let c_type = super::types::whole_type(new);
        if fits(Type::Whole(old), Type::Whole(new)) {
            return value.with(format!("({c_type}){}", value.text));
        }
        let from = if old.signed { "int128" } else { "uint128" };
        f.given(
            c_type,
            &format!("{}_from_{from}({})", new.c_word(), value.text),
        )
    }

    /// A bit operation of 2 whole numbers. The left one is of the type
    /// `ty`. The right one is of that type too, or for a shift a count of
    /// bits of its own type.
    pub(super) fn bits(
        &mut self,
        op: BitOp,
        ty: Type,
        left: &str,
        (right, right_type): (&str, Type),
        f: &mut Frame,
    ) -> CExpr {
        let (Type::Whole(whole), Type::Whole(_)) = (ty, right_type) else {
            return CExpr::fixed("0");
        };
        let c_type = super::types::whole_type(whole);
        let up = match op {
            BitOp::ShiftLeft => true,
            BitOp::ShiftRight => false,
            BitOp::And => return CExpr::fixed(narrowed(whole, &format!("({left} & {right})"))),
            BitOp::Or => return CExpr::fixed(narrowed(whole, &format!("({left} | {right})"))),
            BitOp::Xor => return CExpr::fixed(narrowed(whole, &format!("({left} ^ {right})"))),
        };
        // The count goes in as 128 bits with no sign, so a count below 0
        // is a big one, which the check refuses.
        if whole.wide() {
            let value = f.temp(c_type, "moved", left, false).text;
            let out = f.slot(c_type, "shifted", "0");
            f.call(format!(
                "hilen_int128_shift({}, {}, (const uint64_t *)&{value}, {right}, (uint64_t *)&{out});",
                i64::from(up),
                i64::from(whole.signed)
            ));
            return CExpr::fixed(out);
        }
        let method = if up { "shl" } else { "shr" };
        f.given(
            c_type,
            &format!("{}_{method}({left}, {right})", whole.c_word()),
        )
    }

    /// Whether 2 numbers hold an operator of a comparison, as a condition of C.
    /// Each has its own type, and they are compared in the one that holds
    /// every value of both.
    pub(super) fn number_holds(
        &self,
        op: Comparison,
        (left, left_type): (&str, Type),
        (right, right_type): (&str, Type),
    ) -> String {
        let ty = common(left_type, right_type).unwrap_or(left_type);
        let side = |text: &str, from: Type| -> String {
            if from == ty {
                text.to_string()
            } else {
                format!("({}){text}", self.c_type(ty))
            }
        };
        format!(
            "{} {} {}",
            side(left, left_type),
            op.written(),
            side(right, right_type)
        )
    }

    /// The index of an element of an array, or a place in a text, as the whole
    /// number of 64 bits the standard library takes. A real has to be a whole
    /// number, which the standard library checks.
    pub(super) fn index(&mut self, expr: &Expr, f: &mut Frame) -> Result<String, Error> {
        let value = self.value(expr, f)?;
        Ok(match expr.ty {
            Type::Whole(whole) if whole.wide() => {
                let made = self.whole_to_whole(whole, Whole::I64, value, f);
                made.text
            }
            Type::Whole(whole) if whole.bits == 64 && whole.signed => value.text,
            Type::Whole(_) => format!("(int64_t){}", value.text),
            Type::Float32 => format!("hilen_double_index((double){})", value.text),
            _ => format!("hilen_double_index({})", value.text),
        })
    }

    /// A `Bool` as a condition of C, for a branch to ask.
    pub(super) fn truth(&mut self, expr: &Expr, f: &mut Frame) -> Result<CExpr, Error> {
        match &expr.kind {
            ExprKind::Compare {
                first,
                links,
                calls,
            } => self.compare(first, links, calls, f),
            ExprKind::Not(inner) => {
                let inner = self.truth(inner, f)?;
                let text = if inner.is_place() {
                    format!("!{}", inner.text)
                } else {
                    format!("!{}", wrapped(&inner.text))
                };
                Ok(inner.with(text))
            }
            ExprKind::Logic { op, left, right } => {
                let left = self.truth(left, f)?;
                f.open();
                let right = self.truth(right, f)?;
                let rest = f.close();
                let operator = match op {
                    Logic::And => "&&",
                    Logic::Or => "||",
                    Logic::Xor => return Err(refused()),
                };
                if rest.is_empty() {
                    return Ok(left.join(
                        &right,
                        format!("{} {operator} {}", logic_side(&left), logic_side(&right)),
                    ));
                }
                // `and` stops at false, `or` stops at true.
                let answer = f.temp("bool", "answer", &wrapped(&left.text), false).text;
                let ask = match op {
                    Logic::And => format!("if ({answer})"),
                    _ => format!("if (!{answer})"),
                };
                f.open();
                f.extend(rest);
                f.line(format!("{answer} = {};", wrapped(&right.text)));
                let inside = f.close();
                f.nest(vec![(ask, inside)]);
                Ok(CExpr::fixed(answer))
            }
            // A `Bool` that a local, a field or a call holds is 1 or 0.
            _ => self.value(expr, f),
        }
    }

    /// A chain of comparisons. Each value is computed once, and the chain
    /// stops at the first pair that does not hold.
    fn compare(
        &mut self,
        first: &Expr,
        links: &[(Comparison, Expr)],
        calls: &[Option<usize>],
        f: &mut Frame,
    ) -> Result<CExpr, Error> {
        let call = |at: usize| calls.get(at).copied().flatten();
        // A text and a text in quotes need no text made for the quotes.
        if let [(op, right)] = links
            && op.equality()
            && first.ty == Type::Text
        {
            let differ = *op == Comparison::NotEqual;
            match (letters_of(first), letters_of(right)) {
                (None, Some(letters)) => return self.text_is(first, letters, differ, f),
                (Some(letters), None) => return self.text_is(right, letters, differ, f),
                _ => {}
            }
        }
        let computed = self.value(first, f)?;
        let mut left = (computed, first.ty);
        let waiting = f.waiting.len();
        let mut borrowed = first.borrowed_branch();
        if !borrowed {
            self.wait(left.1, &left.0, f);
        }
        let Some(((last_op, last), before)) = links.split_last() else {
            return Err(refused());
        };
        let answer = if before.is_empty() {
            None
        } else {
            Some(f.slot("bool", "holds", "false"))
        };
        // Each pair that holds opens the block of the next one.
        let mut outs = Vec::new();
        for (at, (op, right)) in before.iter().enumerate() {
            let (left_read, computed) = self.next_link(&left, right, f)?;
            f.waiting.truncate(waiting);
            if !right.borrowed_branch() {
                self.wait(right.ty, &computed, f);
            }
            let holds = self.holds(
                *op,
                (&left_read, left.1, borrowed),
                (&computed, right.ty),
                call(at),
                f,
            );
            if let Some(answer) = &answer {
                f.line(format!("{answer} = {};", wrapped(&holds)));
                outs.push((right.ty, computed.text.clone(), right.borrowed_branch()));
                f.open();
            }
            borrowed = right.borrowed_branch();
            left = (computed, right.ty);
        }
        let (left_read, computed) = self.next_link(&left, last, f)?;
        f.waiting.truncate(waiting);
        let holds = self.holds(
            *last_op,
            (&left_read, left.1, borrowed),
            (&computed, last.ty),
            call(before.len()),
            f,
        );
        let Some(answer) = answer else {
            if last.borrowed_branch() || !self.counted(last.ty) {
                return Ok(left_read.join(&computed, holds));
            }
            let holds = f.temp("bool", "holds", &wrapped(&holds), false);
            self.release(last.ty, &computed.text, f);
            return Ok(holds);
        };
        f.line(format!("{answer} = {};", wrapped(&holds)));
        self.done_with(last.ty, &computed.text, !last.borrowed_branch(), f);
        // The chain stops at a pair that does not hold, so the right value
        // of it is dropped on the way out too.
        while let Some((ty, right, borrowed)) = outs.pop() {
            let inside = f.close();
            if !borrowed && self.counted(ty) {
                f.open();
                self.release(ty, &right, f);
                let out = f.close();
                f.nest(vec![
                    (format!("if ({answer})"), inside),
                    ("else".to_string(), out),
                ]);
            } else {
                f.nest(vec![(format!("if ({answer})"), inside)]);
            }
        }
        Ok(CExpr::fixed(answer))
    }

    /// The left value of a link as it was read, and the right value, which
    /// is computed behind it.
    fn next_link(
        &mut self,
        left: &(CExpr, Type),
        right: &Expr,
        f: &mut Frame,
    ) -> Result<(CExpr, CExpr), Error> {
        let held = f.hold(left.0.clone(), self.c_type(left.1));
        let computed = self.value(right, f)?;
        let text = f.settle_one(held);
        let read = if text == left.0.text {
            left.0.clone()
        } else {
            CExpr::fixed(text)
        };
        Ok((read, computed))
    }

    /// Whether 2 neighbors of a chain hold the operator, as a condition of C.
    /// The left one is not needed after it, a text is dropped.
    fn holds(
        &mut self,
        op: Comparison,
        (left, ty, borrowed): (&CExpr, Type, bool),
        (right, right_type): (&CExpr, Type),
        call: Option<usize>,
        f: &mut Frame,
    ) -> String {
        let holds = self.pair_holds(op, (&left.text, ty), (&right.text, right_type), call, f);
        self.done_with(ty, &left.text, !borrowed, f);
        holds
    }
}

/// The letters of a text in quotes, or of a text the checker knows.
pub(super) fn letters_of(expr: &Expr) -> Option<&str> {
    match &expr.kind {
        ExprKind::Text(letters) | ExprKind::Known(crate::meta::Known::Text(letters)) => {
            Some(letters)
        }
        _ => None,
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::library::{CFile, HEADERS, SOURCES};

    fn text_of(files: &[CFile], name: &str) -> &'static str {
        files.iter().find(|file| file.name == name).unwrap().text
    }

    // The failure this guards: a check of `std/number.h` that tells
    // another range than the type has, or a message the compiler does not
    // write for that check.
    #[test]
    fn each_check_of_the_standard_library_tells_the_range_of_its_type() {
        let header = text_of(&HEADERS, "number.h");
        for bits in [8, 16, 32, 64] {
            for signed in [true, false] {
                let whole = Whole { bits, signed };
                let named = number::a(&whole.name());
                let range = format!("{} to {}", whole.least(), whole.most());
                let head = format!(
                    "({}, {}, {bits}, \"{}\", \"{named}\", \"{range}\"",
                    whole.c_word(),
                    super::super::types::whole_type(whole),
                    bits - 1
                );
                let row = if signed {
                    format!(
                        "HILEN_SIGNED{head}, INT{bits}_MIN, INT{bits}_MAX, -0x1p{}, 0x1p{})",
                        bits - 1,
                        bits - 1
                    )
                } else {
                    format!("HILEN_UNSIGNED{head}, UINT{bits}_MAX, 0x1p{bits})")
                };
                assert!(header.contains(&row), "{row}");
                let ops = [
                    BinaryOp::Add,
                    BinaryOp::Subtract,
                    BinaryOp::Multiply,
                    BinaryOp::Divide,
                ];
                for op in ops {
                    let message = left_range(op, whole);
                    let template = format!(
                        "\"the result of `{}` does not fit \" named \", which holds \" range",
                        op.written()
                    );
                    assert_eq!(
                        message,
                        format!(
                            "the result of `{}` does not fit {named}, which holds {range}",
                            op.written()
                        )
                    );
                    assert!(header.contains(&template), "{template}");
                }
                assert_eq!(
                    does_not_fit(whole),
                    format!("a number does not fit {named}, which holds {range}")
                );
            }
        }
        assert!(header.contains("\"a number does not fit \" named \", which holds \" range"));
        assert!(header.contains("\"a shift moves \" named \" by 0 to \" last \" bits\""));
        let source = text_of(&SOURCES, "number.c");
        for signed in [true, false] {
            let wide = Whole { bits: 128, signed };
            assert!(header.contains(&format!("\"{}\"", does_not_fit(wide))));
            let shift = format!(
                "\"a shift moves {} by 0 to 127 bits\"",
                number::a(&wide.name())
            );
            assert!(source.contains(&shift), "{shift}");
        }
    }
}

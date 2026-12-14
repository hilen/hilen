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

/// An end of the range of a whole number type as C writes it next to a
/// value with a sign or with none.
fn bound(value: i128, signed: bool) -> String {
    if signed {
        match i64::try_from(value) {
            Ok(small) => int64_literal(small),
            Err(_) => wide_literal(value.cast_unsigned(), true),
        }
    } else {
        match u64::try_from(value) {
            Ok(small) => format!("{small}u"),
            Err(_) => wide_literal(value.cast_unsigned(), false),
        }
    }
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

    /// The number 1 of the type `ty`, the step of a counter.
    pub(super) fn one(&self, ty: Type) -> String {
        match ty {
            Type::Whole(_) => self.whole(1, ty),
            _ => self.number(1.0, ty),
        }
    }

    /// Stops the program with a message when the condition holds.
    pub(super) fn fail_if(&self, condition: &str, message: &str, f: &mut Frame) {
        f.line(format!(
            "if {} math_fail({});",
            wrapped(condition),
            super::places::c_string(message)
        ));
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
        match ty {
            Type::Real => self.real_operator(op, left, right),
            Type::Float32 => match op {
                // C has these for 64 bits, so they run there.
                BinaryOp::Remainder | BinaryOp::Power => {
                    let real = self.real_operator(
                        op,
                        &format!("(double){left}"),
                        &format!("(double){right}"),
                    );
                    CExpr::fixed(format!("(float){}", real.text))
                }
                _ => self.real_operator(op, left, right),
            },
            Type::Whole(whole) if whole.wide() => self.wide_operator(op, whole, left, right, f),
            Type::Whole(whole) => self.whole_operator(op, whole, left, right, f),
            _ => CExpr::fixed("0"),
        }
    }

    fn real_operator(&self, op: BinaryOp, left: &str, right: &str) -> CExpr {
        CExpr::fixed(match op {
            BinaryOp::Add => format!("({left} + {right})"),
            BinaryOp::Subtract => format!("({left} - {right})"),
            BinaryOp::Multiply => format!("({left} * {right})"),
            BinaryOp::Divide => format!("({left} / {right})"),
            BinaryOp::Remainder => format!("math_rest({left}, {right})"),
            BinaryOp::Power => {
                self.power.replace(true);
                format!("pow({left}, {right})")
            }
        })
    }

    /// An operator between 2 whole numbers of up to 64 bits, which checks its
    /// result.
    fn whole_operator(
        &mut self,
        op: BinaryOp,
        whole: Whole,
        left: &str,
        right: &str,
        f: &mut Frame,
    ) -> CExpr {
        let message = left_range(op, whole);
        let c_type = super::types::whole_type(whole);
        match op {
            BinaryOp::Add | BinaryOp::Subtract | BinaryOp::Multiply => {
                let (checked, base) = match op {
                    BinaryOp::Add => ("add", "sum"),
                    BinaryOp::Subtract => ("sub", "difference"),
                    _ => ("mul", "product"),
                };
                let name = f.slot(c_type, base, "0");
                self.fail_if(
                    &format!("ckd_{checked}(&{name}, {left}, {right})"),
                    &message,
                    f,
                );
                CExpr::fixed(name)
            }
            BinaryOp::Divide | BinaryOp::Remainder => {
                // A written divisor needs only the checks that can fail.
                let divisor = written_whole(right);
                if divisor.is_none_or(|value| value == 0) {
                    self.fail_if(&format!("{right} == 0"), "division by 0", f);
                }
                let minus_one = divisor.is_none_or(|value| value == -1);
                if !whole.signed {
                    let operator = if op == BinaryOp::Divide { "/" } else { "%" };
                    return CExpr::fixed(narrowed(whole, &format!("({left} {operator} {right})")));
                }
                if op == BinaryOp::Divide {
                    // The smallest number divided by -1 is 1 more than the
                    // biggest one.
                    if minus_one {
                        let least = bound(whole.least(), true);
                        self.fail_if(&format!("{left} == {least} && {right} == -1"), &message, f);
                    }
                    CExpr::fixed(narrowed(whole, &format!("({left} / {right})")))
                } else if minus_one {
                    // The rest of a division by -1 is 0. The machine
                    // divides to find a rest, so it gets a 1 there.
                    CExpr::fixed(narrowed(
                        whole,
                        &format!("({left} % ({right} == -1 ? 1 : {right}))"),
                    ))
                } else {
                    CExpr::fixed(narrowed(whole, &format!("({left} % {right})")))
                }
            }
            BinaryOp::Power => {
                let power = format!(
                    "math_power({left}, {right}, {}, {}, {})",
                    i64::from(whole.signed),
                    whole.bits,
                    super::places::c_string(&message)
                );
                // `math_power` gives an `int64_t`.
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
            "math_wide_operator({}, {}, (const uint64_t *)&{first}, (const uint64_t *)&{second}, (uint64_t *)&{out}, {});",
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
                        "math_wide_to_real((uint64_t){text}, (uint64_t)({text} >> 64), {})",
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
        let message = does_not_fit(whole);
        let c_type = super::types::whole_type(whole);
        if whole.wide() {
            let out = f.slot(c_type, "whole", "0");
            f.call(format!(
                "math_real_to_wide({real}, {}, (uint64_t *)&{out}, {});",
                i64::from(whole.signed),
                super::places::c_string(&message)
            ));
            return CExpr::fixed(out);
        }
        let cut = f
            .temp("double", "cut", &format!("__builtin_trunc({real})"), false)
            .text;
        // Both ends are powers of 2 or 0, which a real holds exactly. A
        // real that is no number fails both tests.
        let bottom = real_literal(whole.least() as f64);
        let top = real_literal(whole.most() as f64 + 1.0);
        self.fail_if(
            &format!("!({cut} >= {bottom} && {cut} < {top})"),
            &message,
            f,
        );
        CExpr::fixed(format!("({c_type}){cut}"))
    }

    /// A whole number of the type `old` as one of the type `new`, which
    /// stops the program when the number does not fit.
    fn whole_to_whole(&mut self, old: Whole, new: Whole, value: CExpr, f: &mut Frame) -> CExpr {
        let c_type = super::types::whole_type(new);
        if fits(Type::Whole(old), Type::Whole(new)) {
            return value.with(format!("({c_type}){}", value.text));
        }
        let message = does_not_fit(new);
        let held = self.fixed(value, Type::Whole(old), "number", f);
        let text = held.text.clone();
        let mut outside = Vec::new();
        if old.wide() && new.wide() {
            // A number with its top bit set is below 0 with a sign and too
            // big for one without.
            outside.push(format!("(__int128){text} < 0"));
        } else {
            if old.signed && new.least() > old.least() {
                outside.push(format!("{text} < {}", bound(new.least(), true)));
            }
            let most = i128::try_from(new.most()).unwrap_or(i128::MAX);
            let old_most = i128::try_from(old.most()).unwrap_or(i128::MAX);
            if most < old_most {
                outside.push(format!("{text} > {}", bound(most, old.signed)));
            }
        }
        if !outside.is_empty() {
            self.fail_if(&outside.join(" || "), &message, f);
        }
        held.with(format!("({c_type}){text}"))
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
        let (Type::Whole(whole), Type::Whole(count)) = (ty, right_type) else {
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
        let message = format!(
            "a shift moves {} by 0 to {} bits",
            number::a(&whole.name()),
            whole.bits - 1
        );
        // A count below 0 is a big one when it is read with no sign.
        let by = if count.wide() {
            self.fail_if(&format!("({right} >> 64) != 0"), &message, f);
            format!("(uint64_t){right}")
        } else if count.signed {
            format!("(uint64_t)(int64_t){right}")
        } else {
            format!("(uint64_t){right}")
        };
        self.fail_if(&format!("{by} >= {}u", whole.bits), &message, f);
        if whole.wide() {
            let value = f.temp(c_type, "moved", left, false).text;
            let out = f.slot(c_type, "shifted", "0");
            f.call(format!(
                "math_wide_shift({}, {}, (const uint64_t *)&{value}, {by}, (uint64_t *)&{out});",
                i64::from(up),
                i64::from(whole.signed)
            ));
            return CExpr::fixed(out);
        }
        // A written number is an `int` in C, too small for a shift by up
        // to 63 bits.
        let wide = if whole.signed {
            format!("(int64_t){left}")
        } else {
            format!("(uint64_t){left}")
        };
        CExpr::fixed(match (up, whole.signed) {
            // A number with a sign moves its bits as one with none.
            (true, true) => format!("({c_type})((uint64_t){left} << {by})"),
            (true, false) => narrowed(whole, &format!("({wide} << {by})")),
            (false, _) => narrowed(whole, &format!("({wide} >> {by})")),
        })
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
                let made = self.whole_to_whole(whole, Whole::Z, value, f);
                made.text
            }
            Type::Whole(whole) if whole.bits == 64 && whole.signed => value.text,
            Type::Whole(_) => format!("(int64_t){}", value.text),
            Type::Float32 => format!("math_real_index((double){})", value.text),
            _ => format!("math_real_index({})", value.text),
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
    /// stops at the first pair that does not hold. A text is a copy of its
    /// own here, dropped once it is compared.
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
        self.wait(left.1, &left.0, f);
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
            self.wait(right.ty, &computed, f);
            let holds = self.holds(
                *op,
                (&left_read, left.1),
                (&computed, right.ty),
                call(at),
                f,
            );
            if let Some(answer) = &answer {
                f.line(format!("{answer} = {};", wrapped(&holds)));
                outs.push((right.ty, computed.text.clone()));
                f.open();
            }
            left = (computed, right.ty);
        }
        let (left_read, computed) = self.next_link(&left, last, f)?;
        f.waiting.truncate(waiting);
        let holds = self.holds(
            *last_op,
            (&left_read, left.1),
            (&computed, last.ty),
            call(before.len()),
            f,
        );
        let Some(answer) = answer else {
            if !self.counted(last.ty) {
                return Ok(left_read.join(&computed, holds));
            }
            let holds = f.temp("bool", "holds", &wrapped(&holds), false);
            self.release(last.ty, &computed.text, f);
            return Ok(holds);
        };
        f.line(format!("{answer} = {};", wrapped(&holds)));
        self.release(last.ty, &computed.text, f);
        // The chain stops at a pair that does not hold, so the right value
        // of it is dropped on the way out too.
        while let Some((ty, right)) = outs.pop() {
            let inside = f.close();
            if self.counted(ty) {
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
        (left, ty): (&CExpr, Type),
        (right, right_type): (&CExpr, Type),
        call: Option<usize>,
        f: &mut Frame,
    ) -> String {
        let holds = self.pair_holds(op, (&left.text, ty), (&right.text, right_type), call, f);
        self.release(ty, &left.text, f);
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

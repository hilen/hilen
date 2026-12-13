//! Numbers. Each number is a part of its own size: an `R` an `F64`, an
//! `F32` an `F32`, and a whole number of up to 64 bits a number of the
//! machine of its bits. One of 128 bits is 2 parts of 64 bits, the low half
//! first. Math on a whole number of fewer bits runs on 64 bits, and the
//! result goes back to its own size after its range is checked.
//!
//! A sign of whole numbers checks its result. One that leaves the range of
//! the type stops the program with a message.

use cranelift::{
    codegen::ir::TrapCode,
    prelude::{FloatCC, InstBuilder, IntCC, Value, types},
};
use cranelift_module::FuncId;
use cranelift_object::ObjectModule;

use super::{
    Frame, Generator, float_code,
    heap::{Arg, Named, import},
    parts::ir,
    refused,
};
use crate::{
    ast::{BinaryOp, Comparison},
    error::Error,
    layout::Kind,
    number::{self, Whole, common},
    typed::{BitOp, Expr, Type},
};

/// The functions of the C runtime for numbers.
pub(super) struct NumberCalls {
    /// Stops the program with a message.
    fail: FuncId,
    /// Stops the program with a text of Math as its message.
    fail_text: FuncId,
    write_whole: FuncId,
    write_single: FuncId,
    /// The rest of a division of 2 reals.
    rest: FuncId,
    /// The power of 2 whole numbers of up to 64 bits.
    power: FuncId,
    /// A sign between 2 whole numbers of 128 bits.
    wide_sign: FuncId,
    wide_to_real: FuncId,
    real_to_wide: FuncId,
    /// Moves the bits of a whole number of 128 bits up or down.
    wide_shift: FuncId,
    pub(super) mix_bits: FuncId,
    pub(super) same_bits: FuncId,
}

impl NumberCalls {
    pub(super) fn declare(module: &mut ObjectModule, named: &mut Named) -> Result<Self, Error> {
        use Arg::{Address as A, Real as R, Whole as W};
        let mut add = |symbol, params: &[Arg], results: &[Arg]| {
            import(module, named, symbol, params, results)
        };
        Ok(Self {
            fail: add("math_rt_fail", &[A], &[])?,
            fail_text: add("math_rt_fail_text", &[A], &[])?,
            write_whole: add("math_rt_write_whole", &[W, W, W], &[])?,
            write_single: add("math_rt_write_single", &[R], &[])?,
            rest: add("math_rt_rest", &[R, R], &[R])?,
            power: add("math_rt_power", &[W, W, W, W, A], &[W])?,
            wide_sign: add("math_rt_wide_sign", &[W, W, A, A, A, A], &[])?,
            wide_to_real: add("math_rt_wide_to_real", &[W, W, W], &[R])?,
            real_to_wide: add("math_rt_real_to_wide", &[R, W, A, A], &[])?,
            wide_shift: add("math_rt_wide_shift", &[W, W, A, W, A], &[])?,
            mix_bits: add("math_rt_mix_bits", &[W, W], &[W])?,
            same_bits: add("math_rt_same_bits", &[W, W], &[W])?,
        })
    }
}

/// The number the runtime knows a sign of 128 bit numbers by.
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

/// The message for a sign whose result left the range of its type.
fn left_range(op: BinaryOp, whole: Whole) -> String {
    format!(
        "the result of `{}` does not fit {}, which holds {} to {}",
        op.sign(),
        number::a(&whole.name()),
        whole.least(),
        whole.most()
    )
}

/// The message for a number that a change of type cannot keep.
fn no_room(whole: Whole) -> String {
    format!(
        "a number does not fit {}, which holds {} to {}",
        number::a(&whole.name()),
        whole.least(),
        whole.most()
    )
}

pub(super) fn int_code(op: Comparison, signed: bool) -> IntCC {
    match (op, signed) {
        (Comparison::Equal, _) => IntCC::Equal,
        (Comparison::NotEqual, _) => IntCC::NotEqual,
        (Comparison::Less, true) => IntCC::SignedLessThan,
        (Comparison::Less, false) => IntCC::UnsignedLessThan,
        (Comparison::LessEqual, true) => IntCC::SignedLessThanOrEqual,
        (Comparison::LessEqual, false) => IntCC::UnsignedLessThanOrEqual,
        (Comparison::Greater, true) => IntCC::SignedGreaterThan,
        (Comparison::Greater, false) => IntCC::UnsignedGreaterThan,
        (Comparison::GreaterEqual, true) => IntCC::SignedGreaterThanOrEqual,
        (Comparison::GreaterEqual, false) => IntCC::UnsignedGreaterThanOrEqual,
    }
}

/// A number of the machine with 1 in it when `signed` holds.
fn flag(signed: bool, frame: &mut Frame) -> Value {
    frame.builder.ins().iconst(types::I64, i64::from(signed))
}

impl Generator<'_> {
    /// A whole number of the type `whole`, of up to 64 bits, as 64 bits,
    /// with its sign or with zeros above its own bits.
    pub(super) fn wide64(value: Value, whole: Whole, frame: &mut Frame) -> Value {
        if whole.bits >= 64 {
            return value;
        }
        if whole.signed {
            frame.builder.ins().sextend(types::I64, value)
        } else {
            frame.builder.ins().uextend(types::I64, value)
        }
    }

    /// 64 bits as a whole number of the type `whole`, cut to its bits.
    fn narrowed(value: Value, whole: Whole, frame: &mut Frame) -> Value {
        if whole.bits >= 64 {
            return value;
        }
        frame.builder.ins().ireduce(int_kind(whole.bits), value)
    }

    /// The parts of a written whole number of the type `ty`. `bits` is the
    /// number in 128 bits.
    pub(super) fn whole_value(bits: u128, ty: Type, frame: &mut Frame) -> Vec<Value> {
        let half = |half: u128| (half & u128::from(u64::MAX)) as u64;
        match ty {
            Type::Whole(whole) if whole.wide() => vec![
                frame
                    .builder
                    .ins()
                    .iconst(types::I64, half(bits).cast_signed()),
                frame
                    .builder
                    .ins()
                    .iconst(types::I64, half(bits >> 64).cast_signed()),
            ],
            Type::Whole(whole) => {
                let mask = if whole.bits >= 64 {
                    u64::MAX
                } else {
                    (1_u64 << whole.bits) - 1
                };
                let value = (half(bits) & mask).cast_signed();
                vec![frame.builder.ins().iconst(int_kind(whole.bits), value)]
            }
            _ => Vec::new(),
        }
    }

    /// The parts of a written number of the type `ty`: a real, a `Bool` as
    /// 1 or 0, or an address that is 0.
    pub(super) fn real_value(&self, number: f64, ty: Type, frame: &mut Frame) -> Vec<Value> {
        self.kinds(ty)
            .into_iter()
            .map(|kind| match kind {
                Kind::F64 => frame.builder.ins().f64const(number),
                Kind::F32 => frame.builder.ins().f32const(number as f32),
                _ => frame.builder.ins().iconst(ir(kind), number as i64),
            })
            .collect()
    }

    /// Stops the program with a message when the flag holds.
    pub(super) fn fail_if(
        &mut self,
        holds: Value,
        message: &str,
        frame: &mut Frame,
    ) -> Result<(), Error> {
        let fail = frame.builder.create_block();
        let fine = frame.builder.create_block();
        frame.builder.ins().brif(holds, fail, &[], fine, &[]);
        frame.builder.switch_to_block(fail);
        frame.builder.seal_block(fail);
        frame.builder.set_cold_block(fail);
        let address = self.data_address(message, frame)?;
        self.call(self.number.fail, &[address], frame);
        // The runtime ends the program, so nothing runs behind the call.
        frame.builder.ins().trap(TrapCode::unwrap_user(1));
        frame.builder.switch_to_block(fine);
        frame.builder.seal_block(fine);
        Ok(())
    }

    /// Ends the program with the letters of the text `reason`.
    pub(super) fn fail_with(&mut self, reason: Value, frame: &mut Frame) {
        self.call(self.number.fail_text, &[reason], frame);
        // The runtime ends the program, so nothing runs behind the call.
        frame.builder.ins().trap(TrapCode::unwrap_user(1));
    }

    /// A sign between 2 numbers of the type `ty`.
    pub(super) fn arithmetic(
        &mut self,
        op: BinaryOp,
        ty: Type,
        left: &[Value],
        right: &[Value],
        frame: &mut Frame,
    ) -> Result<Vec<Value>, Error> {
        let (Some(&first), Some(&second)) = (left.first(), right.first()) else {
            return Err(refused());
        };
        match ty {
            Type::Real => Ok(vec![self.real_sign(op, first, second, frame)]),
            Type::Float32 => {
                let result = match op {
                    // C has these for 64 bits, so they run there.
                    BinaryOp::Remainder | BinaryOp::Power => {
                        let first = frame.builder.ins().fpromote(types::F64, first);
                        let second = frame.builder.ins().fpromote(types::F64, second);
                        let real = self.real_sign(op, first, second, frame);
                        frame.builder.ins().fdemote(types::F32, real)
                    }
                    _ => self.real_sign(op, first, second, frame),
                };
                Ok(vec![result])
            }
            Type::Whole(whole) if whole.wide() => self.wide_sign(op, whole, left, right, frame),
            Type::Whole(whole) => {
                let first = Self::wide64(first, whole, frame);
                let second = Self::wide64(second, whole, frame);
                let result = self.whole_sign(op, whole, first, second, frame)?;
                Ok(vec![Self::narrowed(result, whole, frame)])
            }
            _ => Err(refused()),
        }
    }

    fn real_sign(&mut self, op: BinaryOp, left: Value, right: Value, frame: &mut Frame) -> Value {
        match op {
            BinaryOp::Add => frame.builder.ins().fadd(left, right),
            BinaryOp::Subtract => frame.builder.ins().fsub(left, right),
            BinaryOp::Multiply => frame.builder.ins().fmul(left, right),
            BinaryOp::Divide => frame.builder.ins().fdiv(left, right),
            BinaryOp::Remainder => self.call(self.number.rest, &[left, right], frame)[0],
            BinaryOp::Power => self.call(self.pow, &[left, right], frame)[0],
        }
    }

    /// A sign between 2 whole numbers of up to 64 bits, each as 64 bits.
    /// Gives the result as 64 bits.
    fn whole_sign(
        &mut self,
        op: BinaryOp,
        whole: Whole,
        left: Value,
        right: Value,
        frame: &mut Frame,
    ) -> Result<Value, Error> {
        let message = left_range(op, whole);
        let least = i64::try_from(whole.least()).unwrap_or(i64::MIN);
        let result = match op {
            BinaryOp::Add | BinaryOp::Subtract | BinaryOp::Multiply if whole.bits == 64 => {
                let ins = frame.builder.ins();
                let (result, over) = match (op, whole.signed) {
                    (BinaryOp::Add, true) => ins.sadd_overflow(left, right),
                    (BinaryOp::Add, false) => ins.uadd_overflow(left, right),
                    (BinaryOp::Subtract, true) => ins.ssub_overflow(left, right),
                    (BinaryOp::Subtract, false) => ins.usub_overflow(left, right),
                    (_, true) => ins.smul_overflow(left, right),
                    (_, false) => ins.umul_overflow(left, right),
                };
                self.fail_if(over, &message, frame)?;
                result
            }
            BinaryOp::Add | BinaryOp::Subtract | BinaryOp::Multiply => {
                // 2 numbers of up to 32 bits give a result that 64 bits
                // hold, so only its range is checked.
                let ins = frame.builder.ins();
                let result = match op {
                    BinaryOp::Add => ins.iadd(left, right),
                    BinaryOp::Subtract => ins.isub(left, right),
                    _ => ins.imul(left, right),
                };
                self.in_range(result, whole, whole.signed, &message, frame)?;
                result
            }
            BinaryOp::Divide | BinaryOp::Remainder => {
                let zero = frame.builder.ins().icmp_imm_s(IntCC::Equal, right, 0);
                self.fail_if(zero, "division by 0", frame)?;
                if !whole.signed {
                    let ins = frame.builder.ins();
                    return Ok(if op == BinaryOp::Divide {
                        ins.udiv(left, right)
                    } else {
                        ins.urem(left, right)
                    });
                }
                let minus = frame.builder.ins().icmp_imm_s(IntCC::Equal, right, -1);
                if op == BinaryOp::Divide {
                    // The smallest number divided by -1 is 1 more than
                    // the biggest one.
                    let smallest = frame.builder.ins().icmp_imm_s(IntCC::Equal, left, least);
                    let both = frame.builder.ins().band(smallest, minus);
                    self.fail_if(both, &message, frame)?;
                    frame.builder.ins().sdiv(left, right)
                } else {
                    // The rest of a division by -1 is 0. The machine
                    // divides to find a rest, so it gets a 1 there.
                    let one = frame.builder.ins().iconst(types::I64, 1);
                    let by = frame.builder.ins().select(minus, one, right);
                    frame.builder.ins().srem(left, by)
                }
            }
            BinaryOp::Power => {
                let address = self.data_address(&message, frame)?;
                let signed = flag(whole.signed, frame);
                let bits = frame
                    .builder
                    .ins()
                    .iconst(types::I64, i64::from(whole.bits));
                let args = [left, right, signed, bits, address];
                self.call(self.number.power, &args, frame)[0]
            }
        };
        Ok(result)
    }

    /// Stops the program with a message when a whole number of 64 bits is
    /// outside the range of the type `whole`. `signed` says the 64 bits
    /// are a number with a sign.
    fn in_range(
        &mut self,
        value: Value,
        whole: Whole,
        signed: bool,
        message: &str,
        frame: &mut Frame,
    ) -> Result<(), Error> {
        // The ends of the type as far as 64 bits can tell them. An end
        // that 64 bits cannot pass needs no check.
        let most = i64::try_from(whole.most()).ok();
        let least = i64::try_from(whole.least()).unwrap_or(i64::MIN);
        let mut test = |code: IntCC, end: i64| {
            let ins = frame.builder.ins();
            if signed {
                ins.icmp_imm_s(code, value, end)
            } else {
                ins.icmp_imm_u(code, value, end)
            }
        };
        let outside = if signed {
            let low = (least > i64::MIN).then(|| test(IntCC::SignedLessThan, least));
            let high = most.map(|most| test(IntCC::SignedGreaterThan, most));
            match (low, high) {
                (Some(low), Some(high)) => Some(frame.builder.ins().bor(low, high)),
                (found, None) | (None, found) => found,
            }
        } else {
            most.map(|most| test(IntCC::UnsignedGreaterThan, most))
        };
        match outside {
            Some(outside) => self.fail_if(outside, message, frame),
            None => Ok(()),
        }
    }

    /// A sign between 2 whole numbers of 128 bits, which the runtime
    /// computes.
    fn wide_sign(
        &mut self,
        op: BinaryOp,
        whole: Whole,
        left: &[Value],
        right: &[Value],
        frame: &mut Frame,
    ) -> Result<Vec<Value>, Error> {
        let ty = Type::Whole(whole);
        let left = self.in_memory(ty, left, frame);
        let right = self.in_memory(ty, right, frame);
        let out = self.stack_room(ty, frame);
        let address = self.data_address(&left_range(op, whole), frame)?;
        let code = frame.builder.ins().iconst(types::I64, wide_code(op));
        let signed = flag(whole.signed, frame);
        let args = [code, signed, left, right, out, address];
        self.call(self.number.wide_sign, &args, frame);
        Ok(self.load(ty, out, frame))
    }

    /// A minus in front of a number of the type `ty`.
    pub(super) fn negated(
        &mut self,
        ty: Type,
        values: &[Value],
        frame: &mut Frame,
    ) -> Result<Vec<Value>, Error> {
        match (ty, values.first()) {
            (Type::Real | Type::Float32, Some(&real)) => Ok(vec![frame.builder.ins().fneg(real)]),
            (Type::Whole(_), _) => {
                let zero = Self::whole_value(0, ty, frame);
                self.arithmetic(BinaryOp::Subtract, ty, &zero, values, frame)
            }
            _ => Err(refused()),
        }
    }

    /// The number 1 of the type `ty`, the step of a counter.
    pub(super) fn one(&self, ty: Type, frame: &mut Frame) -> Vec<Value> {
        match ty {
            Type::Whole(_) => Self::whole_value(1, ty, frame),
            _ => self.real_value(1.0, ty, frame),
        }
    }

    /// Whether 2 numbers hold a sign of a comparison, as a flag of the
    /// machine. Each has its own type, and they are compared in the one
    /// that holds every value of both.
    pub(super) fn number_holds(
        &mut self,
        op: Comparison,
        (left, left_type): (&[Value], Type),
        (right, right_type): (&[Value], Type),
        frame: &mut Frame,
    ) -> Result<Value, Error> {
        let ty = common(left_type, right_type).ok_or_else(refused)?;
        let left = self.convert(left_type, ty, left, frame)?;
        let right = self.convert(right_type, ty, right, frame)?;
        let (Some(&first), Some(&second)) = (left.first(), right.first()) else {
            return Err(refused());
        };
        let Type::Whole(whole) = ty else {
            return Ok(frame.builder.ins().fcmp(float_code(op), first, second));
        };
        if !whole.wide() {
            let code = int_code(op, whole.signed);
            return Ok(frame.builder.ins().icmp(code, first, second));
        }
        let low = (first, second);
        let (Some(&first), Some(&second)) = (left.get(1), right.get(1)) else {
            return Err(refused());
        };
        let high = (first, second);
        let ins = |frame: &mut Frame, code: IntCC, pair: (Value, Value)| {
            frame.builder.ins().icmp(code, pair.0, pair.1)
        };
        let same_high = ins(frame, IntCC::Equal, high);
        let same_low = ins(frame, IntCC::Equal, low);
        let same = frame.builder.ins().band(same_high, same_low);
        Ok(match op {
            Comparison::Equal => same,
            Comparison::NotEqual => frame.builder.ins().bxor_imm_u(same, 1),
            _ => {
                // The high halves tell the order. When they are the same,
                // the low halves do, which have no sign.
                let strict = match op {
                    Comparison::Less | Comparison::LessEqual => Comparison::Less,
                    _ => Comparison::Greater,
                };
                let by_high = ins(frame, int_code(strict, whole.signed), high);
                let by_low = ins(frame, int_code(op, false), low);
                let lower = frame.builder.ins().band(same_high, by_low);
                frame.builder.ins().bor(by_high, lower)
            }
        })
    }

    /// The parts of a number of the type `from` as a number of the type
    /// `to`. A change that cannot keep the number stops the program.
    pub(super) fn convert(
        &mut self,
        from: Type,
        to: Type,
        values: &[Value],
        frame: &mut Frame,
    ) -> Result<Vec<Value>, Error> {
        let Some(&first) = values.first() else {
            return Err(refused());
        };
        match (from, to) {
            _ if from == to => Ok(values.to_vec()),
            (Type::Float32, Type::Real) => {
                Ok(vec![frame.builder.ins().fpromote(types::F64, first)])
            }
            (Type::Real, Type::Float32) => Ok(vec![frame.builder.ins().fdemote(types::F32, first)]),
            (Type::Whole(whole), Type::Real | Type::Float32) => {
                let real = self.whole_to_real(whole, values, frame)?;
                Ok(vec![if to == Type::Float32 {
                    frame.builder.ins().fdemote(types::F32, real)
                } else {
                    real
                }])
            }
            (Type::Real | Type::Float32, Type::Whole(whole)) => {
                let real = if from == Type::Float32 {
                    frame.builder.ins().fpromote(types::F64, first)
                } else {
                    first
                };
                self.real_to_whole(real, whole, frame)
            }
            (Type::Whole(old), Type::Whole(new)) => self.whole_to_whole(old, new, values, frame),
            _ => Err(refused()),
        }
    }

    /// A whole number as the nearest real.
    pub(super) fn whole_to_real(
        &mut self,
        whole: Whole,
        values: &[Value],
        frame: &mut Frame,
    ) -> Result<Value, Error> {
        let Some(&low) = values.first() else {
            return Err(refused());
        };
        if whole.wide() {
            let Some(&high) = values.get(1) else {
                return Err(refused());
            };
            let signed = flag(whole.signed, frame);
            return Ok(self.call(self.number.wide_to_real, &[low, high, signed], frame)[0]);
        }
        let low = Self::wide64(low, whole, frame);
        let ins = frame.builder.ins();
        Ok(if whole.signed {
            ins.fcvt_from_sint(types::F64, low)
        } else {
            ins.fcvt_from_uint(types::F64, low)
        })
    }

    /// A real as a whole number, with what stands behind its dot dropped.
    fn real_to_whole(
        &mut self,
        real: Value,
        whole: Whole,
        frame: &mut Frame,
    ) -> Result<Vec<Value>, Error> {
        let message = no_room(whole);
        if whole.wide() {
            let ty = Type::Whole(whole);
            let out = self.stack_room(ty, frame);
            let address = self.data_address(&message, frame)?;
            let signed = flag(whole.signed, frame);
            self.call(
                self.number.real_to_wide,
                &[real, signed, out, address],
                frame,
            );
            return Ok(self.load(ty, out, frame));
        }
        let cut = frame.builder.ins().trunc(real);
        // Both ends are powers of 2 or 0, which a real holds exactly. A
        // real that is no number fails both tests.
        let bottom = frame.builder.ins().f64const(whole.least() as f64);
        let top = frame.builder.ins().f64const(whole.most() as f64 + 1.0);
        let above = frame
            .builder
            .ins()
            .fcmp(FloatCC::GreaterThanOrEqual, cut, bottom);
        let below = frame.builder.ins().fcmp(FloatCC::LessThan, cut, top);
        let inside = frame.builder.ins().band(above, below);
        let outside = frame.builder.ins().bxor_imm_u(inside, 1);
        self.fail_if(outside, &message, frame)?;
        let ins = frame.builder.ins();
        let bits = if whole.signed {
            ins.fcvt_to_sint_sat(types::I64, cut)
        } else {
            ins.fcvt_to_uint_sat(types::I64, cut)
        };
        Ok(vec![Self::narrowed(bits, whole, frame)])
    }

    /// A whole number of the type `old` as one of the type `new`.
    fn whole_to_whole(
        &mut self,
        old: Whole,
        new: Whole,
        values: &[Value],
        frame: &mut Frame,
    ) -> Result<Vec<Value>, Error> {
        let Some(&first) = values.first() else {
            return Err(refused());
        };
        let message = no_room(new);
        let below_zero = |value: Value, frame: &mut Frame| {
            frame
                .builder
                .ins()
                .icmp_imm_s(IntCC::SignedLessThan, value, 0)
        };
        match (old.wide(), new.wide()) {
            (false, false) => {
                let low = Self::wide64(first, old, frame);
                if !number::fits(Type::Whole(old), Type::Whole(new)) {
                    self.in_range(low, new, old.signed, &message, frame)?;
                }
                Ok(vec![Self::narrowed(low, new, frame)])
            }
            (false, true) => {
                let low = Self::wide64(first, old, frame);
                // The high half is the sign of the number, as far as it
                // has one.
                let high = if old.signed {
                    if !new.signed {
                        let negative = below_zero(low, frame);
                        self.fail_if(negative, &message, frame)?;
                    }
                    frame.builder.ins().sshr_imm_u(low, 63)
                } else {
                    frame.builder.ins().iconst(types::I64, 0)
                };
                Ok(vec![low, high])
            }
            (true, false) => {
                let Some(&high) = values.get(1) else {
                    return Err(refused());
                };
                // With a sign on both sides the high half has to be the
                // sign of the low one. Else it has to be 0, and the low
                // half is a number with no sign.
                let both_signed = old.signed && new.signed;
                let wanted = if both_signed {
                    frame.builder.ins().sshr_imm_u(first, 63)
                } else {
                    frame.builder.ins().iconst(types::I64, 0)
                };
                let lost = frame.builder.ins().icmp(IntCC::NotEqual, high, wanted);
                self.fail_if(lost, &message, frame)?;
                self.in_range(first, new, both_signed, &message, frame)?;
                Ok(vec![Self::narrowed(first, new, frame)])
            }
            (true, true) => {
                if old.signed != new.signed {
                    let Some(&high) = values.get(1) else {
                        return Err(refused());
                    };
                    // A number with its top bit set is below 0 with a
                    // sign and too big for one without.
                    let top = below_zero(high, frame);
                    self.fail_if(top, &message, frame)?;
                }
                Ok(values.to_vec())
            }
        }
    }

    /// A bit operation of 2 whole numbers. The left one is of the type
    /// `ty`. The right one is of that type too, or for a shift a count of
    /// bits of its own type.
    pub(super) fn bit_sign(
        &mut self,
        op: BitOp,
        ty: Type,
        left: &[Value],
        (right, right_type): (&[Value], Type),
        frame: &mut Frame,
    ) -> Result<Vec<Value>, Error> {
        let (Type::Whole(whole), Type::Whole(count)) = (ty, right_type) else {
            return Err(refused());
        };
        let up = match op {
            BitOp::ShiftLeft => true,
            BitOp::ShiftRight => false,
            BitOp::And | BitOp::Or | BitOp::Xor => {
                let mut made = Vec::with_capacity(left.len());
                for (first, second) in left.iter().zip(right) {
                    let ins = frame.builder.ins();
                    made.push(match op {
                        BitOp::And => ins.band(*first, *second),
                        BitOp::Or => ins.bor(*first, *second),
                        _ => ins.bxor(*first, *second),
                    });
                }
                return Ok(made);
            }
        };
        let (Some(&moved), Some(&by)) = (left.first(), right.first()) else {
            return Err(refused());
        };
        // A count below 0 is a big one when it is read with no sign.
        let by = Self::wide64(by, count, frame);
        let message = format!(
            "a shift moves {} by 0 to {} bits",
            number::a(&whole.name()),
            whole.bits - 1
        );
        // A count of 128 bits has an empty high half, and no count is
        // as big as the number has bits.
        if count.wide()
            && let Some(&high) = right.get(1)
        {
            let filled = frame.builder.ins().icmp_imm_s(IntCC::NotEqual, high, 0);
            self.fail_if(filled, &message, frame)?;
        }
        let far = frame.builder.ins().icmp_imm_u(
            IntCC::UnsignedGreaterThanOrEqual,
            by,
            i64::from(whole.bits),
        );
        self.fail_if(far, &message, frame)?;
        if whole.wide() {
            let ty = Type::Whole(whole);
            let value = self.in_memory(ty, left, frame);
            let out = self.stack_room(ty, frame);
            let args = [flag(up, frame), flag(whole.signed, frame), value, by, out];
            self.call(self.number.wide_shift, &args, frame);
            return Ok(self.load(ty, out, frame));
        }
        let moved = Self::wide64(moved, whole, frame);
        let ins = frame.builder.ins();
        let bits = match (up, whole.signed) {
            (true, _) => ins.ishl(moved, by),
            (false, true) => ins.sshr(moved, by),
            (false, false) => ins.ushr(moved, by),
        };
        Ok(vec![Self::narrowed(bits, whole, frame)])
    }

    /// A whole number of the type `ty` with each of its bits turned
    /// around.
    pub(super) fn flipped(
        ty: Type,
        values: &[Value],
        frame: &mut Frame,
    ) -> Result<Vec<Value>, Error> {
        if !matches!(ty, Type::Whole(_)) {
            return Err(refused());
        }
        Ok(values
            .iter()
            .map(|value| frame.builder.ins().bnot(*value))
            .collect())
    }

    /// The index of an element of an array, or a place in a text, as the
    /// whole number of 64 bits the runtime takes. A real has to be a whole
    /// number, which the runtime checks.
    pub(super) fn index(&mut self, expr: &Expr, frame: &mut Frame) -> Result<Value, Error> {
        let values = self.value(expr, frame)?;
        let Some(&first) = values.first() else {
            return Err(refused());
        };
        match expr.ty {
            Type::Whole(whole) if whole.wide() => {
                let parts = self.whole_to_whole(whole, Whole::Z, &values, frame)?;
                parts.first().copied().ok_or_else(refused)
            }
            Type::Whole(whole) => Ok(Self::wide64(first, whole, frame)),
            Type::Float32 => {
                let real = frame.builder.ins().fpromote(types::F64, first);
                Ok(self.call(self.heap.real_index, &[real], frame)[0])
            }
            _ => Ok(self.call(self.heap.real_index, &[first], frame)[0]),
        }
    }

    /// Writes a number of the type `ty`, which is the next parts of `parts`.
    pub(super) fn write_number(
        &mut self,
        ty: Type,
        parts: &mut impl Iterator<Item = Value>,
        frame: &mut Frame,
    ) {
        let Some(first) = parts.next() else {
            return;
        };
        match ty {
            Type::Float32 => {
                let real = frame.builder.ins().fpromote(types::F64, first);
                self.call(self.number.write_single, &[real], frame);
            }
            Type::Whole(whole) => {
                let low = Self::wide64(first, whole, frame);
                // A number of fewer bits has its sign as its high half.
                let second = if whole.wide() { parts.next() } else { None };
                let high = match second {
                    Some(high) => high,
                    None if whole.signed => frame.builder.ins().sshr_imm_u(low, 63),
                    None => frame.builder.ins().iconst(types::I64, 0),
                };
                let signed = flag(whole.signed, frame);
                self.call(self.number.write_whole, &[low, high, signed], frame);
            }
            _ => {
                self.call(self.write_real, &[first], frame);
            }
        }
    }
}

/// The type of the machine of a whole number of these bits, up to 64.
fn int_kind(bits: u8) -> types::Type {
    match bits {
        8 => types::I8,
        16 => types::I16,
        32 => types::I32,
        _ => types::I64,
    }
}

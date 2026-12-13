//! The code that picks what runs: an `if`, a value that is `true` or
//! `false`, and the 2 loops.

use cranelift::prelude::{Block as Label, InstBuilder, IntCC, Value, types};

use super::{Frame, Generator, heap::HEADER, refused, text::letters_of};
use crate::{
    ast::{BinaryOp, Comparison, Logic},
    error::Error,
    typed::{Block, Expr, ExprKind, Place, Type},
};

/// The 2 places the code of a loop can jump to.
#[derive(Clone, Copy)]
pub(super) struct Loop {
    /// Where `continue` goes: the test of a `while`, the step of a `for`.
    next: Label,
    /// Where `break` goes, right behind the loop.
    exit: Label,
}

impl Generator<'_> {
    /// A `Bool` as a flag of the machine, 1 when it holds, for a branch to
    /// ask.
    pub(super) fn truth(&mut self, expr: &Expr, frame: &mut Frame) -> Result<Value, Error> {
        match &expr.kind {
            ExprKind::Compare { first, links } => self.compare(first, links, frame),
            ExprKind::Not(inner) => {
                let inner = self.truth(inner, frame)?;
                Ok(frame.builder.ins().bxor_imm_u(inner, 1))
            }
            ExprKind::Logic { op, left, right } => {
                let left = self.truth(left, frame)?;
                let answer = frame.builder.declare_var(types::I8);
                frame.builder.def_var(answer, left);
                let rest = frame.builder.create_block();
                let after = frame.builder.create_block();
                // `and` stops at false, `or` stops at true. The checker
                // makes a comparison of an `xor` of 2 `Bool` values.
                match op {
                    Logic::And => frame.builder.ins().brif(left, rest, &[], after, &[]),
                    Logic::Or => frame.builder.ins().brif(left, after, &[], rest, &[]),
                    Logic::Xor => return Err(refused()),
                };
                frame.builder.switch_to_block(rest);
                frame.builder.seal_block(rest);
                let right = self.truth(right, frame)?;
                frame.builder.def_var(answer, right);
                frame.builder.ins().jump(after, &[]);
                frame.builder.switch_to_block(after);
                frame.builder.seal_block(after);
                Ok(frame.builder.use_var(answer))
            }
            // A `Bool` that a local, a field or a call holds is 1 or 0.
            _ => self.real(expr, frame),
        }
    }

    /// A chain of comparisons. Each value is computed once, and the chain
    /// stops at the first pair that does not hold. A text is a copy of its
    /// own here, dropped once it is compared.
    fn compare(
        &mut self,
        first: &Expr,
        links: &[(Comparison, Expr)],
        frame: &mut Frame,
    ) -> Result<Value, Error> {
        // A text and a text in quotes need no text made for the quotes.
        if let [(op, right)] = links
            && op.equality()
            && first.ty == Type::Text
        {
            let differ = *op == Comparison::NotEqual;
            match (letters_of(first), letters_of(right)) {
                (None, Some(letters)) => return self.text_is(first, letters, differ, frame),
                (Some(letters), None) => return self.text_is(right, letters, differ, frame),
                _ => {}
            }
        }
        let mut left = (self.value(first, frame)?, first.ty);
        let waiting = frame.waiting.len();
        self.wait(left.1, &left.0, frame);
        let Some(((last_op, last), before)) = links.split_last() else {
            return Err(refused());
        };
        let stop = if before.is_empty() {
            None
        } else {
            let answer = frame.builder.declare_var(types::I8);
            Some((answer, frame.builder.create_block()))
        };
        for (op, right) in before {
            let right = (self.value(right, frame)?, right.ty);
            frame.waiting.truncate(waiting);
            self.wait(right.1, &right.0, frame);
            let holds = self.holds(*op, left, (&right.0, right.1), frame)?;
            if let Some((answer, after)) = stop {
                frame.builder.def_var(answer, holds);
                let next = frame.builder.create_block();
                if self.counted(right.1) {
                    // The chain stops here, so the right value is dropped
                    // on the way out too.
                    let out = frame.builder.create_block();
                    frame.builder.ins().brif(holds, next, &[], out, &[]);
                    frame.builder.switch_to_block(out);
                    frame.builder.seal_block(out);
                    self.release(right.1, &right.0, frame);
                    frame.builder.ins().jump(after, &[]);
                } else {
                    frame.builder.ins().brif(holds, next, &[], after, &[]);
                }
                frame.builder.switch_to_block(next);
                frame.builder.seal_block(next);
            }
            left = right;
        }
        let right = (self.value(last, frame)?, last.ty);
        frame.waiting.truncate(waiting);
        let holds = self.holds(*last_op, left, (&right.0, right.1), frame)?;
        self.release(right.1, &right.0, frame);
        let Some((answer, after)) = stop else {
            return Ok(holds);
        };
        frame.builder.def_var(answer, holds);
        frame.builder.ins().jump(after, &[]);
        frame.builder.switch_to_block(after);
        frame.builder.seal_block(after);
        Ok(frame.builder.use_var(answer))
    }

    /// Whether 2 neighbors of a chain hold the sign, as a flag of the
    /// machine. The left one is not needed after it, a text is dropped.
    fn holds(
        &mut self,
        op: Comparison,
        (left, ty): (Vec<Value>, Type),
        (right, right_type): (&[Value], Type),
        frame: &mut Frame,
    ) -> Result<Value, Error> {
        if ty.is_number() {
            return self.number_holds(op, (&left, ty), (right, right_type), frame);
        }
        let (Some(&first), Some(&second)) = (left.first(), right.first()) else {
            return Err(refused());
        };
        if ty != Type::Text {
            return Ok(frame.builder.ins().icmp(int_order(op), first, second));
        }
        let holds = self.texts_hold(op, first, second, frame);
        self.release(ty, &left, frame);
        Ok(holds)
    }

    /// The `Bool` that a comparison, `not`, `and` or `or` gives: 1 or 0.
    pub(super) fn boolean(&mut self, expr: &Expr, frame: &mut Frame) -> Result<Vec<Value>, Error> {
        Ok(vec![self.truth(expr, frame)?])
    }

    /// An `if`, which gives a value of the type `ty`.
    pub(super) fn branch(
        &mut self,
        condition: &Expr,
        then: &Block,
        otherwise: &Block,
        ty: Type,
        frame: &mut Frame,
    ) -> Result<Vec<Value>, Error> {
        let holds = self.truth(condition, frame)?;
        // Each block leaves its value in these, and the code after the
        // `if` reads it from them.
        let result = self.variables(ty, frame);
        let first = frame.builder.create_block();
        let second = frame.builder.create_block();
        let after = frame.builder.create_block();
        frame.builder.ins().brif(holds, first, &[], second, &[]);
        for (start, block) in [(first, then), (second, otherwise)] {
            frame.builder.switch_to_block(start);
            frame.builder.seal_block(start);
            let mut values = self.block(block, frame)?;
            // A block that leaves its function or its loop gives no
            // value, and the code behind it never runs.
            if values.len() < result.len() {
                values = self.zeros(ty, frame);
            }
            frame.write(&result, &values);
            frame.builder.ins().jump(after, &[]);
        }
        frame.builder.switch_to_block(after);
        frame.builder.seal_block(after);
        Ok(frame.read(&result))
    }

    /// A `while`. The test runs in front of each step.
    pub(super) fn repeat(
        &mut self,
        condition: &Expr,
        body: &Block,
        frame: &mut Frame,
    ) -> Result<(), Error> {
        let test = frame.builder.create_block();
        let inside = frame.builder.create_block();
        let exit = frame.builder.create_block();
        frame.builder.ins().jump(test, &[]);
        frame.builder.switch_to_block(test);
        let holds = self.truth(condition, frame)?;
        frame.builder.ins().brif(holds, inside, &[], exit, &[]);
        frame.builder.switch_to_block(inside);
        frame.builder.seal_block(inside);
        self.looped(body, Loop { next: test, exit }, frame)?;
        frame.builder.ins().jump(test, &[]);
        // Only now every jump back to the test is known.
        frame.builder.seal_block(test);
        frame.builder.switch_to_block(exit);
        frame.builder.seal_block(exit);
        Ok(())
    }

    /// A loop the checker wrote out, 1 body for each element. `continue`
    /// goes to the next body and `break` behind the last one.
    pub(super) fn unrolled(&mut self, bodies: &[Block], frame: &mut Frame) -> Result<(), Error> {
        let exit = frame.builder.create_block();
        for body in bodies {
            let next = frame.builder.create_block();
            self.looped(body, Loop { next, exit }, frame)?;
            frame.builder.ins().jump(next, &[]);
            frame.builder.switch_to_block(next);
            frame.builder.seal_block(next);
        }
        frame.builder.ins().jump(exit, &[]);
        frame.builder.switch_to_block(exit);
        frame.builder.seal_block(exit);
        Ok(())
    }

    /// A `for`. The counter is the local `counter`, and `to` is computed
    /// once, in front of the first step.
    pub(super) fn count(
        &mut self,
        counter: usize,
        (from, to): (&Expr, &Expr),
        body: &Block,
        frame: &mut Frame,
    ) -> Result<(), Error> {
        // Both ends are of the type of the counter.
        let ty = from.ty;
        let from = self.value(from, frame)?;
        let to = self.value(to, frame)?;
        let variables = frame.locals[counter].clone();
        frame.write(&variables, &from);
        let test = frame.builder.create_block();
        let inside = frame.builder.create_block();
        let step = frame.builder.create_block();
        let more = frame.builder.create_block();
        let exit = frame.builder.create_block();
        frame.builder.ins().jump(test, &[]);
        frame.builder.switch_to_block(test);
        let at = frame.read(&variables);
        let holds = self.number_holds(Comparison::LessEqual, (&at, ty), (&to, ty), frame)?;
        frame.builder.ins().brif(holds, inside, &[], exit, &[]);
        frame.builder.switch_to_block(inside);
        frame.builder.seal_block(inside);
        self.looped(body, Loop { next: step, exit }, frame)?;
        frame.builder.ins().jump(step, &[]);
        frame.builder.switch_to_block(step);
        frame.builder.seal_block(step);
        // The step at the end is the last one. A step more could leave
        // the type of the counter, like the one behind 255 of a `U8`.
        let at = frame.read(&variables);
        let last = self.number_holds(Comparison::Equal, (&at, ty), (&to, ty), frame)?;
        frame.builder.ins().brif(last, exit, &[], more, &[]);
        frame.builder.switch_to_block(more);
        frame.builder.seal_block(more);
        let one = self.one(ty, frame);
        let next = self.arithmetic(BinaryOp::Add, ty, &at, &one, frame)?;
        frame.write(&variables, &next);
        frame.builder.ins().jump(test, &[]);
        frame.builder.seal_block(test);
        frame.builder.switch_to_block(exit);
        frame.builder.seal_block(exit);
        Ok(())
    }

    /// A `for .. in`. The array is computed once, and the local `element`
    /// gets a copy of each of its elements in turn.
    pub(super) fn each(
        &mut self,
        element: usize,
        list: &Expr,
        body: &Block,
        frame: &mut Frame,
    ) -> Result<(), Error> {
        let Type::Array(at) = list.ty else {
            return Err(refused());
        };
        let element_type = self.program.arrays[at];
        let width = self.bytes(element_type);
        let (values, owned) = self.operand(list, frame)?;
        let Some(&pointer) = values.first() else {
            return Err(refused());
        };
        // An array in a heap keeps the heap from a change while the loop
        // walks it.
        let holding = if Self::through_heap(list) {
            self.held_block(list, frame)?
        } else {
            None
        };
        if let Some(block) = holding {
            self.busy(block, 1, frame);
            frame.holds.push(block);
        }
        let count = self.call(self.heap.count, &[pointer], frame)[0];
        let index = frame.builder.declare_var(types::I64);
        let zero = frame.builder.ins().iconst(types::I64, 0);
        frame.builder.def_var(index, zero);
        let test = frame.builder.create_block();
        let inside = frame.builder.create_block();
        let step = frame.builder.create_block();
        let exit = frame.builder.create_block();
        frame.builder.ins().jump(test, &[]);
        frame.builder.switch_to_block(test);
        let at = frame.builder.use_var(index);
        let holds = frame.builder.ins().icmp(IntCC::SignedLessThan, at, count);
        frame.builder.ins().brif(holds, inside, &[], exit, &[]);
        frame.builder.switch_to_block(inside);
        frame.builder.seal_block(inside);
        let start = frame.builder.ins().imul_imm_s(at, width);
        let start = frame.builder.ins().iadd_imm_s(start, HEADER);
        let address = frame.builder.ins().iadd(pointer, start);
        let item = self.load(element_type, address, frame);
        // A heap stays in its array, and the element is a `Weak` to it.
        let held = match element_type {
            Type::Heap(at) => Type::Weak(at),
            other => other,
        };
        let place = Place {
            local: element,
            reals: 0..item.len(),
            hops: Vec::new(),
            ty: held,
        };
        self.set(&place, &item, frame)?;
        // An array of its own waits while the body runs, which can leave
        // the function.
        let waiting = frame.waiting.len();
        if owned {
            self.wait(list.ty, &values, frame);
        }
        self.looped(body, Loop { next: step, exit }, frame)?;
        frame.waiting.truncate(waiting);
        frame.builder.ins().jump(step, &[]);
        frame.builder.switch_to_block(step);
        frame.builder.seal_block(step);
        let at = frame.builder.use_var(index);
        let next = frame.builder.ins().iadd_imm_s(at, 1);
        frame.builder.def_var(index, next);
        frame.builder.ins().jump(test, &[]);
        frame.builder.seal_block(test);
        frame.builder.switch_to_block(exit);
        frame.builder.seal_block(exit);
        if let Some(block) = holding {
            frame.holds.pop();
            self.busy(block, -1, frame);
        }
        self.done_with(list.ty, &values, owned, frame);
        Ok(())
    }

    fn looped(&mut self, body: &Block, around: Loop, frame: &mut Frame) -> Result<(), Error> {
        frame.loops.push(around);
        self.block(body, frame)?;
        frame.loops.pop();
        Ok(())
    }

    /// `break`, which jumps behind the innermost loop, or with `exit`
    /// false `continue`, which jumps to its next step.
    pub(super) fn leave(&mut self, exit: bool, frame: &mut Frame) -> Result<(), Error> {
        let Some(around) = frame.loops.last().copied() else {
            return Err(refused());
        };
        let target = if exit { around.exit } else { around.next };
        frame.builder.ins().jump(target, &[]);
        // The code behind the jump never runs. It goes into a block that
        // no jump leads to, which the compiler drops.
        let dead = frame.builder.create_block();
        frame.builder.switch_to_block(dead);
        frame.builder.seal_block(dead);
        Ok(())
    }
}

/// The code of a comparison of 2 numbers of the machine with no sign, like
/// 2 `Bool` values.
pub(super) fn int_order(op: Comparison) -> IntCC {
    match op {
        Comparison::Equal => IntCC::Equal,
        Comparison::NotEqual => IntCC::NotEqual,
        Comparison::Less => IntCC::UnsignedLessThan,
        Comparison::LessEqual => IntCC::UnsignedLessThanOrEqual,
        Comparison::Greater => IntCC::UnsignedGreaterThan,
        Comparison::GreaterEqual => IntCC::UnsignedGreaterThanOrEqual,
    }
}

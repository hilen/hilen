//! Heaps and `Weak` values. A heap is the address of a block of the C
//! runtime, `math_rt_heap`: a header of 16 bytes, then the value. Each use
//! reads the value where it is in the block, so no use copies the heap.

use cranelift::{
    codegen::ir::{MemFlagsData, TrapCode},
    prelude::{InstBuilder, IntCC, Value, types},
};
use cranelift_module::FuncId;
use cranelift_object::ObjectModule;

use super::{
    Frame, Generator,
    heap::{Arg, Named, import},
    parts::zero,
    refused,
};
use crate::{
    error::Error,
    typed::{Expr, ExprKind, Type, heap::HeapOp},
};

/// Where the fields of a block are, in bytes from its start, as
/// `math_rt_heap` has them.
const LIVE: i32 = 8;
const MOVED: i32 = 9;
const BUSY: i32 = 10;
/// Where the value starts.
const VALUE: i64 = 16;

/// How a use reaches a block, which says what it checks first.
#[derive(Clone, Copy)]
pub(super) enum Way<'m> {
    /// Through the owner, which always has its block.
    Owner,
    /// Through a `Weak`, which can be empty, and whose value can be gone.
    Weak,
    /// Through the `!` of an optional heap with this message, whose `None`
    /// has no block.
    Unwrapped(&'m str),
}

/// The functions of the runtime for heaps.
pub(super) struct BlockCalls {
    new: FuncId,
    pub(super) drop: FuncId,
    pub(super) weak_retain: FuncId,
    pub(super) weak_release: FuncId,
    alive: FuncId,
    stop: FuncId,
    pub(super) copied: FuncId,
}

impl BlockCalls {
    pub(super) fn declare(module: &mut ObjectModule, named: &mut Named) -> Result<Self, Error> {
        use Arg::{Address as A, Whole as W};
        let mut add = |symbol, params: &[Arg], results: &[Arg]| {
            import(module, named, symbol, params, results)
        };
        Ok(Self {
            new: add("math_rt_heap_new", &[W], &[A])?,
            drop: add("math_rt_heap_drop", &[A, A], &[])?,
            weak_retain: add("math_rt_weak_retain", &[A], &[])?,
            weak_release: add("math_rt_weak_release", &[A], &[])?,
            alive: add("math_rt_weak_alive", &[A], &[W])?,
            stop: add("math_rt_heap_stop", &[A, A], &[])?,
            copied: add("math_rt_heap_copied", &[], &[])?,
        })
    }
}

impl Generator<'_> {
    /// The parts of a value of a heap operation of the type `ty`.
    pub(super) fn heap_op(
        &mut self,
        op: &HeapOp,
        expr: &Expr,
        frame: &mut Frame,
    ) -> Result<Vec<Value>, Error> {
        match op {
            HeapOp::New(inner) => {
                let values = self.value(inner, frame)?;
                let bytes = frame.builder.ins().iconst(types::I64, self.bytes(inner.ty));
                let block = self.call(self.blocks.new, &[bytes], frame)[0];
                let start = frame.builder.ins().iadd_imm_s(block, VALUE);
                self.store(inner.ty, start, &values, frame);
                Ok(vec![block])
            }
            HeapOp::Weak(inner) => {
                let (values, owned) = self.operand(inner, frame)?;
                let Some(&block) = values.first() else {
                    return Err(refused());
                };
                self.call(self.blocks.weak_retain, &[block], frame);
                self.done_with(inner.ty, &values, owned, frame);
                Ok(vec![block])
            }
            HeapOp::Move { local, reals } => {
                let local_type = frame
                    .exit
                    .as_ref()
                    .map(|exit| exit.locals[*local])
                    .ok_or_else(refused)?;
                let variables = frame.locals[*local][reals.clone()].to_vec();
                let values = frame.read(&variables);
                let zeros: Vec<Value> = self.kinds(local_type)[reals.clone()]
                    .iter()
                    .map(|kind| zero(*kind, frame))
                    .collect();
                frame.write(&variables, &zeros);
                Ok(values)
            }
            HeapOp::Get(base) => {
                let (held, owned) = self.operand(base, frame)?;
                let Some(&block) = held.first() else {
                    return Err(refused());
                };
                let Type::Weak(at) = base.ty else {
                    return Err(refused());
                };
                let inner = self.program.heaps[at];
                let values = self.weak_get(block, inner, expr.ty, frame)?;
                self.retain(expr.ty, &values, frame);
                self.done_with(base.ty, &held, owned, frame);
                Ok(values)
            }
            HeapOp::Deref { base, weak } => {
                if let Some(values) = self.borrowed(expr, frame)? {
                    self.retain(expr.ty, &values, frame);
                    return Ok(values);
                }
                // The heap is made right here and dropped after the read.
                let held = self.value(base, frame)?;
                let Some(&block) = held.first() else {
                    return Err(refused());
                };
                let way = if *weak { Way::Weak } else { Way::Owner };
                let address = self.block_value(block, way, false, expr.ty, frame)?;
                let values = self.load(expr.ty, address, frame);
                self.retain(expr.ty, &values, frame);
                self.release(base.ty, &held, frame);
                Ok(values)
            }
        }
    }

    /// The address of the value in the block `block`, after the
    /// checks a use needs: a `Weak` stops the program when it is empty or
    /// its value is gone, the `!` of an optional heap when it is `None`,
    /// any use when a changing method holds the value, and a change when
    /// other code works inside the value. `ty` is the type of the value,
    /// which the message names.
    pub(super) fn block_value(
        &mut self,
        block: Value,
        way: Way,
        change: bool,
        ty: Type,
        frame: &mut Frame,
    ) -> Result<Value, Error> {
        if let Way::Unwrapped(message) = way {
            let empty = frame.builder.ins().icmp_imm_s(IntCC::Equal, block, 0);
            let none = frame.builder.create_block();
            let some = frame.builder.create_block();
            frame.builder.ins().brif(empty, none, &[], some, &[]);
            frame.builder.switch_to_block(none);
            frame.builder.seal_block(none);
            frame.builder.set_cold_block(none);
            self.call(self.system.error_begin, &[], frame);
            self.text(&format!("{message}`None`\n"), frame)?;
            self.call(self.system.expect_failed, &[], frame);
            // The runtime ends the program, so nothing runs behind the call.
            frame.builder.ins().trap(TrapCode::unwrap_user(1));
            frame.builder.switch_to_block(some);
            frame.builder.seal_block(some);
        }
        let stop = frame.builder.create_block();
        frame.builder.set_cold_block(stop);
        let flags = MemFlagsData::trusted();
        let mut bad = None;
        if let Way::Weak = way {
            let filled = frame.builder.create_block();
            let empty = frame.builder.ins().icmp_imm_s(IntCC::Equal, block, 0);
            frame.builder.ins().brif(empty, stop, &[], filled, &[]);
            frame.builder.switch_to_block(filled);
            frame.builder.seal_block(filled);
            let live = frame.builder.ins().load(types::I8, flags, block, LIVE);
            bad = Some(frame.builder.ins().icmp_imm_s(IntCC::Equal, live, 0));
        }
        let moved = frame.builder.ins().load(types::I8, flags, block, MOVED);
        let held = frame.builder.ins().icmp_imm_s(IntCC::NotEqual, moved, 0);
        let mut bad = match bad {
            Some(gone) => frame.builder.ins().bor(gone, held),
            None => held,
        };
        if change {
            let busy = frame.builder.ins().load(types::I16, flags, block, BUSY);
            let used = frame.builder.ins().icmp_imm_s(IntCC::NotEqual, busy, 0);
            bad = frame.builder.ins().bor(bad, used);
        }
        let fine = frame.builder.create_block();
        frame.builder.ins().brif(bad, stop, &[], fine, &[]);
        frame.builder.switch_to_block(stop);
        frame.builder.seal_block(stop);
        let written = self.program.written(ty);
        let name = self.data_address(&written, frame)?;
        self.call(self.blocks.stop, &[block, name], frame);
        // The runtime ends the program, so nothing runs behind the call.
        frame.builder.ins().trap(TrapCode::unwrap_user(1));
        frame.builder.switch_to_block(fine);
        frame.builder.seal_block(fine);
        Ok(frame.builder.ins().iadd_imm_s(block, VALUE))
    }

    /// Counts the code that works inside the value of a block up or down by
    /// `by`.
    pub(super) fn busy(&mut self, block: Value, by: i64, frame: &mut Frame) {
        let flags = MemFlagsData::trusted();
        let count = frame.builder.ins().load(types::I16, flags, block, BUSY);
        let count = frame.builder.ins().iadd_imm_s(count, by);
        frame.builder.ins().store(flags, count, block, BUSY);
    }

    /// Marks that a changing method holds the value of a block, or no more.
    pub(super) fn moved_out(&mut self, block: Value, held: bool, frame: &mut Frame) {
        let mark = frame.builder.ins().iconst(types::I8, i64::from(held));
        frame
            .builder
            .ins()
            .store(MemFlagsData::trusted(), mark, block, MOVED);
    }

    /// The block of the heap whose value a value is read in, the innermost
    /// one. None for a value read in no heap.
    pub(super) fn held_block(
        &mut self,
        expr: &Expr,
        frame: &mut Frame,
    ) -> Result<Option<Value>, Error> {
        match &expr.kind {
            ExprKind::Part { base, .. }
            | ExprKind::Element { base, .. }
            | ExprKind::Unwrap { value: base, .. } => self.held_block(base, frame),
            ExprKind::Heap(HeapOp::Deref { base, .. } | HeapOp::Get(base)) => {
                let Some(values) = self.borrowed(base, frame)? else {
                    return Ok(None);
                };
                let Some(&block) = values.first() else {
                    return Err(refused());
                };
                Ok(Some(block))
            }
            _ => Ok(None),
        }
    }

    /// A flag that holds when the `Weak` `block` is not empty and its
    /// value is still there.
    pub(super) fn weak_alive(&mut self, block: Value, frame: &mut Frame) -> Value {
        let alive = self.call(self.blocks.alive, &[block], frame)[0];
        frame.builder.ins().icmp_imm_s(IntCC::NotEqual, alive, 0)
    }

    /// The parts of `w.get` of the `Weak` `block`, an optional value of the
    /// type `ty`: `Some` with the value of the type `inner` it points to,
    /// read where it is, or `None`.
    pub(super) fn weak_get(
        &mut self,
        block: Value,
        inner: Type,
        ty: Type,
        frame: &mut Frame,
    ) -> Result<Vec<Value>, Error> {
        let row = self.variables(ty, frame);
        let alive = self.weak_alive(block, frame);
        let there = frame.builder.create_block();
        let gone = frame.builder.create_block();
        let after = frame.builder.create_block();
        frame.builder.ins().brif(alive, there, &[], gone, &[]);
        frame.builder.switch_to_block(there);
        frame.builder.seal_block(there);
        let address = self.block_value(block, Way::Weak, false, inner, frame)?;
        let value = self.load(inner, address, frame);
        let some = self.variant(ty, 0, &value, frame);
        frame.write(&row, &some);
        frame.builder.ins().jump(after, &[]);
        frame.builder.switch_to_block(gone);
        frame.builder.seal_block(gone);
        let none = self.variant(ty, 1, &[], frame);
        frame.write(&row, &none);
        frame.builder.ins().jump(after, &[]);
        frame.builder.switch_to_block(after);
        frame.builder.seal_block(after);
        Ok(frame.read(&row))
    }
}

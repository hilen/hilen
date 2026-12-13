//! A call of a function of the program, and the values that wait for the
//! code that uses them.

use cranelift::prelude::Value;

use super::{Frame, Generator, place::Spot, refused};
use crate::{
    error::Error,
    typed::{Expr, ExprKind, Place, Type, heap::HeapOp, size},
};

impl Generator<'_> {
    /// A call of a function of the program. A value it takes from a local
    /// is lent to it, any other one is dropped after the call. The struct
    /// of a changing method goes in and comes back changed, so it is moved
    /// out of its place and back.
    pub(super) fn invoke(
        &mut self,
        function: usize,
        args: &[Expr],
        changed: Option<&Place>,
        frame: &mut Frame,
    ) -> Result<Vec<Value>, Error> {
        let given = if changed.is_some() {
            args.get(1..).unwrap_or_default()
        } else {
            args
        };
        let mut values = Vec::new();
        let mut taken = Vec::new();
        let waiting = frame.waiting.len();
        let holds = frame.holds.len();
        // The parameter of each value, behind the `self` of a changing
        // method.
        let first = usize::from(changed.is_some());
        let taking = self.program.functions[function].taking.clone();
        for (at, arg) in given.iter().enumerate() {
            // A value read from the struct that changes is a copy, so the
            // change cannot reach it. A value that holds a heap is never
            // copied, it is lent, and so is every other value.
            let inside = changed.is_some_and(|place| root_local(arg) == Some(place.local));
            let (reals, owned) = if inside && !self.holds_heap(arg.ty) {
                (self.value(arg, frame)?, true)
            } else {
                self.operand(arg, frame)?
            };
            // A part of a heap that is lent keeps the heap from a change
            // while the call runs.
            if !owned
                && Self::through_heap(arg)
                && let Some(block) = self.held_block(arg, frame)?
            {
                self.busy(block, 1, frame);
                frame.holds.push(block);
            }
            values.extend(reals.iter().copied());
            if owned {
                self.wait(arg.ty, &reals, frame);
                // A parameter written as a heap takes it, the function
                // drops it.
                if !taking.contains(&(first + at)) {
                    taken.push((arg.ty, reals));
                }
            }
        }
        frame.waiting.truncate(waiting);
        let spot = match changed {
            Some(place) => {
                let spot = self.reach(place, false, frame)?;
                let mut receiver = self.read_spot(&spot, frame);
                receiver.extend(values);
                values = receiver;
                // The value of a heap is moved out while the method runs.
                if let Spot::Memory {
                    block: Some(block), ..
                } = spot
                {
                    self.moved_out(block, true, frame);
                }
                Some((spot, size(&self.program.structs, place.ty)))
            }
            None => None,
        };
        let id = self.functions[function].ok_or_else(refused)?;
        let mut results = self.call(id, &values, frame);
        if let Some((spot, reals)) = spot {
            let rest = results.split_off(reals);
            self.write_spot(&spot, &results, frame);
            if let Spot::Memory {
                block: Some(block), ..
            } = spot
            {
                self.moved_out(block, false, frame);
            }
            results = rest;
        }
        for block in frame.holds.split_off(holds) {
            self.busy(block, -1, frame);
        }
        for (ty, reals) in taken {
            self.release(ty, &reals, frame);
        }
        Ok(results)
    }

    /// Notes a value that is computed and waits for the code that uses
    /// it. The code that computed it takes the note away again.
    pub(super) fn wait(&self, ty: Type, values: &[Value], frame: &mut Frame) {
        if self.counted(ty) {
            frame.waiting.push((ty, values.to_vec()));
        }
    }
}

/// The local a value is read from, when it is a local or a part of one.
fn root_local(expr: &Expr) -> Option<usize> {
    match &expr.kind {
        ExprKind::Local(local) => Some(*local),
        ExprKind::Part { base, .. }
        | ExprKind::Element { base, .. }
        | ExprKind::Value { base, .. }
        | ExprKind::Unwrap { value: base, .. }
        | ExprKind::Heap(HeapOp::Deref { base, .. }) => root_local(base),
        _ => None,
    }
}

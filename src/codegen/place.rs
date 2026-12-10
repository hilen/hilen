//! The places a statement gives a new value: a local, a field inside it,
//! and an element or a value of a key of a list there. On the way into a
//! list the list is made the own copy of the place, so the change does not
//! show in another value that shares it.

use cranelift::{
    codegen::ir::MemFlagsData,
    prelude::{InstBuilder, Value, Variable, types},
};

use super::{Frame, Generator, refused};
use crate::{
    error::Error,
    typed::{Expr, ExprKind, Inside, Place},
};

/// Where the reals of a place are: in variables of a local, or in the
/// memory of a list, from an address on.
pub(super) enum Spot {
    Variables(Vec<Variable>),
    Memory { address: Value, reals: usize },
}

impl Generator<'_> {
    /// The reals of a place, ready for a change. `adds` says the change is
    /// a new value for it, so a missing key of a dictionary is added.
    pub(super) fn reach(
        &mut self,
        place: &Place,
        adds: bool,
        frame: &mut Frame,
    ) -> Result<Spot, Error> {
        let variables = frame.locals[place.local][place.reals.clone()].to_vec();
        if place.hops.is_empty() {
            return Ok(Spot::Variables(variables));
        }
        let Some(&first) = variables.first() else {
            return Err(refused());
        };
        let real = frame.builder.use_var(first);
        let pointer = self.pointer(real, frame);
        let mut list = self.call(self.heap.unique, &[pointer], frame)[0];
        let real = self.real_of(list, frame);
        frame.builder.def_var(first, real);
        for (at, hop) in place.hops.iter().enumerate() {
            let last = at + 1 == place.hops.len();
            let found = match &hop.into {
                Inside::Element(index) => {
                    let index = self.index(index, frame)?;
                    self.call(self.heap.at, &[list, index], frame)[0]
                }
                Inside::Value(key_expr) => {
                    let key = self.value(key_expr, frame)?;
                    let place = self.in_memory(&key, frame);
                    let function = if last && adds && hop.whole {
                        self.heap.dict_slot
                    } else {
                        self.heap.dict_at
                    };
                    let found = self.call(function, &[list, place], frame)[0];
                    // A new key is copied into the dictionary.
                    self.release(key_expr.ty, &key, frame);
                    found
                }
            };
            let offset = i64::try_from(hop.reals.start * 8).unwrap_or(i64::MAX);
            let address = frame.builder.ins().iadd_imm_s(found, offset);
            if last {
                return Ok(Spot::Memory {
                    address,
                    reals: hop.reals.len(),
                });
            }
            // The next hop goes into the list this element holds.
            let real = frame
                .builder
                .ins()
                .load(types::F64, MemFlagsData::trusted(), address, 0);
            let pointer = self.pointer(real, frame);
            list = self.call(self.heap.unique, &[pointer], frame)[0];
            let real = self.real_of(list, frame);
            frame
                .builder
                .ins()
                .store(MemFlagsData::trusted(), real, address, 0);
        }
        Err(refused())
    }

    pub(super) fn read_spot(&mut self, spot: &Spot, frame: &mut Frame) -> Vec<Value> {
        match spot {
            Spot::Variables(variables) => frame.read(variables),
            Spot::Memory { address, reals } => self.load(*address, *reals, frame),
        }
    }

    pub(super) fn write_spot(&mut self, spot: &Spot, values: &[Value], frame: &mut Frame) {
        match spot {
            Spot::Variables(variables) => frame.write(variables, values),
            Spot::Memory { address, .. } => self.store(*address, values, frame),
        }
    }

    /// Gives a place a new value, which it takes over. The old value is
    /// dropped.
    pub(super) fn set(
        &mut self,
        place: &Place,
        values: &[Value],
        frame: &mut Frame,
    ) -> Result<(), Error> {
        let spot = self.reach(place, true, frame)?;
        if self.counted(place.ty) {
            let old = self.read_spot(&spot, frame);
            self.release(place.ty, &old, frame);
        }
        self.write_spot(&spot, values, frame);
        Ok(())
    }

    /// The reals of a local or of a field of it, read as they are, with no
    /// count. None for any other value.
    pub(super) fn borrowed(&mut self, expr: &Expr, frame: &mut Frame) -> Option<Vec<Value>> {
        match &expr.kind {
            ExprKind::Local(local) => {
                let variables = frame.locals[*local].clone();
                Some(frame.read(&variables))
            }
            ExprKind::Part { base, reals } => {
                let whole = self.borrowed(base, frame)?;
                Some(whole[reals.clone()].to_vec())
            }
            _ => None,
        }
    }
}

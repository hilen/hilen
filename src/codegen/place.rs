//! The places a statement gives a new value: a local, a field inside it,
//! an element or a value of a key of a list there, and the value of a heap
//! there. On the way into a list the list is made the own copy of the
//! place, so the change does not show in another value that shares it. A
//! heap is changed where it is, after the checks a change needs, so the
//! lists on the way to it stay as they are. A list of heaps is never copied.

use cranelift::{
    codegen::ir::MemFlagsData,
    prelude::{InstBuilder, Value, Variable, types},
};

use super::{Frame, Generator, blocks::Way, refused};
use crate::{
    error::Error,
    typed::{Expr, ExprKind, Inside, Place, Statement, Type, heap::HeapOp},
};

/// Where the real of a list or a heap is that a place goes into.
#[derive(Clone, Copy)]
enum Holder {
    Variable(Variable),
    Memory(Value),
}

/// Where the reals of a place are: in variables of a local, or in the
/// memory of a list or a heap, from an address on. `block` is the last heap
/// on the way, whose value the place is in.
pub(super) enum Spot {
    Variables(Vec<Variable>),
    Memory {
        address: Value,
        reals: usize,
        block: Option<Value>,
    },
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
        // Where the real of the list or the heap of the next hop is.
        let mut holder = Holder::Variable(first);
        let mut block = None;
        for (at, hop) in place.hops.iter().enumerate() {
            let last = at + 1 == place.hops.len();
            let real = match holder {
                Holder::Variable(variable) => frame.builder.use_var(variable),
                Holder::Memory(address) => {
                    frame
                        .builder
                        .ins()
                        .load(types::F64, MemFlagsData::trusted(), address, 0)
                }
            };
            let found = match &hop.into {
                Inside::Heap {
                    weak,
                    value,
                    unwrap,
                } => {
                    let way = match (unwrap, weak) {
                        (Some(message), _) => Way::Unwrapped(message),
                        (None, true) => Way::Weak,
                        (None, false) => Way::Owner,
                    };
                    let address = self.block_value(real, way, true, *value, frame)?;
                    block = Some(self.pointer(real, frame));
                    address
                }
                Inside::Element(_) | Inside::Value(_) => {
                    let pointer = self.pointer(real, frame);
                    let into_heap = place.hops[at + 1..]
                        .iter()
                        .any(|next| matches!(next.into, Inside::Heap { .. }));
                    let list = if into_heap {
                        pointer
                    } else {
                        self.own_list(pointer, holder, frame)
                    };
                    self.in_list(list, &hop.into, last && adds && hop.whole, frame)?
                }
            };
            let offset = i64::try_from(hop.reals.start * 8).unwrap_or(i64::MAX);
            let address = frame.builder.ins().iadd_imm_s(found, offset);
            if last {
                return Ok(Spot::Memory {
                    address,
                    reals: hop.reals.len(),
                    block,
                });
            }
            holder = Holder::Memory(address);
        }
        Err(refused())
    }

    /// Makes the list the own copy of the place that holds it.
    fn own_list(&mut self, pointer: Value, holder: Holder, frame: &mut Frame) -> Value {
        let list = self.call(self.heap.unique, &[pointer], frame)[0];
        let own = self.real_of(list, frame);
        match holder {
            Holder::Variable(variable) => frame.builder.def_var(variable, own),
            Holder::Memory(address) => {
                frame
                    .builder
                    .ins()
                    .store(MemFlagsData::trusted(), own, address, 0);
            }
        }
        list
    }

    /// The address of the element or the value of a key a hop goes to in
    /// a list. With `adds` a missing key is added.
    fn in_list(
        &mut self,
        list: Value,
        into: &Inside,
        adds: bool,
        frame: &mut Frame,
    ) -> Result<Value, Error> {
        match into {
            Inside::Element(index) => {
                let index = self.index(index, frame)?;
                Ok(self.call(self.heap.at, &[list, index], frame)[0])
            }
            Inside::Value(key_expr) => {
                let key = self.value(key_expr, frame)?;
                let place = self.in_memory(&key, frame);
                let function = if adds {
                    self.heap.dict_slot
                } else {
                    self.heap.dict_at
                };
                let found = self.call(function, &[list, place], frame)[0];
                // A new key is copied into the dictionary.
                self.release(key_expr.ty, &key, frame);
                Ok(found)
            }
            Inside::Heap { .. } => Err(refused()),
        }
    }

    pub(super) fn read_spot(&mut self, spot: &Spot, frame: &mut Frame) -> Vec<Value> {
        match spot {
            Spot::Variables(variables) => frame.read(variables),
            Spot::Memory { address, reals, .. } => self.load(*address, *reals, frame),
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

    /// The reals of a local, of a field of it, or of the value of a heap it
    /// holds, read as they are, with no count. None for any other value.
    /// A value with no name that waits in a local for the end of its line
    /// is put there first and then read there.
    pub(super) fn borrowed(
        &mut self,
        expr: &Expr,
        frame: &mut Frame,
    ) -> Result<Option<Vec<Value>>, Error> {
        match &expr.kind {
            ExprKind::Block(block)
                if block.drops.is_empty()
                    && block
                        .steps
                        .iter()
                        .all(|step| matches!(step, Statement::Set { .. }))
                    && matches!(
                        block.tail.as_deref(),
                        Some(Expr {
                            kind: ExprKind::Local(_),
                            ..
                        })
                    ) =>
            {
                for step in &block.steps {
                    if let Statement::Set { place, value } = step {
                        let values = self.value(value, frame)?;
                        self.set(place, &values, frame)?;
                    }
                }
                match block.tail.as_deref() {
                    Some(tail) => self.borrowed(tail, frame),
                    None => Err(refused()),
                }
            }
            ExprKind::Local(local) => {
                let variables = frame.locals[*local].clone();
                Ok(Some(frame.read(&variables)))
            }
            ExprKind::Part { base, reals } => {
                let Some(whole) = self.borrowed(base, frame)? else {
                    return Ok(None);
                };
                Ok(Some(whole[reals.clone()].to_vec()))
            }
            ExprKind::Heap(HeapOp::Deref { base, weak }) => {
                let Some(held) = self.borrowed(base, frame)? else {
                    return Ok(None);
                };
                let Some(&real) = held.first() else {
                    return Err(refused());
                };
                let way = if *weak { Way::Weak } else { Way::Owner };
                let address = self.block_value(real, way, false, expr.ty, frame)?;
                Ok(Some(self.load(address, self.size_of(expr.ty), frame)))
            }
            ExprKind::Heap(HeapOp::Get(base)) => {
                let Some(held) = self.borrowed(base, frame)? else {
                    return Ok(None);
                };
                let Some(&real) = held.first() else {
                    return Err(refused());
                };
                let Type::Weak(at) = base.ty else {
                    return Err(refused());
                };
                let inner = self.program.heaps[at];
                Ok(Some(self.weak_get(real, inner, expr.ty, frame)?))
            }
            ExprKind::Unwrap {
                value,
                option,
                message,
            } => {
                let Some(whole) = self.borrowed(value, frame)? else {
                    return Ok(None);
                };
                let part = self.unwrapped_part(value, &whole, *option, message, expr.ty, frame)?;
                Ok(Some(part))
            }
            ExprKind::Element { base, index } => {
                let Some(list) = self.borrowed(base, frame)? else {
                    return Ok(None);
                };
                let Some(&real) = list.first() else {
                    return Err(refused());
                };
                let pointer = self.pointer(real, frame);
                let index = self.index(index, frame)?;
                let address = self.call(self.heap.at, &[pointer, index], frame)[0];
                Ok(Some(self.load(address, self.size_of(expr.ty), frame)))
            }
            _ => Ok(None),
        }
    }

    /// The value reads the value of a heap on its way.
    pub(super) fn through_heap(expr: &Expr) -> bool {
        match &expr.kind {
            ExprKind::Heap(HeapOp::Deref { .. } | HeapOp::Get(_)) => true,
            ExprKind::Part { base, .. }
            | ExprKind::Element { base, .. }
            | ExprKind::Unwrap { value: base, .. } => Self::through_heap(base),
            _ => false,
        }
    }
}

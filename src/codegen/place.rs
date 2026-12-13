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

/// Where the address of a list or a heap is that a place goes into.
#[derive(Clone, Copy)]
enum Holder {
    Variable(Variable),
    Memory(Value),
}

/// Where the parts of a place are: in variables of a local, or in the
/// memory of a list or a heap, at an address, as a value of the type `ty`.
/// `block` is the last heap on the way, whose value the place is in.
pub(super) enum Spot {
    Variables(Vec<Variable>),
    Memory {
        address: Value,
        ty: Type,
        block: Option<Value>,
    },
}

impl Generator<'_> {
    /// The parts of a place, ready for a change. `adds` says the change is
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
        // Where the address of the list or the heap of the next hop is.
        let mut holder = Holder::Variable(first);
        let mut block = None;
        for (at, hop) in place.hops.iter().enumerate() {
            let last = at + 1 == place.hops.len();
            let held = match holder {
                Holder::Variable(variable) => frame.builder.use_var(variable),
                Holder::Memory(address) => {
                    frame
                        .builder
                        .ins()
                        .load(types::I64, MemFlagsData::trusted(), address, 0)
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
                    let address = self.block_value(held, way, true, *value, frame)?;
                    block = Some(held);
                    address
                }
                Inside::Element(_) | Inside::Value(_) => {
                    let list_type = self.list_type(&hop.into, hop.of)?;
                    let into_heap = place.hops[at + 1..]
                        .iter()
                        .any(|next| matches!(next.into, Inside::Heap { .. }));
                    let list = if into_heap {
                        held
                    } else {
                        self.own_list(held, list_type, holder, frame)?
                    };
                    let adds = last && adds && hop.whole;
                    self.in_list(list, list_type, &hop.into, adds, holder, frame)?
                }
            };
            let offset = self
                .layout(hop.of)
                .parts
                .get(hop.reals.start)
                .map_or(0, |part| part.offset);
            let address = frame.builder.ins().iadd_imm_s(found, i64::from(offset));
            if last {
                return Ok(Spot::Memory {
                    address,
                    ty: place.ty,
                    block,
                });
            }
            holder = Holder::Memory(address);
        }
        Err(refused())
    }

    /// The type of the list a hop goes into, from the type `of` of its
    /// element or value.
    fn list_type(&self, into: &Inside, of: Type) -> Result<Type, Error> {
        let program = self.program;
        let found = match into {
            Inside::Element(_) => program
                .arrays
                .iter()
                .position(|element| *element == of)
                .map(Type::Array),
            Inside::Value(key) => program
                .dicts
                .iter()
                .position(|pair| *pair == (key.ty, of))
                .map(Type::Dict),
            Inside::Heap { .. } => None,
        };
        found.ok_or_else(refused)
    }

    /// Makes the list the own copy of the place that holds it.
    fn own_list(
        &mut self,
        list: Value,
        ty: Type,
        holder: Holder,
        frame: &mut Frame,
    ) -> Result<Value, Error> {
        let table = self.table(ty, frame)?;
        let own = self.call(self.heap.unique, &[list, table], frame)[0];
        Self::hold(holder, own, frame);
        Ok(own)
    }

    /// Puts the address of a list into the place that holds it.
    fn hold(holder: Holder, list: Value, frame: &mut Frame) {
        match holder {
            Holder::Variable(variable) => frame.builder.def_var(variable, list),
            Holder::Memory(address) => {
                frame
                    .builder
                    .ins()
                    .store(MemFlagsData::trusted(), list, address, 0);
            }
        }
    }

    /// The address of the element or the value of a key a hop goes to in
    /// a list of the type `ty`. With `adds` a missing key is added, which
    /// can move the list, and the holder gets its new address.
    fn in_list(
        &mut self,
        list: Value,
        ty: Type,
        into: &Inside,
        adds: bool,
        holder: Holder,
        frame: &mut Frame,
    ) -> Result<Value, Error> {
        match into {
            Inside::Element(index) => self.in_list_at(ty, list, index, frame),
            Inside::Value(key_expr) if adds => {
                let key = self.value(key_expr, frame)?;
                let place = self.in_memory(key_expr.ty, &key, frame);
                let table = self.table(ty, frame)?;
                let (moved, found) =
                    self.growing(self.heap.dict_slot, list, &[place, table], frame);
                Self::hold(holder, moved, frame);
                // A new key is copied into the dictionary.
                self.release(key_expr.ty, &key, frame);
                Ok(found[0])
            }
            Inside::Value(key_expr) => self.in_list_at(ty, list, key_expr, frame),
            Inside::Heap { .. } => Err(refused()),
        }
    }

    pub(super) fn read_spot(&mut self, spot: &Spot, frame: &mut Frame) -> Vec<Value> {
        match spot {
            Spot::Variables(variables) => frame.read(variables),
            Spot::Memory { address, ty, .. } => self.load(*ty, *address, frame),
        }
    }

    pub(super) fn write_spot(&mut self, spot: &Spot, values: &[Value], frame: &mut Frame) {
        match spot {
            Spot::Variables(variables) => frame.write(variables, values),
            Spot::Memory { address, ty, .. } => self.store(*ty, *address, values, frame),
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

    /// The parts of a local, of a field of it, or of the value of a heap it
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
                let Some(&block) = held.first() else {
                    return Err(refused());
                };
                let way = if *weak { Way::Weak } else { Way::Owner };
                let address = self.block_value(block, way, false, expr.ty, frame)?;
                Ok(Some(self.load(expr.ty, address, frame)))
            }
            ExprKind::Heap(HeapOp::Get(base)) => {
                let Some(held) = self.borrowed(base, frame)? else {
                    return Ok(None);
                };
                let Some(&block) = held.first() else {
                    return Err(refused());
                };
                let Type::Weak(at) = base.ty else {
                    return Err(refused());
                };
                let inner = self.program.heaps[at];
                Ok(Some(self.weak_get(block, inner, expr.ty, frame)?))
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
                let Some(&pointer) = list.first() else {
                    return Err(refused());
                };
                let address = self.in_list_at(base.ty, pointer, index, frame)?;
                Ok(Some(self.load(expr.ty, address, frame)))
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

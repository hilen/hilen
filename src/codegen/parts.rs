//! The parts of a value in the code: a variable of its own machine type
//! for each part, its zero, and where each part lies in memory, see
//! `layout`. A store of an enum writes only the parts of its case, since
//! the cases share their bytes.

use std::rc::Rc;

use cranelift::{
    codegen::ir::MemFlagsData,
    prelude::{InstBuilder, IntCC, StackSlotData, StackSlotKind, Value, Variable, types},
};

use super::{Frame, Generator};
use crate::{
    layout::{self, Cases, Kind, Layout, case_parts},
    typed::Type,
};

/// The type of the machine of a part.
pub(super) fn ir(kind: Kind) -> types::Type {
    match kind {
        Kind::I8 => types::I8,
        Kind::I16 => types::I16,
        Kind::I32 => types::I32,
        Kind::I64 => types::I64,
        Kind::F32 => types::F32,
        Kind::F64 => types::F64,
    }
}

/// The zero of a part.
pub(super) fn zero(kind: Kind, frame: &mut Frame) -> Value {
    let ins = frame.builder.ins();
    match kind {
        Kind::F32 => ins.f32const(0.0),
        Kind::F64 => ins.f64const(0.0),
        _ => ins.iconst(ir(kind), 0),
    }
}

impl Frame<'_> {
    /// A variable for each part of these kinds.
    pub(super) fn variables(&mut self, kinds: &[Kind]) -> Vec<Variable> {
        kinds
            .iter()
            .map(|kind| self.builder.declare_var(ir(*kind)))
            .collect()
    }
}

impl Generator<'_> {
    /// Where the parts of a value of the type lie.
    pub(super) fn layout(&self, ty: Type) -> Rc<Layout> {
        if let Some(found) = self.layouts.borrow().get(&ty) {
            return Rc::clone(found);
        }
        let made = Rc::new(layout::layout(&self.program.structs, ty));
        self.layouts.borrow_mut().insert(ty, Rc::clone(&made));
        made
    }

    /// The kind of each part of a value of the type.
    pub(super) fn kinds(&self, ty: Type) -> Vec<Kind> {
        self.layout(ty).parts.iter().map(|part| part.kind).collect()
    }

    /// The kinds of the parts of values of these types, one after another.
    pub(super) fn kinds_of(&self, types: &[Type]) -> Vec<Kind> {
        types.iter().flat_map(|ty| self.kinds(*ty)).collect()
    }

    /// A variable for each part of a value of the type.
    pub(super) fn variables(&self, ty: Type, frame: &mut Frame) -> Vec<Variable> {
        frame.variables(&self.kinds(ty))
    }

    /// The bytes of a value of the type.
    pub(super) fn bytes(&self, ty: Type) -> i64 {
        i64::from(self.layout(ty).size)
    }

    /// The zero of each part of a value of the type.
    pub(super) fn zeros(&self, ty: Type, frame: &mut Frame) -> Vec<Value> {
        self.kinds(ty)
            .into_iter()
            .map(|kind| zero(kind, frame))
            .collect()
    }

    /// The parts of a value of the type at an address.
    pub(super) fn load(&self, ty: Type, address: Value, frame: &mut Frame) -> Vec<Value> {
        self.load_at(ty, address, 0, frame)
    }

    /// The parts of a value of the type `base` bytes behind an address.
    pub(super) fn load_at(
        &self,
        ty: Type,
        address: Value,
        base: u32,
        frame: &mut Frame,
    ) -> Vec<Value> {
        let layout = self.layout(ty);
        layout
            .parts
            .iter()
            .map(|part| {
                frame.builder.ins().load(
                    ir(part.kind),
                    MemFlagsData::trusted(),
                    address,
                    offset(base + part.offset),
                )
            })
            .collect()
    }

    /// Writes a value of the type at an address. Of an enum only the parts
    /// of its case are written.
    pub(super) fn store(&self, ty: Type, address: Value, values: &[Value], frame: &mut Frame) {
        self.store_at(ty, address, 0, values, frame);
    }

    /// `store` of a value that starts `base` bytes behind the address.
    fn store_at(&self, ty: Type, address: Value, base: u32, values: &[Value], frame: &mut Frame) {
        let layout = self.layout(ty);
        let program = self.program;
        let enum_owner = match ty {
            Type::Struct(index) if !program.structs[index].cases.is_empty() => Some(index),
            _ => None,
        };
        let Some(owner) = enum_owner else {
            if let Type::Struct(index) = ty {
                // A struct writes each field, so an enum inside it writes
                // only its case.
                let item = &program.structs[index];
                let mut at = 0;
                for field in &item.fields {
                    let count = self.layout(field.ty).parts.len();
                    let start = layout.parts.get(at).map_or(0, |part| part.offset);
                    self.store_at(
                        field.ty,
                        address,
                        base + start,
                        &values[at..at + count],
                        frame,
                    );
                    at += count;
                }
                for (part, value) in layout.parts[at..].iter().zip(&values[at..]) {
                    frame.builder.ins().store(
                        MemFlagsData::trusted(),
                        *value,
                        address,
                        offset(base + part.offset),
                    );
                }
                return;
            }
            for (part, value) in layout.parts.iter().zip(values) {
                frame.builder.ins().store(
                    MemFlagsData::trusted(),
                    *value,
                    address,
                    offset(base + part.offset),
                );
            }
            return;
        };
        let item = &program.structs[owner];
        if let Cases::Spare { .. } = layout::cases(&program.structs, owner) {
            // `None` is a spare value of the value of `Some`, which writes
            // it like any value of it.
            let inner = item.cases[0].data[0];
            self.store_at(inner, address, base, values, frame);
            return;
        }
        let (Some(tag), Some(&number)) = (layout.parts.first(), values.first()) else {
            return;
        };
        frame
            .builder
            .ins()
            .store(MemFlagsData::trusted(), number, address, offset(base));
        let after = frame.builder.create_block();
        for (case_at, case) in item.cases.iter().enumerate() {
            if case.data.is_empty() {
                continue;
            }
            let here = frame.builder.create_block();
            let next = frame.builder.create_block();
            let tried = i64::try_from(case_at).unwrap_or(i64::MAX);
            let holds = frame.builder.ins().icmp_imm_s(IntCC::Equal, number, tried);
            frame.builder.ins().brif(holds, here, &[], next, &[]);
            frame.builder.switch_to_block(here);
            frame.builder.seal_block(here);
            let range = case_parts(&program.structs, owner, case_at);
            let mut at = range.start;
            for data in &case.data {
                let count = self.layout(*data).parts.len();
                let start = layout.parts.get(at).map_or(tag.offset, |part| part.offset);
                self.store_at(*data, address, base + start, &values[at..at + count], frame);
                at += count;
            }
            frame.builder.ins().jump(after, &[]);
            frame.builder.switch_to_block(next);
            frame.builder.seal_block(next);
        }
        frame.builder.ins().jump(after, &[]);
        frame.builder.switch_to_block(after);
        frame.builder.seal_block(after);
    }

    /// The address of a place on the stack that holds a value of the type.
    pub(super) fn in_memory(&self, ty: Type, values: &[Value], frame: &mut Frame) -> Value {
        let address = self.stack_room(ty, frame);
        self.store(ty, address, values, frame);
        address
    }

    /// The address of a place on the stack with room for a value of the
    /// type, filled with zeros.
    pub(super) fn stack_room(&self, ty: Type, frame: &mut Frame) -> Value {
        let layout = self.layout(ty);
        let bytes = layout.size.max(8);
        let slot = frame.builder.create_sized_stack_slot(StackSlotData::new(
            StackSlotKind::ExplicitSlot,
            bytes,
            4,
        ));
        let address = frame.builder.ins().stack_addr(types::I64, slot, 0);
        let empty = frame.builder.ins().iconst(types::I64, 0);
        let mut at = 0;
        while at < bytes {
            frame.builder.ins().store(
                MemFlagsData::trusted(),
                empty,
                address,
                offset(at.min(bytes - 8)),
            );
            at += 8;
        }
        address
    }

    /// The number of the case of a value of the enum `ty`, a `U32`.
    pub(super) fn case_of(&self, ty: Type, values: &[Value], frame: &mut Frame) -> Value {
        let Type::Struct(owner) = ty else {
            return frame.builder.ins().iconst(types::I32, 0);
        };
        match layout::cases(&self.program.structs, owner) {
            Cases::Tagged(kind) => {
                let tag = values[0];
                if kind == Kind::I32 {
                    tag
                } else {
                    frame.builder.ins().uextend(types::I32, tag)
                }
            }
            Cases::Spare { part, value } => {
                let held = values[part];
                let spare = i64::try_from(value).unwrap_or(i64::MAX);
                let none = frame.builder.ins().icmp_imm_s(IntCC::Equal, held, spare);
                frame.builder.ins().uextend(types::I32, none)
            }
        }
    }

    /// A flag of the machine that holds when a value of the enum `ty` is
    /// its first case, a `Some` or an `Ok`.
    pub(super) fn first_case(&self, ty: Type, values: &[Value], frame: &mut Frame) -> Value {
        let case = self.case_of(ty, values, frame);
        frame.builder.ins().icmp_imm_s(IntCC::Equal, case, 0)
    }

    /// The value of the case `case` of the enum `ty` with the parts of
    /// its values.
    pub(super) fn variant(
        &self,
        ty: Type,
        case: usize,
        data: &[Value],
        frame: &mut Frame,
    ) -> Vec<Value> {
        let Type::Struct(owner) = ty else {
            return Vec::new();
        };
        let structs = &self.program.structs;
        let mut row = self.zeros(ty, frame);
        let range = case_parts(structs, owner, case);
        match layout::cases(structs, owner) {
            Cases::Tagged(kind) => {
                let number = i64::try_from(case).unwrap_or(i64::MAX);
                row[0] = frame.builder.ins().iconst(ir(kind), number);
                row[range].copy_from_slice(data);
            }
            Cases::Spare { part, value } => {
                if case == 0 {
                    row.copy_from_slice(data);
                } else {
                    let kind = self.layout(ty).parts[part].kind;
                    let spare = i64::try_from(value).unwrap_or(i64::MAX);
                    row[part] = frame.builder.ins().iconst(ir(kind), spare);
                }
            }
        }
        row
    }

    /// The parts of the values of the case `case` in a value of the enum
    /// `ty`.
    pub(super) fn case_data<'v>(&self, ty: Type, case: usize, values: &'v [Value]) -> &'v [Value] {
        match ty {
            Type::Struct(owner) => &values[case_parts(&self.program.structs, owner, case)],
            _ => &[],
        }
    }
}

/// A byte offset as an instruction takes it.
pub(super) fn offset(bytes: u32) -> i32 {
    i32::try_from(bytes).unwrap_or(i32::MAX)
}

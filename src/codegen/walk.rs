//! The walk that counts the lists, texts and heaps inside a value up or
//! down, and runs the `drop` and the `copy` of a struct on the way.

use cranelift::prelude::{FloatCC, InstBuilder, Value};

use super::{Frame, Generator};
use crate::typed::{Type, size};

impl Generator<'_> {
    /// Calls the runtime for each list and text in a value. The ones of an
    /// enum depend on its case, which shows only when the program runs. A
    /// struct with a `drop` runs it before its fields are dropped, and one
    /// with a `copy` runs it after its fields are counted up. One with only
    /// a `drop` moves, so a copy of it stops the program.
    pub(super) fn walk(&mut self, ty: Type, values: &[Value], up: bool, frame: &mut Frame) {
        let program = self.program;
        if let Type::Struct(index) = ty {
            let item = &program.structs[index];
            match (up, item.drop, item.copy) {
                (true, Some(_), None) => {
                    self.call(self.blocks.copied, &[], frame);
                    return;
                }
                (false, Some(drop), _) => self.run_drop(drop, values, frame),
                _ => {}
            }
        }
        self.walk_parts(ty, values, up, frame);
        if let (true, Type::Struct(index)) = (up, ty)
            && let Some(copy) = program.structs[index].copy
        {
            self.run_own(copy, values, frame);
        }
    }

    /// Calls the method `drop` of a struct on a value of it that is there,
    /// whose first real, its live mark, is not 0.
    pub(super) fn run_drop(&mut self, function: usize, values: &[Value], frame: &mut Frame) {
        let Some(&live) = values.first() else {
            return;
        };
        let zero = frame.builder.ins().f64const(0.0);
        let there = frame.builder.ins().fcmp(FloatCC::NotEqual, live, zero);
        let run = frame.builder.create_block();
        let after = frame.builder.create_block();
        frame.builder.ins().brif(there, run, &[], after, &[]);
        frame.builder.switch_to_block(run);
        frame.builder.seal_block(run);
        self.run_own(function, values, frame);
        frame.builder.ins().jump(after, &[]);
        frame.builder.switch_to_block(after);
        frame.builder.seal_block(after);
    }

    /// Calls the method `drop` or `copy` of a struct on a value of it.
    pub(super) fn run_own(&mut self, function: usize, values: &[Value], frame: &mut Frame) {
        if let Some(id) = self.functions[function] {
            self.call(id, values, frame);
        }
    }

    /// `walk` for the lists, texts and heaps inside a value.
    pub(super) fn walk_parts(&mut self, ty: Type, values: &[Value], up: bool, frame: &mut Frame) {
        let program = self.program;
        match ty {
            Type::Array(_)
            | Type::Dict(_)
            | Type::Text
            | Type::Function(_)
            | Type::Heap(_)
            | Type::Weak(_) => {
                let Some(&real) = values.first() else {
                    return;
                };
                let pointer = self.pointer(real, frame);
                if let (Type::Heap(_), true) = (ty, up) {
                    self.call(self.blocks.copied, &[], frame);
                    return;
                }
                let function = match (ty, up) {
                    (Type::Heap(_), _) => self.blocks.drop,
                    (Type::Weak(_), true) => self.blocks.weak_retain,
                    (Type::Weak(_), false) => self.blocks.weak_release,
                    (Type::Text, true) => self.text.retain,
                    (Type::Text, false) => self.text.release,
                    (Type::Function(_), true) => self.closures.retain,
                    (Type::Function(_), false) => self.closures.release,
                    (_, true) => self.heap.retain,
                    (_, false) => self.heap.release,
                };
                self.call(function, &[pointer], frame);
            }
            Type::Struct(index) if program.structs[index].cases.is_empty() => {
                let mut at = usize::from(program.structs[index].live);
                for field in &program.structs[index].fields {
                    let reals = size(&program.structs, field.ty);
                    if self.counted(field.ty) {
                        self.walk(field.ty, &values[at..at + reals], up, frame);
                    }
                    at += reals;
                }
            }
            Type::Struct(index) => {
                let Some(&number) = values.first() else {
                    return;
                };
                let after = frame.builder.create_block();
                for (case_at, case) in program.structs[index].cases.iter().enumerate() {
                    if !case.data.iter().any(|ty| self.counted(*ty)) {
                        continue;
                    }
                    let here = frame.builder.create_block();
                    let next = frame.builder.create_block();
                    let tried = frame.builder.ins().f64const(case_at as f64);
                    let holds = frame.builder.ins().fcmp(FloatCC::Equal, number, tried);
                    frame.builder.ins().brif(holds, here, &[], next, &[]);
                    frame.builder.switch_to_block(here);
                    frame.builder.seal_block(here);
                    let mut at = 1;
                    for data in &case.data {
                        let reals = size(&program.structs, *data);
                        if self.counted(*data) {
                            self.walk(*data, &values[at..at + reals], up, frame);
                        }
                        at += reals;
                    }
                    frame.builder.ins().jump(after, &[]);
                    frame.builder.switch_to_block(next);
                    frame.builder.seal_block(next);
                }
                frame.builder.ins().jump(after, &[]);
                frame.builder.switch_to_block(after);
                frame.builder.seal_block(after);
            }
            Type::Real
            | Type::Float32
            | Type::Whole(_)
            | Type::Bool
            | Type::Handle(_)
            | Type::Unit
            | Type::Unknown
            | Type::Open(_)
            | Type::Meta(_)
            | Type::Args(_) => {}
        }
    }

    /// A value of the type holds a heap somewhere, so it is never copied.
    pub(super) fn holds_heap(&self, ty: Type) -> bool {
        self.holds_heap_in(ty, &mut Vec::new())
    }

    /// `holds_heap` of a type inside the structs `seen`. A struct that
    /// holds an array of itself is read once.
    pub(super) fn holds_heap_in(&self, ty: Type, seen: &mut Vec<usize>) -> bool {
        let program = self.program;
        match ty {
            Type::Heap(_) => true,
            Type::Struct(index) => {
                if seen.contains(&index) {
                    return false;
                }
                seen.push(index);
                let item = &program.structs[index];
                if item.drop.is_some() && item.copy.is_none() {
                    return true;
                }
                let fields = item.fields.iter().map(|field| field.ty);
                let cases = item.cases.iter().flat_map(|case| case.data.iter().copied());
                fields
                    .chain(cases)
                    .any(|inner| self.holds_heap_in(inner, seen))
            }
            Type::Array(at) => self.holds_heap_in(program.arrays[at], seen),
            Type::Dict(at) => {
                let (key, value) = program.dicts[at];
                self.holds_heap_in(key, seen) || self.holds_heap_in(value, seen)
            }
            Type::Real
            | Type::Float32
            | Type::Whole(_)
            | Type::Bool
            | Type::Text
            | Type::Function(_)
            | Type::Weak(_)
            | Type::Handle(_)
            | Type::Unit
            | Type::Unknown
            | Type::Open(_)
            | Type::Meta(_)
            | Type::Args(_) => false,
        }
    }
}

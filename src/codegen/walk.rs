//! The walks over the lists, texts and heaps inside a value: the one that
//! drops them and runs the `drop` of a struct on the way, and the one that
//! copies them for `clone()` and runs the `clone` of a struct.

use cranelift::prelude::{InstBuilder, IntCC, Value};

use super::{Frame, Generator};
use crate::{
    layout::{case_parts, live_part},
    typed::Type,
};

impl Generator<'_> {
    /// Drops the lists and texts in a value, and the heaps it owns. The
    /// ones of an enum depend on its case, which shows only when the
    /// program runs. A struct with a `drop` runs it before its fields are
    /// dropped.
    pub(super) fn walk(&mut self, ty: Type, values: &[Value], frame: &mut Frame) {
        let program = self.program;
        if let Type::Struct(index) = ty
            && let Some(drop) = program.structs[index].drop
        {
            self.run_drop(index, drop, values, frame);
        }
        self.walk_parts(ty, values, frame);
    }

    /// A copy of a value that shares nothing with it: each list, text and
    /// function value in it is copied, and each `Weak` counts its heap up.
    /// A struct with a `clone` runs it on the copy. A heap is never copied,
    /// so a copy of one stops the program.
    pub(super) fn cloned(&mut self, ty: Type, values: &[Value], frame: &mut Frame) -> Vec<Value> {
        if !self.counted(ty) {
            return values.to_vec();
        }
        let program = self.program;
        let Some(&pointer) = values.first() else {
            return values.to_vec();
        };
        match ty {
            Type::Text => self.call(self.text.clone, &[pointer], frame),
            Type::Function(_) => self.call(self.closures.clone, &[pointer], frame),
            Type::Array(_) | Type::Dict(_) => {
                let found = self.table(ty, frame);
                let Some(table) = self.noted(found) else {
                    return values.to_vec();
                };
                self.call(self.heap.clone, &[pointer, table], frame)
            }
            Type::Weak(_) => {
                self.call(self.blocks.weak_retain, &[pointer], frame);
                values.to_vec()
            }
            Type::Heap(_) => {
                self.call(self.blocks.copied, &[], frame);
                values.to_vec()
            }
            Type::Struct(index) => {
                let item = &program.structs[index];
                if item.drop.is_some() && item.copy.is_none() {
                    self.call(self.blocks.copied, &[], frame);
                    return values.to_vec();
                }
                let copy = if item.cases.is_empty() {
                    let mut copy = Vec::with_capacity(values.len());
                    let mut at = 0;
                    for field in &item.fields {
                        let count = self.layout(field.ty).parts.len();
                        copy.extend(self.cloned(field.ty, &values[at..at + count], frame));
                        at += count;
                    }
                    copy
                } else {
                    self.cloned_cases(index, values, frame)
                };
                if let Some(own) = item.copy {
                    self.run_own(own, &copy, frame);
                }
                copy
            }
            _ => values.to_vec(),
        }
    }

    /// `cloned` of a value of the enum `index`, which copies the data of
    /// the case the value is in.
    fn cloned_cases(&mut self, index: usize, values: &[Value], frame: &mut Frame) -> Vec<Value> {
        let program = self.program;
        let ty = Type::Struct(index);
        let result = self.variables(ty, frame);
        frame.write(&result, values);
        let number = self.case_of(ty, values, frame);
        let after = frame.builder.create_block();
        for (case_at, case) in program.structs[index].cases.iter().enumerate() {
            if !case.data.iter().any(|ty| self.counted(*ty)) {
                continue;
            }
            let here = frame.builder.create_block();
            let next = frame.builder.create_block();
            let tried = i64::try_from(case_at).unwrap_or(i64::MAX);
            let holds = frame.builder.ins().icmp_imm_s(IntCC::Equal, number, tried);
            frame.builder.ins().brif(holds, here, &[], next, &[]);
            frame.builder.switch_to_block(here);
            frame.builder.seal_block(here);
            let mut at = case_parts(&program.structs, index, case_at).start;
            for data in &case.data {
                let count = self.layout(*data).parts.len();
                let copy = self.cloned(*data, &values[at..at + count], frame);
                frame.write(&result[at..at + count], &copy);
                at += count;
            }
            frame.builder.ins().jump(after, &[]);
            frame.builder.switch_to_block(next);
            frame.builder.seal_block(next);
        }
        frame.builder.ins().jump(after, &[]);
        frame.builder.switch_to_block(after);
        frame.builder.seal_block(after);
        frame.read(&result)
    }

    /// Calls the method `drop` of the struct `owner` on a value of it that
    /// is there, whose live mark is not 0.
    pub(super) fn run_drop(
        &mut self,
        owner: usize,
        function: usize,
        values: &[Value],
        frame: &mut Frame,
    ) {
        let Some(&live) = values.get(live_part(&self.program.structs, owner)) else {
            return;
        };
        let there = frame.builder.ins().icmp_imm_s(IntCC::NotEqual, live, 0);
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

    /// Calls the method `drop` or `clone` of a struct on a value of it.
    pub(super) fn run_own(&mut self, function: usize, values: &[Value], frame: &mut Frame) {
        if let Some(id) = self.functions[function] {
            self.call(id, values, frame);
        }
    }

    /// `walk` for the lists, texts and heaps inside a value.
    pub(super) fn walk_parts(&mut self, ty: Type, values: &[Value], frame: &mut Frame) {
        let program = self.program;
        match ty {
            Type::Array(_)
            | Type::Dict(_)
            | Type::Text
            | Type::Function(_)
            | Type::Heap(_)
            | Type::Weak(_) => {
                let Some(&pointer) = values.first() else {
                    return;
                };
                if let Type::Heap(at) = ty {
                    let inner = program.heaps[at];
                    let found = self.release_address(inner, frame);
                    let Some(release) = self.noted(found) else {
                        return;
                    };
                    self.call(self.blocks.drop, &[pointer, release], frame);
                    return;
                }
                if let Type::Array(_) | Type::Dict(_) = ty {
                    let found = self.table(ty, frame);
                    let Some(table) = self.noted(found) else {
                        return;
                    };
                    self.call(self.heap.release, &[pointer, table], frame);
                    return;
                }
                let function = match ty {
                    Type::Weak(_) => self.blocks.weak_release,
                    Type::Text => self.text.release,
                    _ => self.closures.release,
                };
                self.call(function, &[pointer], frame);
            }
            Type::Struct(index) if program.structs[index].cases.is_empty() => {
                let mut at = 0;
                for field in &program.structs[index].fields {
                    let count = self.layout(field.ty).parts.len();
                    if self.counted(field.ty) {
                        self.walk(field.ty, &values[at..at + count], frame);
                    }
                    at += count;
                }
            }
            Type::Struct(index) => {
                if values.is_empty() {
                    return;
                }
                let number = self.case_of(ty, values, frame);
                let after = frame.builder.create_block();
                for (case_at, case) in program.structs[index].cases.iter().enumerate() {
                    if !case.data.iter().any(|ty| self.counted(*ty)) {
                        continue;
                    }
                    let here = frame.builder.create_block();
                    let next = frame.builder.create_block();
                    let tried = i64::try_from(case_at).unwrap_or(i64::MAX);
                    let holds = frame.builder.ins().icmp_imm_s(IntCC::Equal, number, tried);
                    frame.builder.ins().brif(holds, here, &[], next, &[]);
                    frame.builder.switch_to_block(here);
                    frame.builder.seal_block(here);
                    let mut at = case_parts(&program.structs, index, case_at).start;
                    for data in &case.data {
                        let count = self.layout(*data).parts.len();
                        if self.counted(*data) {
                            self.walk(*data, &values[at..at + count], frame);
                        }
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

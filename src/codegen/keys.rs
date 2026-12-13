//! The hash and the compare of a key of a dictionary, and the compare of
//! an element of an array for `contains` and `index_of`. The build makes
//! 2 helpers for each such type. A text is hashed and compared by its
//! letters, a real so that a zero with a sign is the zero without one, and
//! any other number by its bits.

use std::collections::HashMap;

use cranelift::{
    codegen::ir,
    prelude::{
        AbiParam, FunctionBuilder, FunctionBuilderContext, InstBuilder, IntCC, Value, types,
    },
};
use cranelift_module::{FuncId, Linkage, Module};

use super::{Frame, Generator, refused_code};
use crate::{
    error::Error,
    layout::{Kind, case_parts},
    typed::Type,
};

/// What the hash of a key starts from.
const SEED: u64 = 0x9e37_79b9_7f4a_7c15;

/// The 2 helpers of each key type.
pub(super) struct KeyHelpers {
    by_type: HashMap<Type, (FuncId, FuncId)>,
    /// The types in the order their helpers were declared. Each still
    /// needs its code.
    order: Vec<Type>,
}

impl KeyHelpers {
    pub(super) fn new() -> Self {
        Self {
            by_type: HashMap::new(),
            order: Vec::new(),
        }
    }
}

/// A part of a key that says what the key is.
#[derive(Clone, Copy)]
enum Leaf {
    /// A real number, with its kind.
    Real(Kind),
    /// A whole number, a `Bool` or an address of C, with its kind.
    Bits(Kind),
    Text,
    /// The number of the case of an enum.
    Case,
}

/// What a visit of the parts of a key does with each one. It gets the
/// part of each key, or for `Leaf::Case` the number of the case of each.
/// For the case of an enum it can give a flag of the machine: the parts of
/// the case are visited only when it holds.
type Visit<'v, 'g> =
    dyn FnMut(&mut Generator<'g>, Leaf, &[Value], &mut Frame) -> Option<Value> + 'v;

impl<'g> Generator<'g> {
    /// The 2 helpers that hash and compare keys of the type.
    pub(super) fn key_ids(&mut self, ty: Type) -> Result<(FuncId, FuncId), Error> {
        if let Some(found) = self.keys.by_type.get(&ty) {
            return Ok(*found);
        }
        let number = self.keys.order.len();
        let mut made = Vec::new();
        for (word, takes) in [("hash", 1), ("same", 2)] {
            let mut signature = self.module.make_signature();
            for _ in 0..takes {
                signature.params.push(AbiParam::new(types::I64));
            }
            signature.returns.push(AbiParam::new(types::I64));
            let symbol = format!("math_key_{word}_{number}");
            let id = self
                .module
                .declare_function(&symbol, Linkage::Local, &signature)
                .map_err(Error::backend)?;
            self.ids.insert(symbol.clone(), id);
            self.symbols.insert(id.as_u32(), symbol);
            made.push(id);
        }
        let pair = (made[0], made[1]);
        self.keys.by_type.insert(ty, pair);
        self.keys.order.push(ty);
        Ok(pair)
    }

    /// The address of the helper that compares 2 values of the type.
    pub(super) fn same_address(&mut self, ty: Type, frame: &mut Frame) -> Result<Value, Error> {
        let (_, same) = self.key_ids(ty)?;
        let callee = self.module.declare_func_in_func(same, frame.builder.func);
        Ok(frame.builder.ins().func_addr(types::I64, callee))
    }

    /// Makes the code of every key helper that was declared.
    pub(super) fn define_key_helpers(
        &mut self,
        builder_context: &mut FunctionBuilderContext,
    ) -> Result<(), Error> {
        for at in 0..self.keys.order.len() {
            let ty = self.keys.order[at];
            let (hash, same) = self.keys.by_type[&ty];
            for (id, takes) in [(hash, 1), (same, 2)] {
                let mut context = self.module.make_context();
                let signature = &mut context.func.signature;
                *signature = self.module.make_signature();
                for _ in 0..takes {
                    signature.params.push(AbiParam::new(types::I64));
                }
                signature.returns.push(AbiParam::new(types::I64));
                self.key_helper(&mut context.func, ty, takes == 2, builder_context);
                self.module
                    .define_function(id, &mut context)
                    .map_err(|error| refused_code(error, &context.func))?;
            }
        }
        Ok(())
    }

    /// The code of the helper that hashes a key, or with `same` the one
    /// that compares 2 keys and gives 1 when they are the same.
    fn key_helper(
        &mut self,
        code: &mut ir::Function,
        ty: Type,
        same: bool,
        builder_context: &mut FunctionBuilderContext,
    ) {
        let mut builder = FunctionBuilder::new(code, builder_context);
        let entry = builder.create_block();
        builder.append_block_params_for_function_params(entry);
        builder.switch_to_block(entry);
        builder.seal_block(entry);
        let addresses = builder.block_params(entry).to_vec();
        let mut frame = Frame::plain(builder);
        let rows: Vec<Vec<Value>> = addresses
            .iter()
            .map(|address| self.load(ty, *address, &mut frame))
            .collect();
        let answer = frame.builder.declare_var(types::I64);
        let start = if same { 1 } else { SEED.cast_signed() };
        let start = frame.builder.ins().iconst(types::I64, start);
        frame.builder.def_var(answer, start);
        let calls = &self.text;
        let (mix_real, mix_text) = (calls.mix_real, calls.mix_text);
        let (same_real, same_text) = (calls.same_real, calls.same_text);
        let (mix_bits, same_bits) = (self.number.mix_bits, self.number.same_bits);
        let mut visit =
            |generator: &mut Generator<'g>, leaf: Leaf, taken: &[Value], frame: &mut Frame| {
                let before = frame.builder.use_var(answer);
                let taken: Vec<Value> = taken
                    .iter()
                    .map(|value| match leaf {
                        Leaf::Real(Kind::F32) => frame.builder.ins().fpromote(types::F64, *value),
                        Leaf::Bits(Kind::I8 | Kind::I16 | Kind::I32) | Leaf::Case => {
                            frame.builder.ins().uextend(types::I64, *value)
                        }
                        _ => *value,
                    })
                    .collect();
                if !same {
                    let function = match leaf {
                        Leaf::Text => mix_text,
                        Leaf::Bits(_) | Leaf::Case => mix_bits,
                        Leaf::Real(_) => mix_real,
                    };
                    let after = generator.call(function, &[before, taken[0]], frame)[0];
                    frame.builder.def_var(answer, after);
                    return None;
                }
                let function = match leaf {
                    Leaf::Text => same_text,
                    Leaf::Bits(_) | Leaf::Case => same_bits,
                    Leaf::Real(_) => same_real,
                };
                let both = generator.call(function, &taken, frame)[0];
                let after = frame.builder.ins().band(before, both);
                frame.builder.def_var(answer, after);
                // The parts of 2 cases are not the same kind of thing, so
                // the ones of the case are compared only when the 2 cases
                // are one.
                matches!(leaf, Leaf::Case)
                    .then(|| frame.builder.ins().icmp_imm_u(IntCC::NotEqual, both, 0))
            };
        self.leaves(ty, 0, &rows, &mut frame, &mut visit);
        let result = frame.builder.use_var(answer);
        frame.builder.ins().return_(&[result]);
        frame.builder.finalize(self.module.target_config());
    }

    /// Visits each part of a value of the type that says what the value
    /// is, from the part `at` of each of `rows` on: each number, `Bool` and
    /// text, and of an enum the number of its case and then the parts of
    /// the case. The case shows only when the program runs, so each case
    /// has a block of its own.
    fn leaves(
        &mut self,
        ty: Type,
        at: usize,
        rows: &[Vec<Value>],
        frame: &mut Frame,
        visit: &mut Visit<'_, 'g>,
    ) {
        let program = self.program;
        let parts = |at: usize| -> Vec<Value> { rows.iter().map(|row| row[at]).collect() };
        match ty {
            Type::Real | Type::Float32 => {
                let kind = self.kinds(ty)[0];
                visit(self, Leaf::Real(kind), &parts(at), frame);
            }
            Type::Whole(_) | Type::Bool | Type::Handle(_) => {
                for (step, kind) in self.kinds(ty).into_iter().enumerate() {
                    visit(self, Leaf::Bits(kind), &parts(at + step), frame);
                }
            }
            Type::Text => {
                visit(self, Leaf::Text, &parts(at), frame);
            }
            Type::Struct(index) if program.structs[index].cases.is_empty() => {
                let mut start = at;
                for field in &program.structs[index].fields {
                    self.leaves(field.ty, start, rows, frame, visit);
                    start += self.layout(field.ty).parts.len();
                }
            }
            Type::Struct(index) => {
                let count = self.layout(ty).parts.len();
                let numbers: Vec<Value> = rows
                    .iter()
                    .map(|row| self.case_of(ty, &row[at..at + count], frame))
                    .collect();
                let guard = visit(self, Leaf::Case, &numbers, frame);
                let after = frame.builder.create_block();
                if let Some(holds) = guard {
                    let cases = frame.builder.create_block();
                    frame.builder.ins().brif(holds, cases, &[], after, &[]);
                    frame.builder.switch_to_block(cases);
                    frame.builder.seal_block(cases);
                }
                let number = numbers[0];
                for (case_at, case) in program.structs[index].cases.iter().enumerate() {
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
                    let mut start = at + case_parts(&program.structs, index, case_at).start;
                    for data in &case.data {
                        self.leaves(*data, start, rows, frame, visit);
                        start += self.layout(*data).parts.len();
                    }
                    frame.builder.ins().jump(after, &[]);
                    frame.builder.switch_to_block(next);
                    frame.builder.seal_block(next);
                }
                frame.builder.ins().jump(after, &[]);
                frame.builder.switch_to_block(after);
                frame.builder.seal_block(after);
            }
            Type::Unit
            | Type::Unknown
            | Type::Open(_)
            | Type::Meta(_)
            | Type::Args(_)
            | Type::Array(_)
            | Type::Dict(_)
            | Type::Function(_)
            | Type::Heap(_)
            | Type::Weak(_) => {}
        }
    }
}

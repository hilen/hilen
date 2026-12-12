//! The keys of a dictionary that hold a text. The runtime hashes and
//! compares a key by its bits, and the bits of a text are its address, so
//! 2 equal texts in 2 places would be 2 keys. For such a key type the build
//! makes 2 helpers: one hashes a key by its letters, the other compares 2
//! keys by them.

use std::collections::HashMap;

use cranelift::{
    codegen::ir,
    prelude::{
        AbiParam, FloatCC, FunctionBuilder, FunctionBuilderContext, InstBuilder, IntCC, Value,
        types,
    },
};
use cranelift_module::{FuncId, Linkage, Module};

use super::{Frame, Generator};
use crate::{
    error::Error,
    typed::{Type, size},
};

/// What the hash of a key starts from, the start of the runtime too.
const SEED: u64 = 0x9e37_79b9_7f4a_7c15;

/// The 2 helpers of each key type that holds a text.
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

/// A real of a key that says what the key is.
#[derive(Clone, Copy)]
enum Leaf {
    /// A real number or a `Bool`.
    Real,
    /// A real that holds bits of a whole number.
    Bits,
    Text,
    /// The number of the case of an enum.
    Case,
}

/// What a visit of the reals of a key does with each one. For the case of
/// an enum it can give a flag of the machine: the reals of the case are
/// visited only when it holds.
type Visit<'v, 'g> = dyn FnMut(&mut Generator<'g>, Leaf, usize, &mut Frame) -> Option<Value> + 'v;

impl<'g> Generator<'g> {
    /// The addresses of the helpers that hash and compare keys of the
    /// type, or 2 zeros for a key that holds no text, whose bits say all.
    pub(super) fn key_addresses(
        &mut self,
        ty: Type,
        frame: &mut Frame,
    ) -> Result<[Value; 2], Error> {
        let address = self.address();
        if !self.counted(ty) && !self.holds_whole(ty) {
            let zero = frame.builder.ins().iconst(address, 0);
            return Ok([zero, zero]);
        }
        let (hash, same) = match self.keys.by_type.get(&ty) {
            Some(found) => *found,
            None => {
                let number = self.keys.order.len();
                let mut made = Vec::new();
                for (word, takes) in [("hash", 1), ("same", 2)] {
                    let mut signature = self.module.make_signature();
                    for _ in 0..takes {
                        signature.params.push(AbiParam::new(address));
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
                pair
            }
        };
        let found = [hash, same].map(|id| {
            let callee = self.module.declare_func_in_func(id, frame.builder.func);
            frame.builder.ins().func_addr(address, callee)
        });
        Ok(found)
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
                    signature.params.push(AbiParam::new(self.address()));
                }
                signature.returns.push(AbiParam::new(types::I64));
                self.key_helper(&mut context.func, ty, takes == 2, builder_context);
                self.module
                    .define_function(id, &mut context)
                    .map_err(Error::backend)?;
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
        let reals = size(&self.program.structs, ty);
        let rows: Vec<Vec<Value>> = addresses
            .iter()
            .map(|address| self.load(*address, reals, &mut frame))
            .collect();
        let answer = frame.builder.declare_var(types::I64);
        let start = if same { 1 } else { SEED.cast_signed() };
        let start = frame.builder.ins().iconst(types::I64, start);
        frame.builder.def_var(answer, start);
        let calls = &self.text;
        let (mix_real, mix_text) = (calls.mix_real, calls.mix_text);
        let (same_real, same_text) = (calls.same_real, calls.same_text);
        let (mix_bits, same_bits) = (self.number.mix_bits, self.number.same_bits);
        let first = &rows[0];
        let mut visit =
            |generator: &mut Generator<'g>, leaf: Leaf, at: usize, frame: &mut Frame| {
                let before = frame.builder.use_var(answer);
                let mut taken: Vec<Value> = rows.iter().map(|row| row[at]).collect();
                match leaf {
                    Leaf::Text => {
                        taken = taken
                            .into_iter()
                            .map(|real| generator.pointer(real, frame))
                            .collect();
                    }
                    Leaf::Bits => {
                        taken = taken
                            .into_iter()
                            .map(|real| Generator::bits(real, frame))
                            .collect();
                    }
                    Leaf::Real | Leaf::Case => {}
                }
                if !same {
                    let function = match leaf {
                        Leaf::Text => mix_text,
                        Leaf::Bits => mix_bits,
                        Leaf::Real | Leaf::Case => mix_real,
                    };
                    let after = generator.call(function, &[before, taken[0]], frame)[0];
                    frame.builder.def_var(answer, after);
                    return None;
                }
                let function = match leaf {
                    Leaf::Text => same_text,
                    Leaf::Bits => same_bits,
                    Leaf::Real | Leaf::Case => same_real,
                };
                let both = generator.call(function, &taken, frame)[0];
                let after = frame.builder.ins().band(before, both);
                frame.builder.def_var(answer, after);
                // The reals of 2 cases are not the same kind of thing, so the
                // ones of the case are compared only when the 2 cases are one.
                matches!(leaf, Leaf::Case)
                    .then(|| frame.builder.ins().icmp_imm_u(IntCC::NotEqual, both, 0))
            };
        self.leaves(ty, 0, first, &mut frame, &mut visit);
        let result = frame.builder.use_var(answer);
        frame.builder.ins().return_(&[result]);
        frame.builder.finalize(self.module.target_config());
    }

    /// Visits each real of a value of the type that says what the value
    /// is, from the real `at` of `row` on: each number, `Bool` and text,
    /// and of an enum the number of its case and then the reals of the
    /// case. The case shows only when the program runs, so each case has a
    /// block of its own, and the reals of a bigger case are left out.
    fn leaves(
        &mut self,
        ty: Type,
        at: usize,
        row: &[Value],
        frame: &mut Frame,
        visit: &mut Visit<'_, 'g>,
    ) {
        let program = self.program;
        match ty {
            Type::Real | Type::Float32 | Type::Bool => {
                visit(self, Leaf::Real, at, frame);
            }
            Type::Handle(_) => {
                visit(self, Leaf::Bits, at, frame);
            }
            Type::Whole(whole) => {
                visit(self, Leaf::Bits, at, frame);
                if whole.wide() {
                    visit(self, Leaf::Bits, at + 1, frame);
                }
            }
            Type::Text => {
                visit(self, Leaf::Text, at, frame);
            }
            Type::Struct(index) if program.structs[index].cases.is_empty() => {
                let mut start = at + usize::from(program.structs[index].live);
                for field in &program.structs[index].fields {
                    self.leaves(field.ty, start, row, frame, visit);
                    start += size(&program.structs, field.ty);
                }
            }
            Type::Struct(index) => {
                let guard = visit(self, Leaf::Case, at, frame);
                let after = frame.builder.create_block();
                if let Some(holds) = guard {
                    let cases = frame.builder.create_block();
                    frame.builder.ins().brif(holds, cases, &[], after, &[]);
                    frame.builder.switch_to_block(cases);
                    frame.builder.seal_block(cases);
                }
                let number = row[at];
                for (case_at, case) in program.structs[index].cases.iter().enumerate() {
                    if case.data.is_empty() {
                        continue;
                    }
                    let here = frame.builder.create_block();
                    let next = frame.builder.create_block();
                    let tried = frame.builder.ins().f64const(case_at as f64);
                    let holds = frame.builder.ins().fcmp(FloatCC::Equal, number, tried);
                    frame.builder.ins().brif(holds, here, &[], next, &[]);
                    frame.builder.switch_to_block(here);
                    frame.builder.seal_block(here);
                    let mut start = at + 1;
                    for data in &case.data {
                        self.leaves(*data, start, row, frame, visit);
                        start += size(&program.structs, *data);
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

    /// A value of the type holds a whole number somewhere. The runtime
    /// compares a key as a real, where a zero with a sign is the zero
    /// without one, so such a key needs helpers that take its bits.
    fn holds_whole(&self, ty: Type) -> bool {
        match ty {
            Type::Whole(_) | Type::Handle(_) => true,
            Type::Struct(index) => {
                let item = &self.program.structs[index];
                let fields = item.fields.iter().map(|field| field.ty);
                let cases = item.cases.iter().flat_map(|case| case.data.iter().copied());
                fields.chain(cases).any(|inner| self.holds_whole(inner))
            }
            _ => false,
        }
    }
}

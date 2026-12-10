use std::collections::{HashMap, hash_map::Entry};

use cranelift::{
    codegen::ir::MemFlagsData,
    prelude::{AbiParam, FloatCC, InstBuilder, IntCC, StackSlotData, StackSlotKind, Value, types},
};
use cranelift_module::{FuncId, Linkage, Module};
use cranelift_object::ObjectModule;
use serde::{Deserialize, Serialize};

use super::{Frame, Generator, refused};
use crate::{
    error::{Error, Unit},
    typed::{CKind, Expr, Function, Place, Program, Type, c_kind, size},
};

#[derive(Default)]
pub(super) struct ForeignIds {
    pub(super) functions: HashMap<usize, FuncId>,
    pub(super) frees: HashMap<String, FuncId>,
}

/// What frees the texts of a block with no `frees` line.
const FREE: &str = "free";

/// What a link needs for the C functions a build calls.
#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct CLinks {
    pub libraries: Vec<String>,
    /// A C function of the system that the standard library does not name.
    pub unlisted: bool,
}

impl CLinks {
    pub fn add(&mut self, other: &Self) {
        for library in &other.libraries {
            if !self.libraries.contains(library) {
                self.libraries.push(library.clone());
            }
        }
        self.unlisted |= other.unlisted;
    }

    pub fn flags(&self) -> Vec<String> {
        self.libraries
            .iter()
            .map(|library| format!("-l{library}"))
            .collect()
    }
}

fn abi(kind: CKind) -> AbiParam {
    match kind {
        CKind::Real => AbiParam::new(types::F64),
        CKind::Single => AbiParam::new(types::F32),
        CKind::Whole(whole) => {
            let param = AbiParam::new(int_type(whole.bits));
            match (whole.bits < 64, whole.signed) {
                (false, _) => param,
                (true, true) => param.sext(),
                (true, false) => param.uext(),
            }
        }
        CKind::Bool => AbiParam::new(types::I8).uext(),
        CKind::Text { .. } | CKind::Handle { .. } => AbiParam::new(types::I64),
    }
}

fn int_type(bits: u8) -> types::Type {
    match bits {
        8 => types::I8,
        16 => types::I16,
        32 => types::I32,
        _ => types::I64,
    }
}

fn owned(function: &Function, kind: CKind, at: usize) -> bool {
    matches!(kind, CKind::Text { .. })
        && function
            .foreign
            .as_ref()
            .is_some_and(|foreign| !foreign.kept.get(at).copied().unwrap_or(true))
}

pub(super) fn declare(
    module: &mut ObjectModule,
    program: &Program,
    needed: &[usize],
) -> Result<(ForeignIds, CLinks), Error> {
    let mut ids = ForeignIds::default();
    let mut links = CLinks::default();
    for &index in needed {
        let function = &program.functions[index];
        let Some(foreign) = &function.foreign else {
            continue;
        };
        let mut signature = module.make_signature();
        let mut frees = false;
        let params = function.locals[..function.params].iter().enumerate();
        for (at, ty) in params {
            let kind = c_kind(&program.structs, *ty).ok_or_else(refused)?;
            if foreign.outs[at] {
                signature.params.push(AbiParam::new(types::I64));
                frees |= owned(function, kind, at);
            } else {
                signature.params.push(abi(kind));
            }
        }
        if function.result != Type::Unit {
            let kind = c_kind(&program.structs, function.result).ok_or_else(refused)?;
            signature.returns.push(abi(kind));
            frees |= owned(function, kind, function.params);
        }
        let id = module
            .declare_function(&function.symbol, Linkage::Import, &signature)
            .map_err(Error::backend)?;
        ids.functions.insert(index, id);
        if frees {
            let symbol = foreign.frees.clone().unwrap_or_else(|| FREE.to_string());
            if let Entry::Vacant(slot) = ids.frees.entry(symbol) {
                let mut signature = module.make_signature();
                signature.params.push(AbiParam::new(types::I64));
                let id = module
                    .declare_function(slot.key(), Linkage::Import, &signature)
                    .map_err(Error::backend)?;
                slot.insert(id);
            }
        }
        match &foreign.library {
            Some(library) if !links.libraries.contains(library) => {
                links.libraries.push(library.clone());
            }
            Some(_) => {}
            None => links.unlisted |= function.pos.origin.unit() != Unit::Std,
        }
    }
    Ok((ids, links))
}

impl Generator<'_> {
    pub(super) fn foreign_call(
        &mut self,
        index: usize,
        args: &[Expr],
        outs: &[Place],
        frame: &mut Frame,
    ) -> Result<Vec<Value>, Error> {
        let program = self.program;
        let function = &program.functions[index];
        let foreign = function.foreign.as_ref().ok_or_else(refused)?;
        let id = *self.foreign.functions.get(&index).ok_or_else(refused)?;
        let mut given = Vec::with_capacity(args.len());
        let mut taken = Vec::new();
        let waiting = frame.waiting.len();
        for arg in args {
            let (reals, owned) = self.operand(arg, frame)?;
            if owned {
                self.wait(arg.ty, &reals, frame);
                taken.push((arg.ty, reals.clone()));
            }
            given.push((arg.ty, reals));
        }
        frame.waiting.truncate(waiting);
        let mut values = Vec::with_capacity(function.params);
        let mut slots = Vec::new();
        let mut inputs = given.into_iter();
        for out in &foreign.outs {
            if *out {
                let slot = frame.builder.create_sized_stack_slot(StackSlotData::new(
                    StackSlotKind::ExplicitSlot,
                    8,
                    3,
                ));
                let address = frame.builder.ins().stack_addr(types::I64, slot, 0);
                let zero = frame.builder.ins().iconst(types::I64, 0);
                frame
                    .builder
                    .ins()
                    .store(MemFlagsData::trusted(), zero, address, 0);
                values.push(address);
                slots.push(address);
            } else {
                let (ty, reals) = inputs.next().ok_or_else(refused)?;
                values.push(self.c_value(ty, &reals, frame)?);
            }
        }
        let results = self.call(id, &values, frame);
        let name = &function.symbol;
        let symbol = foreign.frees.as_deref().unwrap_or(FREE);
        let free = self.foreign.frees.get(symbol).copied();
        let freer = |freed: bool| if freed { free } else { None };
        let mut places = outs.iter().zip(slots);
        for (at, out) in foreign.outs.iter().enumerate() {
            if !*out {
                continue;
            }
            let (place, address) = places.next().ok_or_else(refused)?;
            let raw = frame
                .builder
                .ins()
                .load(types::I64, MemFlagsData::trusted(), address, 0);
            let kind = c_kind(&program.structs, place.ty).ok_or_else(refused)?;
            let made = self.of_c(place.ty, raw, freer(owned(function, kind, at)), name, frame)?;
            self.set(place, &made, frame)?;
        }
        let made = match results.first() {
            Some(&raw) => {
                let kind = c_kind(&program.structs, function.result).ok_or_else(refused)?;
                let freed = freer(owned(function, kind, function.params));
                self.of_c(function.result, raw, freed, name, frame)?
            }
            None => Vec::new(),
        };
        // A text C gives back can point into a value the call took.
        for (ty, reals) in taken {
            self.release(ty, &reals, frame);
        }
        Ok(made)
    }

    fn c_value(&mut self, ty: Type, reals: &[Value], frame: &mut Frame) -> Result<Value, Error> {
        let kind = c_kind(&self.program.structs, ty).ok_or_else(refused)?;
        let (&first, second) = reals.split_first().ok_or_else(refused)?;
        Ok(match kind {
            CKind::Real => first,
            CKind::Single => frame.builder.ins().fdemote(types::F32, first),
            CKind::Whole(whole) => {
                let bits = Self::bits(first, frame);
                if whole.bits < 64 {
                    frame.builder.ins().ireduce(int_type(whole.bits), bits)
                } else {
                    bits
                }
            }
            CKind::Bool => {
                let zero = frame.builder.ins().f64const(0.0);
                frame.builder.ins().fcmp(FloatCC::NotEqual, first, zero)
            }
            CKind::Text { optional } | CKind::Handle { optional } => {
                let text = matches!(kind, CKind::Text { .. });
                let held = if optional {
                    *second.first().ok_or_else(refused)?
                } else {
                    first
                };
                let mut pointer = Self::bits(held, frame);
                if text {
                    // The bytes stand behind 3 counts of 8 bytes.
                    pointer = frame.builder.ins().iadd_imm_s(pointer, 24);
                }
                if optional {
                    // `Some` is the case 0.
                    let zero = frame.builder.ins().f64const(0.0);
                    let some = frame.builder.ins().fcmp(FloatCC::Equal, first, zero);
                    let null = frame.builder.ins().iconst(types::I64, 0);
                    pointer = frame.builder.ins().select(some, pointer, null);
                }
                pointer
            }
        })
    }

    /// `free` frees a text the program owns after its copy.
    fn of_c(
        &mut self,
        ty: Type,
        raw: Value,
        free: Option<FuncId>,
        name: &str,
        frame: &mut Frame,
    ) -> Result<Vec<Value>, Error> {
        let program = self.program;
        let kind = c_kind(&program.structs, ty).ok_or_else(refused)?;
        let one = |value: Value| Ok(vec![value]);
        match kind {
            CKind::Real => one(raw),
            CKind::Single => one(frame.builder.ins().fpromote(types::F64, raw)),
            CKind::Whole(whole) => {
                let bits = match (whole.bits < 64, whole.signed) {
                    (false, _) => raw,
                    (true, true) => frame.builder.ins().sextend(types::I64, raw),
                    (true, false) => frame.builder.ins().uextend(types::I64, raw),
                };
                one(Self::slot(bits, frame))
            }
            CKind::Bool => {
                let set = frame.builder.ins().icmp_imm_s(IntCC::NotEqual, raw, 0);
                let yes = frame.builder.ins().f64const(1.0);
                let no = frame.builder.ins().f64const(0.0);
                one(frame.builder.ins().select(set, yes, no))
            }
            CKind::Text { optional } | CKind::Handle { optional } => {
                let held = if matches!(kind, CKind::Text { .. }) {
                    let copy = self.call(self.text.of_c, &[raw], frame);
                    let copy = *copy.first().ok_or_else(refused)?;
                    if let Some(free) = free {
                        self.call(free, &[raw], frame);
                    }
                    copy
                } else {
                    raw
                };
                let null = frame.builder.ins().icmp_imm_s(IntCC::Equal, held, 0);
                let bits = Self::slot(held, frame);
                if !optional {
                    let message = format!(
                        "the C function `{name}` gave NULL, and its head has no `?` for it"
                    );
                    self.fail_if(null, &message, frame)?;
                    return one(bits);
                }
                let some = frame.builder.ins().f64const(0.0);
                let none = frame.builder.ins().f64const(1.0);
                let case = frame.builder.ins().select(null, none, some);
                let mut row = vec![case, bits];
                let zero = frame.builder.ins().f64const(0.0);
                row.resize(size(&program.structs, ty).max(2), zero);
                Ok(row)
            }
        }
    }
}

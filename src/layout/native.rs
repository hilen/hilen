use std::{collections::HashMap, ops::Range};

use super::Cases;
use crate::{
    ast::OPTION,
    check::slots::Slots,
    error::Unit,
    typed::{Struct, Type},
};

include!(concat!(env!("OUT_DIR"), "/layout.rs"));

#[repr(C)]
struct LayoutNode {
    kind: LayoutKind,
    live: bool,
    optional: bool,
    bits: i64,
    cases: i64,
    variant: i64,
    end: i64,
    shared: i64,
}

#[repr(C)]
struct ValueLayout {
    parts: i64,
    fields: i64,
    first: i64,
    end: i64,
    none: i64,
    spare: i64,
    remaining: i64,
}

unsafe extern "C" {
    fn hilen_fn_compiler_value_layout(nodes: Slots<LayoutNode>, selected: i64) -> ValueLayout;
    fn hilen_fn_compiler_tag_bits(cases: i64) -> i64;
}

fn optional(item: &Struct) -> bool {
    item.unit == Unit::Std && item.name == OPTION
}

impl LayoutNode {
    fn new(ty: Type, variant: i64) -> Self {
        use LayoutKind::*;
        let kind = match ty {
            Type::Real | Type::Float32 => RealNumber,
            Type::Whole(_) => WholeNumber,
            Type::Bool => Boolean,
            Type::Text => TextValue,
            Type::Array(_) => ArrayValue,
            Type::Dict(_) => DictionaryValue,
            Type::Function(_) => FunctionValue,
            Type::Heap(_) => HeapValue,
            Type::Handle(_) => HandleValue,
            Type::Weak(_) => WeakValue,
            Type::Struct(_) => Structure,
            Type::Unit | Type::Unknown | Type::Open(_) | Type::Meta(_) | Type::Args(_) => NoValue,
        };
        let bits = match ty {
            Type::Whole(whole) => i64::from(whole.bits),
            _ => 0,
        };
        Self { kind, live: false, optional: false, bits, cases: 0, variant, end: 1, shared: -1 }
    }

    fn append(
        nodes: &mut Vec<Self>,
        seen: &mut HashMap<usize, usize>,
        structs: &[Struct],
        ty: Type,
        variant: i64,
    ) {
        let at = nodes.len();
        nodes.push(Self::new(ty, variant));
        if let Type::Struct(owner) = ty {
            if let Some(&first) = seen.get(&owner) {
                nodes[first].shared = first as i64;
                nodes[at].shared = first as i64;
                nodes[at].end = (at + 1) as i64;
                return;
            }
            let item = &structs[owner];
            nodes[at].cases = item.cases.len() as i64;
            nodes[at].live = item.live;
            nodes[at].optional = optional(item);
            if item.cases.is_empty() {
                for field in &item.fields {
                    Self::append(nodes, seen, structs, field.ty, -1);
                }
            } else {
                for (index, case) in item.cases.iter().enumerate() {
                    for &value in &case.data {
                        Self::append(nodes, seen, structs, value, index as i64);
                    }
                }
            }
            if at != 0 {
                seen.insert(owner, at);
            }
        }
        nodes[at].end = nodes.len() as i64;
    }
}

fn layout(structs: &[Struct], ty: Type, selected: i64) -> ValueLayout {
    let mut nodes = Vec::new();
    let root;
    let values = if matches!(ty, Type::Struct(_)) {
        LayoutNode::append(&mut nodes, &mut HashMap::new(), structs, ty, -1);
        nodes.as_slice()
    } else {
        root = [LayoutNode::new(ty, -1)];
        &root
    };
    unsafe { hilen_fn_compiler_value_layout(Slots::view(values), selected) }
}

pub fn tag_bits(cases: usize) -> u8 {
    unsafe { hilen_fn_compiler_tag_bits(cases as i64) as u8 }
}

pub fn cases(structs: &[Struct], owner: usize) -> Cases {
    if !optional(&structs[owner]) {
        return Cases::Tagged;
    }
    let none = layout(structs, Type::Struct(owner), -1).none;
    match u64::try_from(none) {
        Ok(value) => Cases::Spare { part: 0, value },
        Err(_) => Cases::Tagged,
    }
}

pub fn count(structs: &[Struct], ty: Type) -> usize {
    layout(structs, ty, -1).parts as usize
}

pub fn case_parts(structs: &[Struct], owner: usize, case: usize) -> Range<usize> {
    let result = layout(structs, Type::Struct(owner), case as i64);
    result.first as usize..result.end as usize
}

pub fn live_part(structs: &[Struct], owner: usize) -> usize {
    layout(structs, Type::Struct(owner), -1).fields as usize
}

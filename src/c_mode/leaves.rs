//! The parts of a value that say what it is, which the hash of a key and the
//! compare of 2 keys go through one by one. A text there is the address of
//! the text in the key.

use super::{
    Writer,
    emit::{Frame, Node},
    texts::view_of,
};
use crate::{layout::count, typed::Type};

impl Writer<'_> {
    /// Visits each part of a value of the type that says what the value
    /// is, for a hash or with `same` a compare of 2 values: each number,
    /// `Bool` and text, and of an enum the number of its case and then the
    /// values of the case, which only that case has.
    pub(super) fn leaves(&mut self, ty: Type, values: &[String], same: bool, f: &mut Frame) {
        let program = self.program;
        let visit = |f: &mut Frame, leaf: Leaf, parts: Vec<String>| match (same, leaf) {
            (false, Leaf::Text) => {
                let text = view_of(&parts[0], f);
                f.line(format!("hash = hilen_hash_text(hash, {text});"));
            }
            (false, Leaf::Real) => f.line(format!("hash = hilen_hash_double(hash, {});", parts[0])),
            (false, Leaf::Bits) => f.line(format!("hash = hilen_hash_bits(hash, {});", parts[0])),
            (true, Leaf::Text) => {
                let (one, other) = (view_of(&parts[0], f), view_of(&parts[1], f));
                f.line(format!("same &= Text_eq({one}, {other});"));
            }
            (true, Leaf::Real) => f.line(format!(
                "same &= hilen_eq_double({}, {});",
                parts[0], parts[1]
            )),
            (true, Leaf::Bits) => f.line(format!(
                "same &= hilen_eq_bits({}, {});",
                parts[0], parts[1]
            )),
        };
        match ty {
            Type::Real => visit(f, Leaf::Real, values.to_vec()),
            Type::Float32 => visit(
                f,
                Leaf::Real,
                values
                    .iter()
                    .map(|value| format!("(double){value}"))
                    .collect(),
            ),
            Type::Whole(_) | Type::Bool | Type::Handle(_) => {
                if count(&program.structs, ty) == 2 {
                    visit(
                        f,
                        Leaf::Bits,
                        values
                            .iter()
                            .map(|value| format!("(uint64_t){value}"))
                            .collect(),
                    );
                    visit(
                        f,
                        Leaf::Bits,
                        values
                            .iter()
                            .map(|value| format!("(uint64_t)({value} >> 64)"))
                            .collect(),
                    );
                    return;
                }
                let bits = match ty {
                    Type::Whole(whole) => whole.bits,
                    Type::Bool => 8,
                    _ => 64,
                };
                let zero_extended = match bits {
                    8 => "(uint64_t)(uint8_t)",
                    16 => "(uint64_t)(uint16_t)",
                    32 => "(uint64_t)(uint32_t)",
                    _ => "(uint64_t)",
                };
                let extra = if matches!(ty, Type::Handle(_)) {
                    "(uintptr_t)"
                } else {
                    ""
                };
                visit(
                    f,
                    Leaf::Bits,
                    values
                        .iter()
                        .map(|value| format!("{zero_extended}{extra}{value}"))
                        .collect(),
                );
            }
            Type::Text => visit(f, Leaf::Text, values.to_vec()),
            // A struct with its own `==` says itself what is the same, and
            // its `hash` goes with it.
            Type::Struct(index) if program.structs[index].same.is_some() => {
                if same {
                    if let Some(call) =
                        self.operator_call(ty, |item| item.same, &values[0], Some(&values[1]))
                    {
                        f.line(format!("same &= {call};"));
                    }
                } else if let Some(call) =
                    self.operator_call(ty, |item| item.hash, &values[0], None)
                {
                    f.line(format!("hash = hilen_hash_bits(hash, {call});"));
                }
            }
            Type::Struct(index) if program.structs[index].cases.is_empty() => {
                for (at, field) in program.structs[index].fields.iter().enumerate() {
                    let field = field.ty;
                    let name = self.field_name(index, at).to_string();
                    let parts: Vec<String> = values
                        .iter()
                        .map(|value| format!("{value}.{name}"))
                        .collect();
                    self.leaves(field, &parts, same, f);
                }
            }
            Type::Struct(index) => {
                let numbers: Vec<String> = values
                    .iter()
                    .map(|value| format!("(uint64_t){}", self.case_of(ty, value)))
                    .collect();
                visit(f, Leaf::Bits, numbers);
                let cases = &program.structs[index].cases;
                let mut arms = Vec::new();
                for (case_at, case) in cases.iter().enumerate() {
                    if case.data.is_empty() {
                        continue;
                    }
                    f.open();
                    for (data_at, data) in case.data.iter().enumerate() {
                        let path = self.case_value(ty, case_at, data_at);
                        let parts: Vec<String> = values
                            .iter()
                            .map(|value| format!("{value}{path}"))
                            .collect();
                        self.leaves(*data, &parts, same, f);
                    }
                    let inside = f.close();
                    let head = if arms.is_empty() { "if" } else { "else if" };
                    arms.push((
                        format!("{head} ({})", self.is_case(ty, &values[0], case_at)),
                        inside,
                    ));
                }
                if arms.is_empty() {
                    return;
                }
                // The values of 2 cases are not the same kind of thing, so
                // the ones of the case are compared only when the 2 cases
                // are one.
                if same {
                    let joined = join_arms(arms);
                    f.nest(vec![("if (same)".to_string(), joined)]);
                } else {
                    f.extend(join_arms(arms));
                }
            }
            _ => {}
        }
    }
}

/// A part of a key that says what the key is.
#[derive(Clone, Copy)]
enum Leaf {
    Real,
    /// A whole number, a `Bool`, an address of C or the case of an enum.
    Bits,
    Text,
}

/// The arms of a chain of `if` and `else if` as 1 statement.
fn join_arms(arms: Vec<(String, Vec<Node>)>) -> Vec<Node> {
    vec![Node::Nest {
        arms,
        effect: super::emit::Effect::default(),
        mark: None,
        end: None,
    }]
}

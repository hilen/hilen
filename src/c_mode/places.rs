//! The places a statement gives a new value: a local, a field inside it, an
//! element or the value of a key of a list there, and the value of a heap
//! there. And heaps and `Weak` values, whose block the standard library holds:
//! each use reads the value where it is in the block, after the checks a use
//! needs.

use std::ops::Range;

use super::{
    Writer,
    emit::{CExpr, Effect, Frame, member, pointer},
    types::ADDRESS_SOME,
    value::{Way, refused},
};
use crate::{
    error::Error,
    typed::{Expr, ExprKind, Inside, Place, Type, heap::HeapOp},
};

/// The value a place is in and the path of each field of the place there,
/// like the fields of the parent at the start of a child struct.
type Spread = (String, Vec<(String, String)>);

/// Where the value of a place is: a local of Math or a field of one, or
/// memory of a list or a heap. `block` is the last heap on the way, whose
/// value the place is in.
pub(super) struct Spot {
    /// The C of the place, or of the value it holds when the place is
    /// several fields.
    read: String,
    /// Where the fields of the place are, when the place is several fields.
    spread: Option<Spread>,
    /// The C type of the value of the place.
    c_type: String,
    local: Option<usize>,
    block: Option<String>,
}

impl Spot {
    /// The C of the place, to read it or, for 1 value of C, to write it.
    pub(super) fn text(&self) -> &str {
        &self.read
    }

    pub(super) fn memory(&self) -> bool {
        self.local.is_none()
    }

    /// The local of Math the place is in, None for memory.
    pub(super) fn local(&self) -> Option<usize> {
        self.local
    }

    /// The heap whose value the place is in.
    pub(super) fn block(&self) -> Option<&str> {
        self.block.as_deref()
    }

    /// The place is several fields, so it is no value of C.
    pub(super) fn spread(&self) -> bool {
        self.spread.is_some()
    }

    /// The C type of the value of the place.
    pub(super) fn c_type(&self) -> &str {
        &self.c_type
    }
}

impl Writer<'_> {
    /// The spot of the parts `reals` of the value `base` of the type `ty`,
    /// which holds a value of the type `target`.
    fn spot_in(
        &self,
        ty: Type,
        base: &str,
        reals: Range<usize>,
        target: Type,
    ) -> (String, Option<Spread>) {
        let read = self.part_text(ty, base, reals.clone(), target);
        let spread = self
            .spread(ty, reals, target)
            .map(|fields| (base.to_string(), fields));
        (read, spread)
    }

    /// The spot of a place, ready for a change. `adds` says the change is
    /// a new value for it, so a missing key of a dictionary is added.
    pub(super) fn reach(
        &mut self,
        place: &Place,
        adds: bool,
        f: &mut Frame,
    ) -> Result<Spot, Error> {
        let local_type = f.types[place.local];
        let local_name = f.locals[place.local].clone();
        if place.hops.is_empty() {
            let (read, spread) =
                self.spot_in(local_type, &local_name, place.reals.clone(), place.ty);
            return Ok(Spot {
                read,
                spread,
                c_type: self.c_type(place.ty),
                local: Some(place.local),
                block: None,
            });
        }
        let path = self.path(local_type, place.reals.clone(), None);
        // The C of the place that holds the address of the list or the heap
        // of the next hop.
        let mut holder = member(&local_name, &path);
        let mut block = None;
        for (at, hop) in place.hops.iter().enumerate() {
            let last = at + 1 == place.hops.len();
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
                    let heap = f.temp("Heap *", "heap", &holder, false).text;
                    let address = self.block_value(&heap, way, true, *value, f);
                    block = Some(heap);
                    address
                }
                Inside::Element(_) | Inside::Value(_) => {
                    let list_type = self.list_type(&hop.into, hop.of)?;
                    let adds = last && adds && hop.whole;
                    self.in_list(&holder, list_type, &hop.into, hop.of, adds, f)?
                }
            };
            let value = format!("(*{found})");
            if last {
                let (read, spread) = self.spot_in(hop.of, &value, hop.reals.clone(), place.ty);
                return Ok(Spot {
                    read,
                    spread,
                    c_type: self.c_type(place.ty),
                    local: None,
                    block,
                });
            }
            holder = format!("{value}{}", self.path(hop.of, hop.reals.clone(), None));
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

    /// The address of the element or the value of a key a hop goes to in
    /// the list `list` of the type `ty`, whose values are of the type `of`.
    /// `adds` marks a write of the whole value: a missing key is added,
    /// which can move the list, so the standard library takes the address
    /// of the place that holds it.
    fn in_list(
        &mut self,
        list: &str,
        ty: Type,
        into: &Inside,
        of: Type,
        adds: bool,
        f: &mut Frame,
    ) -> Result<String, Error> {
        match into {
            // A write of an element goes through `[ ]=` of the array.
            Inside::Element(index) if adds => {
                let at = self.index(index, f)?;
                let table = self.table(ty);
                let c_type = pointer(&self.c_type(of));
                Ok(f.element(
                    &c_type,
                    "at",
                    &format!("Array_index_mut(&{list}, {at}, &{table})"),
                    false,
                )
                .text)
            }
            Inside::Element(index) => self.in_list_at(ty, &CExpr::fixed(list), index, of, f),
            Inside::Value(key_expr) if adds => {
                let key = self.value(key_expr, f)?;
                let key = self.in_memory(key_expr.ty, key, f);
                let table = self.table(ty);
                let c_type = pointer(&self.c_type(of));
                Ok(f.temp(
                    &c_type,
                    "slot",
                    &format!("Dictionary_index_mut(&{list}, &{key}, &{table})"),
                    true,
                )
                .text)
            }
            Inside::Value(key_expr) => self.in_list_at(ty, &CExpr::fixed(list), key_expr, of, f),
            Inside::Heap { .. } => Err(refused()),
        }
    }

    /// Gives a spot a new value, which it takes over. A spot of several
    /// fields gets each field of the value.
    pub(super) fn write_spot(&mut self, spot: &Spot, value: &str, f: &mut Frame) {
        let lines = match &spot.spread {
            None => vec![format!("{} = {value};", spot.read)],
            Some((base, fields)) => {
                let value = if CExpr::fixed(value).is_place() {
                    value.to_string()
                } else {
                    f.temp(&spot.c_type, "whole", value, true).text
                };
                fields
                    .iter()
                    .map(|(field, path)| format!("{} = {value}.{field};", member(base, path)))
                    .collect()
            }
        };
        for line in lines {
            match spot.local {
                Some(local) => f.assign(local, line),
                None => f.line_with(
                    line,
                    Effect {
                        writes: Vec::new(),
                        memory: true,
                    },
                ),
            }
        }
    }

    /// Gives a place a new value, which it takes over. The old value is
    /// dropped.
    pub(super) fn set(&mut self, place: &Place, value: CExpr, f: &mut Frame) -> Result<(), Error> {
        self.give(place, value, true, f)
    }

    /// The `Set` of a statement. The first value of a local drops nothing.
    pub(super) fn set_step(
        &mut self,
        place: &Place,
        value: CExpr,
        first: bool,
        f: &mut Frame,
    ) -> Result<(), Error> {
        self.give(place, value, !first, f)
    }

    fn give(
        &mut self,
        place: &Place,
        value: CExpr,
        drop_old: bool,
        f: &mut Frame,
    ) -> Result<(), Error> {
        let held = f.hold(value, self.c_type(place.ty));
        let spot = self.reach(place, true, f)?;
        if drop_old && self.counted(place.ty) && !super::body::lent_local(place, f) {
            let old = spot.text().to_string();
            self.release(place.ty, &old, f);
        }
        let value = f.settle_one(held);
        if place.ty == Type::Unit || value.is_empty() {
            return Ok(());
        }
        self.write_spot(&spot, &value, f);
        Ok(())
    }

    /// A C local that holds a value, whose address the standard library takes.
    pub(super) fn in_memory(&mut self, ty: Type, value: CExpr, f: &mut Frame) -> String {
        if value.is_place() && value.reads.is_empty() && !value.memory {
            return value.text;
        }
        let c_type = self.c_type(ty);
        f.temp(&c_type, "key", &value.text, false).text
    }

    /// The C of a heap operation, of the type of `expr`.
    pub(super) fn heap_op(
        &mut self,
        op: &HeapOp,
        expr: &Expr,
        f: &mut Frame,
    ) -> Result<CExpr, Error> {
        match op {
            HeapOp::Move { local, reals } => {
                if expr.ty == Type::Unit {
                    return Ok(CExpr::none());
                }
                let place = Place {
                    local: *local,
                    reals: reals.clone(),
                    hops: Vec::new(),
                    ty: expr.ty,
                };
                let spot = self.reach(&place, false, f)?;
                let c_type = self.c_type(expr.ty);
                let moved = f.temp(&c_type, "moved", spot.text(), false);
                self.write_spot(&spot, &self.zero(expr.ty), f);
                Ok(moved)
            }
            HeapOp::Get(base) => {
                let (held, owned) = self.operand(base, f)?;
                let held = self.fixed(held, base.ty, "weak", f);
                let Type::Weak(at) = base.ty else {
                    return Err(refused());
                };
                let inner = self.program.heaps[at];
                let found = self.weak_get(&held.text, inner, expr.ty, f);
                let found = self.cloned(expr.ty, found, f);
                self.done_with(base.ty, &held.text, owned, f);
                Ok(found)
            }
            HeapOp::Deref { base, weak } => {
                if let Some(read) = self.borrowed(expr, f)? {
                    return Ok(self.cloned(expr.ty, read, f));
                }
                // The heap is made right here and dropped after the read.
                let held = self.value(base, f)?;
                let held = self.fixed(held, base.ty, "heap", f);
                let way = if *weak { Way::Weak } else { Way::Owner };
                let address = self.block_value(&held.text, way, false, expr.ty, f);
                let read = CExpr {
                    text: format!("(*{address})"),
                    reads: Vec::new(),
                    memory: true,
                };
                let read = self.cloned(expr.ty, read, f);
                let read = self.fixed(read, expr.ty, "value", f);
                self.release(base.ty, &held.text, f);
                Ok(read)
            }
        }
    }

    /// The address of the value in the block `block`, after the checks
    /// of `block_checks`.
    pub(super) fn block_value(
        &mut self,
        block: &str,
        way: Way,
        change: bool,
        ty: Type,
        f: &mut Frame,
    ) -> String {
        self.block_checks(block, way, change, ty, f);
        let c_type = pointer(&self.c_type(ty));
        format!("({c_type}){block}->value")
    }

    /// The checks a use of the value in the block `block` needs: a `Weak`
    /// stops the program when it is empty or its value is gone, the `!` of
    /// an optional heap when it is `None`, any use when a changing method
    /// holds the value, and a change when other code works inside the
    /// value. `ty` is the type of the value, which the message names.
    fn block_checks(&mut self, block: &str, way: Way, change: bool, ty: Type, f: &mut Frame) {
        if let Way::Unwrapped(message) = way {
            f.open();
            f.call("math_print_error_begin();");
            self.write_text(&format!("{message}`None`\n"), f);
            f.call("math_expect_failed();");
            let none = f.close();
            f.nest(vec![(format!("if ({block} == nullptr)"), none)]);
        }
        let mut bad = Vec::new();
        if let Way::Weak = way {
            bad.push(format!("{block} == nullptr"));
            bad.push(format!("{block}->live == 0"));
        }
        bad.push(format!("{block}->moved != 0"));
        if change {
            bad.push(format!("{block}->busy != 0"));
        }
        let name = c_string(&self.program.written(ty));
        f.line(format!(
            "if ({}) Heap_stop({block}, {name});",
            bad.join(" || ")
        ));
    }

    /// The block of the heap whose value a value is read in, the innermost
    /// one. None for a value read in no heap.
    pub(super) fn held_block(
        &mut self,
        expr: &Expr,
        f: &mut Frame,
    ) -> Result<Option<String>, Error> {
        match &expr.kind {
            ExprKind::Part { base, .. }
            | ExprKind::Element { base, .. }
            | ExprKind::Unwrap { value: base, .. } => self.held_block(base, f),
            ExprKind::Heap(HeapOp::Deref { base, .. } | HeapOp::Get(base)) => {
                let Some(held) = self.borrowed(base, f)? else {
                    return Ok(None);
                };
                Ok(Some(held.text))
            }
            _ => Ok(None),
        }
    }

    /// `w.get` of the `Weak` `block`, an optional value of the type `ty`:
    /// `Some` with the value of the type `inner` it points to, read where
    /// it is, or `None`.
    pub(super) fn weak_get(&mut self, block: &str, inner: Type, ty: Type, f: &mut Frame) -> CExpr {
        let c_type = self.c_type(ty);
        let found = f.slot(&c_type, "found", &self.zero_init(ty));
        let address = f.temp("Option", "address", &format!("Weak_get({block})"), false);
        f.open();
        self.block_checks(block, Way::Owner, false, inner, f);
        let value = pointer(&self.c_type(inner));
        let some = self.variant(ty, 0, &[format!("(*({value}){}.value)", address.text)]);
        f.line(format!("{found} = {some};"));
        let there = f.close();
        f.open();
        let none = self.variant(ty, 1, &[]);
        f.line(format!("{found} = {none};"));
        let gone = f.close();
        f.nest(vec![
            (
                format!("if ({}.tag == {ADDRESS_SOME})", address.text),
                there,
            ),
            ("else".to_string(), gone),
        ]);
        CExpr::fixed(found)
    }
}

/// A text as a string of C, in quotes. A letter beyond ASCII stays as
/// its bytes of UTF-8, which a C compiler takes in a string.
pub(super) fn c_string(text: &str) -> String {
    let mut out = String::with_capacity(text.len() + 2);
    out.push('"');
    let mut last_question = false;
    for letter in text.chars() {
        match letter {
            '"' => out.push_str("\\\""),
            '\\' => out.push_str("\\\\"),
            '\n' => out.push_str("\\n"),
            '\t' => out.push_str("\\t"),
            '\r' => out.push_str("\\r"),
            // `??` starts a trigraph in some C.
            '?' if last_question => out.push_str("\\?"),
            ' '..='~' => out.push(letter),
            _ if u32::from(letter) < 0x20 || letter == '\u{7f}' => {
                out.push_str(&format!("\\{:03o}", u32::from(letter)));
            }
            _ => out.push(letter),
        }
        last_question = letter == '?';
    }
    out.push('"');
    out
}

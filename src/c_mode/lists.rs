//! Arrays and dictionaries. A value of either is a list of the standard
//! library: the address of its elements, the count and the capacity. Each list
//! type has a table, which tells the standard library the bytes of an element
//! and the functions that copy and drop one. A call that changes a list takes
//! the address of its place.

use super::{
    Writer,
    emit::{CExpr, Frame, pointer},
    value::refused,
};
use crate::{
    error::Error,
    typed::{Expr, Type},
};

impl Writer<'_> {
    /// An array value: the elements are computed, then put into a new list.
    pub(super) fn array(
        &mut self,
        elements: &[Expr],
        ty: Type,
        f: &mut Frame,
    ) -> Result<CExpr, Error> {
        let Type::Array(at) = ty else {
            return Err(refused());
        };
        let element = self.program.arrays[at];
        let mut held = Vec::with_capacity(elements.len());
        let waiting = f.waiting.len();
        for expr in elements {
            let value = self.value(expr, f)?;
            self.wait(element, &value, f);
            held.push(f.hold(value, self.c_type(element)));
        }
        f.waiting.truncate(waiting);
        let values = f.settle(held);
        let table = self.table(ty);
        let list = f.temp(
            "Array",
            "list",
            &format!("Array_new({}, &{table})", values.len()),
            true,
        );
        let c_type = pointer(&self.c_type(element));
        for (at, value) in values.iter().enumerate() {
            if element == Type::Unit {
                continue;
            }
            f.line(format!("(({c_type}){}.data)[{at}] = {value};", list.text));
        }
        Ok(list)
    }

    /// A dictionary value: the keys and the values are computed, then put
    /// into a new list.
    pub(super) fn dict(
        &mut self,
        entries: &[(Expr, Expr)],
        ty: Type,
        f: &mut Frame,
    ) -> Result<CExpr, Error> {
        let Type::Dict(at) = ty else {
            return Err(refused());
        };
        let (key, value) = self.program.dicts[at];
        let mut held = Vec::with_capacity(entries.len() * 2);
        let waiting = f.waiting.len();
        for (key_expr, value_expr) in entries {
            let computed = self.value(key_expr, f)?;
            self.wait(key, &computed, f);
            held.push(f.hold(computed, self.c_type(key)));
            let computed = self.value(value_expr, f)?;
            self.wait(value, &computed, f);
            held.push(f.hold(computed, self.c_type(value)));
        }
        f.waiting.truncate(waiting);
        let values = f.settle(held);
        let table = self.table(ty);
        let list = f.temp(
            "Dictionary",
            "dict",
            &format!("Dictionary_new({}, &{table})", entries.len()),
            true,
        );
        for pair in values.chunks(2) {
            let [key_value, value_value] = pair else {
                continue;
            };
            let placed = self.in_memory(key, CExpr::fixed(key_value.clone()), f);
            let held = self.in_memory(value, CExpr::fixed(value_value.clone()), f);
            f.call(format!(
                "Dictionary_put(&{}, &{placed}, &{held}, &{table});",
                list.text
            ));
        }
        Ok(list)
    }

    /// The element of an array at an index, or the value of a key of a
    /// dictionary, as a copy of its own.
    pub(super) fn item(
        &mut self,
        base: &Expr,
        index: &Expr,
        ty: Type,
        f: &mut Frame,
    ) -> Result<CExpr, Error> {
        let (list, owned) = self.operand(base, f)?;
        let list = if owned {
            self.fixed(list, base.ty, "list", f)
        } else {
            list
        };
        let waiting = f.waiting.len();
        if owned {
            self.wait(base.ty, &list, f);
        }
        let found = self.in_list_at(base.ty, &list, index, ty, f)?;
        f.waiting.truncate(waiting);
        let read = CExpr {
            text: format!("(*{found})"),
            reads: Vec::new(),
            memory: true,
        };
        let read = if owned && self.counted(ty) {
            let item = f.temp(&self.c_type(ty), "item", &read.text, true);
            f.call(format!("{} = {};", read.text, self.zero(ty)));
            item
        } else {
            let read = self.cloned(ty, read, f);
            self.fixed(read, ty, "item", f)
        };
        self.done_with(base.ty, &list.text, owned, f);
        Ok(read)
    }

    /// The address of the element at an index of the array `list` of the
    /// type `ty`, or of the value of a key of a dictionary, which has to be
    /// there. `of` is the type of the element or the value.
    pub(super) fn in_list_at(
        &mut self,
        ty: Type,
        list: &CExpr,
        index: &Expr,
        of: Type,
        f: &mut Frame,
    ) -> Result<String, Error> {
        let table = self.table(ty);
        let c_type = pointer(&self.c_type(of));
        let held = f.hold(list.clone(), self.c_type(ty));
        Ok(match ty {
            Type::Array(_) => {
                let at = self.index(index, f)?;
                let list = f.settle_one(held);
                let list = self.address(ty, &CExpr::fixed(list), f);
                f.element(
                    &c_type,
                    "at",
                    &format!("Array_index({list}, {at}, &{table})"),
                    true,
                )
                .text
            }
            _ => {
                let (key, owned) = self.operand(index, f)?;
                let key = if owned {
                    self.fixed(key, index.ty, "key", f)
                } else {
                    key
                };
                let placed = self.in_memory(index.ty, key.clone(), f);
                let list = f.settle_one(held);
                let list = self.address(ty, &CExpr::fixed(list), f);
                let found = f
                    .element(
                        &c_type,
                        "at",
                        &format!("Dictionary_index({list}, &{placed}, &{table})"),
                        true,
                    )
                    .text;
                self.done_with(index.ty, &key.text, owned, f);
                found
            }
        })
    }
}

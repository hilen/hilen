//! The table of each list type, which the standard library reads: the
//! sizes of an element and of a slot, and the functions that copy, drop
//! and write an element where it stands.

use super::{
    Writer,
    emit::{Out, declare},
    helpers::{Kind, TABLE},
    types::list_class,
};
use crate::typed::Type;

impl Writer<'_> {
    /// The function a table names to drop an element of the type where it
    /// stands: one of the standard library, the drop of a struct, or
    /// nullptr when the element holds nothing to drop.
    pub(super) fn in_place_drop(&mut self, ty: Type) -> String {
        if !self.counted(ty) {
            return "nullptr".to_string();
        }
        match ty {
            Type::Text => "Text_drop_callback".to_string(),
            Type::Array(_) => "Array_drop_callback".to_string(),
            Type::Dict(_) => "Dictionary_drop_callback".to_string(),
            Type::Heap(_) => "Heap_drop_callback".to_string(),
            Type::Weak(_) => "Weak_drop_callback".to_string(),
            Type::Function(_) => "hilen_closure_drop_callback".to_string(),
            _ => self.callback(Kind::Drop(ty)),
        }
    }

    /// The function a table names to copy an element of the type where it
    /// stands, like `in_place_drop`. A struct that runs a `drop` and has no
    /// `clone` is never copied, like a heap.
    pub(super) fn in_place_clone(&mut self, ty: Type) -> String {
        if !self.counted(ty) {
            return "nullptr".to_string();
        }
        match ty {
            Type::Text => "Text_clone_callback".to_string(),
            Type::Array(_) => "Array_clone_callback".to_string(),
            Type::Dict(_) => "Dictionary_clone_callback".to_string(),
            Type::Heap(_) => "Heap_clone_callback".to_string(),
            Type::Weak(_) => "Weak_copy_callback".to_string(),
            Type::Function(_) => "hilen_closure_clone_callback".to_string(),
            Type::Struct(index)
                if self.program.structs[index].drop.is_some()
                    && self.program.structs[index].copy.is_none() =>
            {
                "Heap_clone_callback".to_string()
            }
            _ => self.callback(Kind::Clone(ty)),
        }
    }

    /// The table a table of elements of the type passes to their
    /// functions: the one of the elements of a list or a dictionary, or of
    /// the value of a heap. None for any other type.
    pub(super) fn inner_table(&mut self, ty: Type) -> Option<String> {
        match ty {
            Type::Array(_) | Type::Dict(_) => Some(self.table(ty)),
            Type::Heap(at) => Some(self.table_of(None, self.program.heaps[at])),
            _ => None,
        }
    }

    /// The table of the array or dictionary type `ty`.
    pub(super) fn table(&mut self, ty: Type) -> String {
        let (key, value) = self.list_parts(ty);
        self.table_of(key, value)
    }

    /// The key and the value type of the array or dictionary type `ty`.
    fn list_parts(&self, ty: Type) -> (Option<Type>, Type) {
        match ty {
            Type::Array(at) => (None, self.program.arrays[at]),
            Type::Dict(at) => {
                let (key, value) = self.program.dicts[at];
                (Some(key), value)
            }
            _ => (None, Type::Unit),
        }
    }

    /// The table of the array or dictionary type `ty` with the functions
    /// that write its elements, for a `print` of it.
    pub(super) fn written_table(&mut self, ty: Type) -> String {
        let name = self.table(ty);
        if self.helpers.writes.insert(name.clone()) {
            let (key, value) = self.list_parts(ty);
            self.in_place_write(value);
            if let Some(key) = key {
                self.in_place_write(key);
            }
        }
        name
    }

    /// The function a table names to write an element of the type where
    /// it stands: one of the standard library, or the writer of the type.
    pub(super) fn in_place_write(&mut self, ty: Type) -> String {
        match ty {
            Type::Whole(whole) => {
                let sign = if whole.signed { "int" } else { "uint" };
                format!("hilen_write_{sign}{}_callback", whole.bits)
            }
            Type::Real => "hilen_write_double_callback".to_string(),
            Type::Float32 => "hilen_write_float_callback".to_string(),
            Type::Bool => "hilen_write_bool_callback".to_string(),
            Type::Text => "hilen_write_text_callback".to_string(),
            Type::Array(_) | Type::Dict(_) => {
                self.written_table(ty);
                format!("{}_write_callback", list_class(ty))
            }
            _ => self.callback(Kind::Write(ty)),
        }
    }

    /// The C type of a value of the type, None for a type with no bytes.
    fn sized(&self, ty: Type) -> Option<String> {
        let c = self.c_type(ty);
        (c != "void").then_some(c)
    }

    /// The table of a list of values of the type `value`, with a key of
    /// the type `key` for a dictionary.
    pub(super) fn table_of(&mut self, key: Option<Type>, value: Type) -> String {
        if let Some((_, _, name)) = self
            .helpers
            .tables
            .iter()
            .find(|(known_key, known_value, _)| *known_key == key && *known_value == value)
        {
            return name.clone();
        }
        let base = match key {
            Some(key) => format!("{}_{}_dict", self.tag(key), self.tag(value)),
            None => format!("{}_list", self.tag(value)),
        };
        let name = self.names.fresh(&format!("{TABLE}{base}"));
        // The helpers and the structs of the table are asked for now, so
        // the C has them.
        // An inner table goes into the list first, so the C defines it
        // above the table that names it.
        self.c_type(value);
        self.in_place_clone(value);
        self.in_place_drop(value);
        self.inner_table(value);
        if let Some(key) = key {
            self.c_type(key);
            self.in_place_clone(key);
            self.in_place_drop(key);
            self.inner_table(key);
            self.callback(Kind::Hash(key));
            self.callback(Kind::Same(key));
        }
        self.helpers.tables.push((key, value, name.clone()));
        name
    }

    /// The table of a list type, which the standard library reads. C gives
    /// the sizes, a dictionary keeps a key and its value in a slot struct.
    pub(super) fn write_table(
        &mut self,
        key: Option<Type>,
        value: Type,
        name: &str,
        out: &mut Out,
    ) {
        let value_c = self.sized(value);
        let size = size_of(value_c.as_deref());
        let (key_size, value_offset, slot) = match key {
            None => ("0".to_string(), "0".to_string(), size.clone()),
            Some(key) => match (self.sized(key), value_c) {
                (Some(key_c), Some(value_c)) => {
                    let slot = self.names.fresh(&format!("{name}_slot"));
                    out.line(&format!("typedef struct {slot} {{"));
                    out.line(&format!("    {};", declare(&key_c, "key")));
                    out.line(&format!("    {};", declare(&value_c, "value")));
                    out.line(&format!("}} {slot};"));
                    out.gap();
                    (
                        format!("sizeof({key_c})"),
                        format!("offsetof({slot}, value)"),
                        format!("sizeof({slot})"),
                    )
                }
                (key_c, None) => {
                    let key_size = size_of(key_c.as_deref());
                    (key_size.clone(), key_size.clone(), key_size)
                }
                (None, Some(_)) => ("0".to_string(), "0".to_string(), size.clone()),
            },
        };
        let clone = self.in_place_clone(value);
        let release = self.in_place_drop(value);
        out.line(&format!("static const hilen_type {name} = {{"));
        out.line(&format!("    .size = {size},"));
        out.line(&format!("    .key_size = {key_size},"));
        out.line(&format!("    .value_offset = {value_offset},"));
        out.line(&format!("    .slot = {slot},"));
        out.line(&format!("    .clone = {clone},"));
        out.line(&format!("    .release = {release},"));
        let writes = self.helpers.writes.contains(name);
        if writes {
            out.line(&format!("    .write = {},", self.in_place_write(value)));
        }
        if let Some(inner) = self.inner_table(value) {
            out.line(&format!("    .inner = &{inner},"));
        }
        if let Some(key) = key {
            let key_clone = self.in_place_clone(key);
            let key_release = self.in_place_drop(key);
            let hash = self.callback(Kind::Hash(key));
            let same = self.callback(Kind::Same(key));
            out.line(&format!("    .key_clone = {key_clone},"));
            out.line(&format!("    .key_release = {key_release},"));
            if writes {
                out.line(&format!("    .key_write = {},", self.in_place_write(key)));
            }
            out.line(&format!("    .key_hash = {hash},"));
            out.line(&format!("    .key_same = {same},"));
            if let Some(inner) = self.inner_table(key) {
                out.line(&format!("    .key_inner = &{inner},"));
            }
        }
        out.line("};");
    }
}

/// The C of the bytes of a value of the C type, 0 for a type with no bytes.
fn size_of(c_type: Option<&str>) -> String {
    c_type.map_or_else(|| "0".to_string(), |c_type| format!("sizeof({c_type})"))
}

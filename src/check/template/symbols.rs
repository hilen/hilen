//! The names of types in the object file.

use super::super::Tables;
use crate::{meta::BUILDER, typed::Type};

impl Tables<'_> {
    /// A type as a part of a name in the object file. A symbol holds no
    /// `<`, so `Pair<F64>` is `Pair..F64` there, which no name of a program is.
    /// The struct of a library has the library in front of it, like
    /// `geo.Point`, so 2 libraries can have a struct of the same name.
    pub(in crate::check) fn symbol_name(&self, ty: Type) -> String {
        let index = match ty {
            Type::Struct(index) => index,
            // A symbol holds no `[`, so `[F64]` is `Array..F64` there.
            Type::Array(at) => return format!("Array..{}", self.symbol_name(self.element(at))),
            Type::Dict(at) => {
                let (key, value) = self.entry(at);
                return format!(
                    "Dict..{}..{}",
                    self.symbol_name(key),
                    self.symbol_name(value)
                );
            }
            // The count of the values it takes says where each type ends.
            Type::Function(at) => {
                let (takes, gives) = self.callable(at);
                let mut name = format!("Fn{}", takes.len());
                for ty in takes.into_iter().chain([gives]) {
                    name.push_str("..");
                    name.push_str(&self.symbol_name(ty));
                }
                return name;
            }
            Type::Heap(at) => return format!("Heap..{}", self.symbol_name(self.heap_value(at))),
            Type::Weak(at) => return format!("Weak..{}", self.symbol_name(self.heap_value(at))),
            Type::Unit => return "Unit".to_string(),
            Type::Meta(meta) => return meta.name().to_string(),
            // The count of the types says where the key ends.
            Type::Args(at) => {
                let types = self.args_at(at);
                let mut name = format!("Of{}", types.len());
                for ty in types {
                    name.push_str("..");
                    name.push_str(&self.symbol_name(ty));
                }
                return name;
            }
            Type::Handle(at) => {
                let handle = &self.handles[at];
                return match self.world.prefix(handle.unit) {
                    Some(library) => format!("{library}.{}", handle.name),
                    None => handle.name.clone(),
                };
            }
            Type::Real
            | Type::Float32
            | Type::Whole(_)
            | Type::Bool
            | Type::Text
            | Type::Unknown
            | Type::Open(_) => return self.type_name(ty),
        };
        if let Some(made) = self.built.get(&index) {
            let owner = self.symbol_name(Type::Struct(made.owner));
            return match made.case {
                None => format!("{BUILDER}..{owner}"),
                Some(case) => format!(
                    "{BUILDER}..{owner}..{}",
                    self.structs[made.owner].cases[case].name
                ),
            };
        }
        let name = &self.structs[index].name;
        let bare = match self.copied[index] {
            Some((template, _))
                if self.is_result(template) && self.structs[index].of.len() == 1 =>
            {
                format!("{name}..{}", self.symbol_name(self.structs[index].of[0]))
            }
            Some((_, of)) => format!("{name}..{}", self.symbol_name(of)),
            None => name.clone(),
        };
        match self.world.prefix(self.structs[index].unit) {
            Some(library) => format!("{library}.{bare}"),
            None => bare,
        }
    }
}

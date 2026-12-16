use super::Writer;
use crate::typed::Type;

impl Writer<'_> {
    /// A value of the type holds a list, a text, a function value or a
    /// heap somewhere, which a copy and a drop of it reach.
    pub(super) fn counted(&self, ty: Type) -> bool {
        let program = self.program;
        match ty {
            Type::Function(at) => self.signatures[at].captured,
            Type::Array(_) | Type::Dict(_) | Type::Text | Type::Heap(_) | Type::Weak(_) => true,
            Type::Struct(index) => {
                let item = &program.structs[index];
                if item.drop.is_some() || item.copy.is_some() {
                    return true;
                }
                let fields = item.fields.iter().map(|field| field.ty);
                let cases = item.cases.iter().flat_map(|case| case.data.iter().copied());
                fields.chain(cases).any(|inner| self.counted(inner))
            }
            _ => false,
        }
    }

    /// A value of the type holds a heap somewhere, so it is never copied.
    pub(super) fn holds_heap(&self, ty: Type) -> bool {
        self.holds_heap_in(ty, &mut Vec::new())
    }

    fn holds_heap_in(&self, ty: Type, seen: &mut Vec<usize>) -> bool {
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
            _ => false,
        }
    }
}

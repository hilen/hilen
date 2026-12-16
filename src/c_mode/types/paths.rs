use std::ops::Range;

use super::{CASES, PARENT, TAG, VALUE, Writer, plain};
use crate::{
    c_mode::emit::member,
    layout::{case_parts, live_part},
    typed::Type,
};

impl Writer<'_> {
    pub(super) fn name_inherited_fields(&mut self) {
        for (index, item) in self.program.structs.iter().enumerate() {
            let mut parent = item.parent;
            let mut prefix = String::new();
            while let Some(owner) = parent {
                prefix.push_str(PARENT);
                prefix.push('.');
                let ancestor = &self.program.structs[owner];
                for field in self.inherited(owner)..ancestor.fields.len() {
                    self.fields[index][field] = format!("{prefix}{}", self.fields[owner][field]);
                }
                parent = ancestor.parent;
            }
        }
    }

    /// The C path from a value of the type `ty` to the parts `reals` of
    /// it, like `.from.x`. `target` is the type of the value there, which
    /// tells a struct from its only field. With none the path goes as deep
    /// as the parts let it.
    pub(in crate::c_mode) fn path(
        &self,
        ty: Type,
        reals: Range<usize>,
        target: Option<Type>,
    ) -> String {
        self.find(ty, reals, target).unwrap_or_default()
    }

    fn find(&self, ty: Type, reals: Range<usize>, target: Option<Type>) -> Option<String> {
        let whole = reals.start == 0 && reals.end == self.parts(ty);
        if whole && target.is_none_or(|target| target == ty) && !self.deeper(ty, target) {
            return Some(String::new());
        }
        let program = self.program;
        let Type::Struct(index) = ty else {
            return whole.then(String::new);
        };
        if let Some(inner) = self.spared(index) {
            return self.find(inner, reals, target);
        }
        let item = &program.structs[index];
        if item.cases.is_empty() {
            if reals.start == 0
                && let Some(Type::Struct(owner)) = target
            {
                let mut parent = item.parent;
                let mut path = String::new();
                while let Some(up) = parent {
                    path.push('.');
                    path.push_str(PARENT);
                    if up == owner {
                        return Some(path);
                    }
                    parent = program.structs[up].parent;
                }
            }
            let mut at = 0;
            for (field, name) in item.fields.iter().zip(&self.fields[index]) {
                let size = self.parts(field.ty);
                if size > 0 && reals.start >= at && reals.end <= at + size {
                    let inner = reals.start - at..reals.end - at;
                    return Some(format!(".{name}{}", self.find(field.ty, inner, target)?));
                }
                // A field of no parts shares its place with the next one,
                // its type tells it.
                if size == 0 && reals == (at..at) && target == Some(field.ty) {
                    return Some(format!(".{name}"));
                }
                at += size;
            }
            if item.live && reals.start == live_part(&program.structs, index) {
                return Some(format!(".{}", self.live[index]));
            }
            return whole.then(String::new);
        }
        if plain(item) {
            return whole.then(String::new);
        }
        if reals == (0..1) {
            return Some(format!(".{TAG}"));
        }
        for (case_at, case) in item.cases.iter().enumerate() {
            let range = case_parts(&program.structs, index, case_at);
            if reals.start < range.start || reals.end > range.end {
                continue;
            }
            let mut at = range.start;
            for (data_at, data) in case.data.iter().enumerate() {
                let size = self.parts(*data);
                if size == 0 && reals == (at..at) && target == Some(*data) {
                    return Some(self.case_value(ty, case_at, data_at));
                }
                if size > 0 && reals.start >= at && reals.end <= at + size {
                    let inner = reals.start - at..reals.end - at;
                    return Some(format!(
                        ".{CASES}.{}.{VALUE}{data_at}{}",
                        self.fields[index][case_at],
                        self.find(*data, inner, target)?
                    ));
                }
                at += size;
            }
        }
        whole.then(String::new)
    }

    pub(in crate::c_mode) fn part_text(
        &self,
        ty: Type,
        base: &str,
        reals: Range<usize>,
        target: Type,
    ) -> String {
        member(base, &self.path(ty, reals, Some(target)))
    }

    /// With no target, a struct whose parts are all one field goes on into
    /// that field.
    fn deeper(&self, ty: Type, target: Option<Type>) -> bool {
        if target.is_some() {
            return false;
        }
        let Type::Struct(index) = ty else {
            return false;
        };
        let item = &self.program.structs[index];
        item.cases.is_empty() && item.fields.len() == 1 && !item.live
    }
}

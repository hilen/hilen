use std::cell::RefCell;

use super::Tables;
use crate::typed::Type;

pub(super) enum Family {
    Array,
    Dictionary,
    Function,
    Arguments,
    Heap,
    #[cfg(not(bootstrap))]
    Copy,
}

#[cfg(not(bootstrap))]
pub(super) use native::Index;

#[derive(Default)]
pub(super) struct Copies {
    #[cfg(not(bootstrap))]
    index: RefCell<Index>,
    #[cfg(any(test, bootstrap))]
    reference: std::collections::HashMap<(usize, Type, usize), usize>,
}

impl Copies {
    pub(super) fn find(&self, template: usize, of: Type, knowns: usize) -> Option<usize> {
        #[cfg(any(test, bootstrap))]
        let expected = self.reference.get(&(template, of, knowns)).copied();
        #[cfg(bootstrap)]
        return expected;
        #[cfg(not(bootstrap))]
        {
            let found = self.index.borrow_mut().specialize(template, of, knowns, None);
            #[cfg(test)]
            assert_eq!(found, expected);
            found
        }
    }

    pub(super) fn define(&mut self, template: usize, of: Type, knowns: usize, at: usize) {
        #[cfg(any(test, bootstrap))]
        self.reference.insert((template, of, knowns), at);
        #[cfg(not(bootstrap))]
        assert_eq!(self.index.get_mut().specialize(template, of, knowns, Some(at)), Some(at));
    }
}

impl Tables<'_> {
    pub(super) fn intern<T: PartialEq>(
        &self,
        family: Family,
        table: &RefCell<Vec<T>>,
        value: T,
        parts: impl FnOnce(&T) -> Vec<Type>,
    ) -> usize {
        let mut rows = table.borrow_mut();
        #[cfg(any(test, bootstrap))]
        let reference = rows.iter().position(|row| row == &value).unwrap_or(rows.len());
        #[cfg(bootstrap)]
        let at = {
            drop((family, parts));
            reference
        };
        #[cfg(not(bootstrap))]
        let at = self.compound.borrow_mut().intern(family, parts(&value), rows.len());
        #[cfg(all(test, not(bootstrap)))]
        assert_eq!(at, reference);
        if at == rows.len() {
            rows.push(value);
        }
        at
    }
}

#[cfg(not(bootstrap))]
mod native {
    use std::collections::HashMap;

    use super::{Family, Type};

    #[repr(C)]
    struct Edges {
        data: *mut u8,
        count: i64,
        capacity: i64,
    }

    unsafe extern "C" {
        fn hilen_static_compiler_TypeIndex_new() -> Edges;
        fn hl_type_index_drop(index: &mut Edges);
        fn hl_intern(index: &mut Edges, family: i64, parts: *const i64, count: usize, next: i64) -> i64;
    }

    pub(in crate::check) struct Index {
        edges: Edges,
        ids: HashMap<Type, i64>,
    }

    impl Default for Index {
        fn default() -> Self {
            Self { edges: unsafe { hilen_static_compiler_TypeIndex_new() }, ids: HashMap::new() }
        }
    }

    impl Drop for Index {
        fn drop(&mut self) {
            unsafe { hl_type_index_drop(&mut self.edges) }
        }
    }

    impl Index {
        fn id(&mut self, ty: Type) -> i64 {
            let fresh = self.ids.len() as i64;
            *self.ids.entry(ty).or_insert(fresh)
        }

        fn lookup(&mut self, family: Family, ids: &[i64], next: Option<usize>) -> Option<usize> {
            let next = next.map_or(-1, |at| at as i64);
            let at = unsafe { hl_intern(&mut self.edges, family as i64, ids.as_ptr(), ids.len(), next) };
            usize::try_from(at).ok()
        }

        pub(super) fn specialize(
            &mut self, template: usize, of: Type, knowns: usize, next: Option<usize>,
        ) -> Option<usize> {
            let ty = match next {
                Some(_) => self.id(of),
                None => *self.ids.get(&of)?,
            };
            self.lookup(Family::Copy, &[template as i64, ty, knowns as i64], next)
        }

        pub(super) fn intern(&mut self, family: Family, parts: Vec<Type>, next: usize) -> usize {
            let ids: Vec<_> = parts.into_iter().map(|ty| self.id(ty)).collect();
            self.lookup(family, &ids, Some(next)).expect("compound type index")
        }
    }
}

#[cfg(all(test, not(bootstrap)))]
mod tests {
    use super::{Tables, Type};
    use crate::check::World;

    #[test]
    fn specialization_indices_include_known_values() {
        let mut copies = super::Copies::default();
        for (template, ty, knowns, index) in [
            (0, Type::Bool, 0, 3), (0, Type::Bool, 1, 9), (0, Type::Real, 0, 11),
            (1, Type::Bool, 0, 17),
        ] {
            assert_eq!(copies.find(template, ty, knowns), None);
            copies.define(template, ty, knowns, index);
            assert_eq!(copies.find(template, ty, knowns), Some(index));
            assert_eq!(copies.find(0, Type::Bool, 0), Some(3));
        }
    }

    #[test]
    fn compound_indices_distinguish_prefixes_and_families() {
        let tables = Tables::new(&World::PROGRAM);
        for ty in [Type::Text, Type::Bool, Type::Unknown, Type::Real, Type::Text] {
            let array = tables.array_of(ty);
            let heap = tables.heap_of(ty);
            let dict = tables.dict_of(ty, array);
            for args in [vec![], vec![ty], vec![ty, array], vec![array, ty]] {
                let call = tables.function_of(args.clone(), heap);
                assert!(call == tables.function_of(args.clone(), heap));
                assert!(call != tables.function_of(args, dict));
            }
            assert!(array == tables.array_of(ty));
            assert!(dict != tables.dict_of(array, ty));
        }
    }
}

use std::marker::PhantomData;

use super::{Seen, Taken, Unit, World};

#[repr(C)]
struct Index {
    data: *mut u8,
    count: i64,
    capacity: i64,
}

#[repr(C)]
struct Lookup {
    unit: i64,
    index: i64,
    ambiguous: bool,
}

unsafe extern "C" {
    fn hilen_static_compiler_Declarations_new() -> Index;
    fn hl_declarations_drop(index: &mut Index);
    fn hl_define(index: &mut Index, unit: i64, word: *const u8, len: usize, slot: i64);
    fn hl_find(index: &Index, unit: i64, word: *const u8, len: usize) -> i64;
    fn hl_resolve(
        index: &Index,
        unit: i64,
        word: *const u8,
        len: usize,
        libraries: *const u64,
        count: usize,
    ) -> Lookup;
}

fn code(unit: Unit) -> i64 {
    match unit {
        Unit::Own => -1,
        Unit::Std => -2,
        Unit::Library(at) => at as i64,
    }
}

pub struct Names<'a, T> {
    index: Index,
    items: Vec<T>,
    source: PhantomData<&'a str>,
}

impl<T> Default for Names<'_, T> {
    fn default() -> Self {
        Self {
            index: unsafe { hilen_static_compiler_Declarations_new() },
            items: Vec::new(),
            source: PhantomData,
        }
    }
}

impl<T> Drop for Names<'_, T> {
    fn drop(&mut self) {
        unsafe { hl_declarations_drop(&mut self.index) }
    }
}

impl<'a, T: Copy> Names<'a, T> {
    pub fn insert(&mut self, unit: Unit, name: &'a str, item: T) {
        let slot = self.items.len() as i64;
        self.items.push(item);
        // Hilen copies the name on insertion. Lookups borrow it for one call.
        unsafe { hl_define(&mut self.index, code(unit), name.as_ptr(), name.len(), slot) }
    }

    pub fn of(&self, unit: Unit, name: &str) -> Option<T> {
        let slot = unsafe { hl_find(&self.index, code(unit), name.as_ptr(), name.len()) };
        self.items.get(slot as usize).copied()
    }

    fn resolve(&self, world: &World, unit: Unit, name: &str) -> Lookup {
        let uses = world.uses(unit);
        #[cfg(target_pointer_width = "32")]
        let uses: Vec<u64> = uses.iter().map(|&index| index as u64).collect();
        unsafe {
            hl_resolve(
                &self.index, code(unit), name.as_ptr(), name.len(),
                uses.as_ptr().cast(), uses.len(),
            )
        }
    }

    pub fn seen(&self, world: &World, viewer: Unit, name: &str) -> Seen<T> {
        let found = self.resolve(world, viewer, name);
        if found.ambiguous {
            let places = world.uses(viewer).iter().copied()
                .filter(|&at| self.of(Unit::Library(at), name).is_some())
                .collect();
            return Seen::Many(places);
        }
        self.items.get(found.index as usize).copied().map_or(Seen::None, Seen::One)
    }

    pub fn taken(&self, world: &World, unit: Unit, name: &str) -> Option<Taken<T>> {
        let found = self.resolve(world, unit, name);
        let item = *self.items.get(found.index as usize)?;
        Some(if found.unit == code(unit) {
            Taken::Same(item)
        } else if found.unit == code(Unit::Std) {
            Taken::Std
        } else {
            Taken::Library(found.unit as usize)
        })
    }
}

#[cfg(test)]
mod tests {
    use super::{Names, Unit, World};
    use crate::check::names::{Used, reference};

    #[test]
    fn visibility_agrees_for_all_declaration_combinations() {
        let units = [Unit::Own, Unit::Std, Unit::Library(0), Unit::Library(1), Unit::Library(2)];
        let libraries = [vec![], vec![0], vec![1, 0]].map(|uses| Used { name: String::new(), uses });
        let world = World { libraries: &libraries, uses: &[2, 0, 1], ..World::PROGRAM };
        for mask in 0..32 {
            let mut active = Names::default();
            let mut rust = reference::Names::default();
            for (i, unit) in units.into_iter().enumerate() {
                if mask & (1 << i) != 0 {
                    for value in [i, i + 10] {
                        active.insert(unit, "Point", value);
                        rust.insert(unit, "Point", value);
                    }
                }
            }
            for viewer in units {
                for name in ["Point", "absent"] {
                    assert_eq!(active.of(viewer, name), rust.of(viewer, name));
                    assert_eq!(active.seen(&world, viewer, name), rust.seen(&world, viewer, name));
                    assert_eq!(active.taken(&world, viewer, name), rust.taken(&world, viewer, name));
                }
            }
        }
    }
}

use std::collections::HashMap;

use super::{Seen, Taken, Unit, World};

/// The things of 1 kind by their names, each unit with its own names.
pub struct Names<'a, T> {
    found: HashMap<(Unit, &'a str), T>,
}

impl<T> Default for Names<'_, T> {
    fn default() -> Self {
        Self {
            found: HashMap::new(),
        }
    }
}

impl<'a, T: Copy> Names<'a, T> {
    pub fn insert(&mut self, unit: Unit, name: &'a str, item: T) {
        self.found.insert((unit, name), item);
    }

    /// The thing of 1 unit with this name.
    pub fn of(&self, unit: Unit, name: &str) -> Option<T> {
        self.found.get(&(unit, name)).copied()
    }

    /// What a bare name means for the code of `viewer`.
    pub fn seen(&self, world: &World, viewer: Unit, name: &str) -> Seen<T> {
        if let Some(item) = self.of(viewer, name) {
            return Seen::One(item);
        }
        if viewer != Unit::Std
            && let Some(item) = self.of(Unit::Std, name)
        {
            return Seen::One(item);
        }
        let found: Vec<(usize, T)> = world
            .uses(viewer)
            .iter()
            .filter_map(|at| Some((*at, self.of(Unit::Library(*at), name)?)))
            .collect();
        match found.as_slice() {
            [] => Seen::None,
            [(_, item)] => Seen::One(*item),
            many => Seen::Many(many.iter().map(|(at, _)| *at).collect()),
        }
    }

    /// Who has the name already, when `unit` cannot define it: the unit
    /// itself, the standard library, or a library the unit uses.
    pub fn taken(&self, world: &World, unit: Unit, name: &str) -> Option<Taken<T>> {
        if let Some(item) = self.of(unit, name) {
            return Some(Taken::Same(item));
        }
        if unit != Unit::Std && self.of(Unit::Std, name).is_some() {
            return Some(Taken::Std);
        }
        let has = |at: &&usize| self.of(Unit::Library(**at), name).is_some();
        world
            .uses(unit)
            .iter()
            .find(has)
            .map(|at| Taken::Library(*at))
    }
}

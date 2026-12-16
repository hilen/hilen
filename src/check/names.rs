//! Whose names a piece of code sees. The code of a unit sees its own
//! names, then the names of the standard library, then the names of the
//! libraries it uses. So a name in the export of a library means what it
//! meant when the library was built, whatever else the program uses.

use std::{collections::HashMap, path::Path};

use crate::{
    embed::Inputs,
    error::{Origin, Pos, Unit},
    library::FILES,
};

/// The function a program starts in, when no other one is named.
pub const MAIN: &str = "main";

/// A library of the build.
pub struct Used {
    pub name: String,
    /// The libraries it uses itself, by their places in the list.
    pub uses: Vec<usize>,
}

/// What a build does with the `test` blocks of the own code.
#[derive(Clone, Copy, PartialEq, Eq)]
pub enum Tests {
    /// A build of the program or the library leaves them out.
    Left,
    /// An editor checks them, and the program starts as it does with no
    /// tests.
    Checked,
    /// `hl test` checks them, and the program runs the test that its
    /// first argument names.
    Run,
}

/// What is built, and the libraries around it.
pub struct World<'a> {
    pub inputs: Option<&'a Inputs>,
    pub base: Option<&'a Path>,
    /// The unit whose functions go into the object file: the standard
    /// library when it is built itself, else the own code.
    pub own: Unit,
    /// The name of the library that is built. None for a program.
    pub name: Option<&'a str>,
    /// Every library of the build. A place in a `Unit::Library` and in an
    /// `Origin::Export` is a place in this list.
    pub libraries: &'a [Used],
    /// The libraries the own code uses, by their places in the list.
    pub uses: &'a [usize],
    /// A program starts in its `main`, or in the function `hl run`
    /// names. A library has none.
    pub program: bool,
    /// The function the program starts in.
    pub start: &'a str,
    /// The functions of the standard library come from its ready object
    /// file. Without it the build makes them itself.
    pub ready_std: bool,
    pub tests: Tests,
    /// The names of the files of the own code, as a failed `expect` names
    /// them: the 1 file of a program that stands alone, or the files of a
    /// project in their order.
    pub files: &'a [String],
}

impl World<'static> {
    /// A program that uses only the standard library.
    pub const PROGRAM: Self = Self {
        own: Unit::Own,
        name: None,
        libraries: &[],
        uses: &[],
        program: true,
        start: MAIN,
        ready_std: false,
        tests: Tests::Left,
        files: &[],
        inputs: None,
        base: None,
    };

    /// A program that uses only the standard library, as an editor
    /// checks it: with its tests.
    pub const EDITOR: Self = Self {
        tests: Tests::Checked,
        ..Self::PROGRAM
    };
}

impl World<'_> {
    /// The libraries the code of a unit uses, by their places in the list.
    pub fn uses(&self, unit: Unit) -> &[usize] {
        match unit {
            Unit::Own => self.uses,
            Unit::Std => &[],
            Unit::Library(at) => self.libraries.get(at).map_or(&[], |used| &used.uses),
        }
    }

    /// The library with this name among the ones the code of `viewer`
    /// uses, by its place in the list.
    pub fn library(&self, viewer: Unit, name: &str) -> Option<usize> {
        let named = |at: &&usize| {
            self.libraries
                .get(**at)
                .is_some_and(|used| used.name == name)
        };
        self.uses(viewer).iter().find(named).copied()
    }

    /// A place of the own code or of a library as a failed `expect` names
    /// it, like `orbit.hl:12:5`.
    pub fn place(&self, pos: Pos) -> String {
        let named = |at: usize| self.files.get(at).map_or("?", String::as_str).to_string();
        let file = match pos.origin {
            Origin::Program => named(0),
            Origin::File(at) => named(at),
            Origin::Library(at) => format!("std/{}", FILES.get(at).map_or("?", |file| file.name)),
            Origin::Export(at) => format!("the export of `{}`", self.library_name(at)),
        };
        format!("{file}:{}:{}", pos.line, pos.column)
    }

    /// The name of a library by its place in the list.
    pub fn library_name(&self, at: usize) -> &str {
        self.libraries.get(at).map_or("?", |used| &used.name)
    }

    /// The name a unit puts in front of its symbols in the object file, so
    /// 2 libraries can have a function of the same name. None for a
    /// program and for the standard library.
    pub fn prefix(&self, unit: Unit) -> Option<&str> {
        match unit {
            Unit::Own => self.name,
            Unit::Std => None,
            Unit::Library(at) => Some(self.library_name(at)),
        }
    }
}

/// What a bare name means for the code of 1 unit.
pub enum Seen<T> {
    One(T),
    None,
    /// More than 1 of the libraries the unit uses have the name, these
    /// ones by their places in the list.
    Many(Vec<usize>),
}

/// Who has a name already that a unit wants to define.
pub enum Taken<T> {
    /// The unit itself.
    Same(T),
    /// The standard library.
    Std,
    /// A library the unit uses, by its place in the list.
    Library(usize),
}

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

#[cfg(test)]
mod tests {
    use super::*;

    fn libraries() -> Vec<Used> {
        let used = |name: &str, uses: &[usize]| Used {
            name: name.to_string(),
            uses: uses.to_vec(),
        };
        vec![used("geo", &[]), used("shapes", &[0]), used("far", &[])]
    }

    fn one(seen: Seen<u8>) -> Option<u8> {
        match seen {
            Seen::One(item) => Some(item),
            Seen::None | Seen::Many(_) => None,
        }
    }

    #[test]
    fn a_unit_sees_itself_then_the_standard_library_then_the_libraries_it_uses() {
        let libraries = libraries();
        let world = World {
            libraries: &libraries,
            uses: &[0, 1],
            ..World::PROGRAM
        };
        let mut names = Names::default();
        names.insert(Unit::Std, "sqrt", 1);
        names.insert(Unit::Library(0), "area", 2);
        names.insert(Unit::Library(1), "area", 3);
        names.insert(Unit::Library(1), "ring", 4);
        names.insert(Unit::Library(2), "away", 5);
        names.insert(Unit::Own, "mine", 6);
        assert_eq!(one(names.seen(&world, Unit::Own, "mine")), Some(6));
        assert_eq!(one(names.seen(&world, Unit::Own, "sqrt")), Some(1));
        assert_eq!(one(names.seen(&world, Unit::Own, "ring")), Some(4));
        // 2 of the libraries the program uses have it.
        assert!(matches!(names.seen(&world, Unit::Own, "area"), Seen::Many(at) if at == [0, 1]));
        // A library the program does not use is not seen.
        assert!(matches!(names.seen(&world, Unit::Own, "away"), Seen::None));
        // `shapes` uses `geo`, and its own `area` comes first for it.
        assert_eq!(one(names.seen(&world, Unit::Library(1), "area")), Some(3));
        // `geo` uses nothing, so it sees its own name and no other.
        assert_eq!(one(names.seen(&world, Unit::Library(0), "area")), Some(2));
        assert!(matches!(
            names.seen(&world, Unit::Library(0), "ring"),
            Seen::None
        ));
        assert!(matches!(
            names.seen(&world, Unit::Library(0), "mine"),
            Seen::None
        ));
    }

    #[test]
    fn a_name_is_taken_by_the_unit_the_standard_library_or_a_used_library() {
        let libraries = libraries();
        let world = World {
            libraries: &libraries,
            uses: &[1],
            ..World::PROGRAM
        };
        let mut names = Names::default();
        names.insert(Unit::Std, "sqrt", 1);
        names.insert(Unit::Library(0), "area", 2);
        names.insert(Unit::Library(1), "ring", 3);
        names.insert(Unit::Own, "mine", 4);
        assert!(matches!(
            names.taken(&world, Unit::Own, "mine"),
            Some(Taken::Same(4))
        ));
        assert!(matches!(
            names.taken(&world, Unit::Own, "sqrt"),
            Some(Taken::Std)
        ));
        assert!(matches!(
            names.taken(&world, Unit::Own, "ring"),
            Some(Taken::Library(1))
        ));
        // The program does not use `geo`, so its name is free.
        assert!(names.taken(&world, Unit::Own, "area").is_none());
        assert_eq!(world.library(Unit::Own, "shapes"), Some(1));
        assert_eq!(world.library(Unit::Own, "geo"), None);
        assert_eq!(world.library(Unit::Library(1), "geo"), Some(0));
        assert_eq!(world.prefix(Unit::Library(1)), Some("shapes"));
        assert_eq!(world.prefix(Unit::Own), None);
    }
}

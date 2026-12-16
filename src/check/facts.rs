//! What the checker finds on its own in implicit code, by the place in the
//! source it found it at. The explicit printer writes these out.
//!
//! A template is read only through its copies, so each copy has facts of
//! its own. A type that follows the type names in every copy is written
//! with the names, like `T`. A place that has more than 1 type in 1 read,
//! like a name in a loop the checker writes out for each element, has no
//! type that fits it.

use std::collections::{HashMap, HashSet};

use super::{Tables, body::Scope, template::Told};
use crate::{
    ast::{ARRAY, BOOL, DICTIONARY, HEAP, TEXT, VOID, WEAK, function_type},
    error::{Pos, Unit},
    library::task_type,
    meta::BUILDER,
    number::name_of,
    typed::{Expr, ExprKind, Type},
};

/// A type as explicit code writes it, or the mark that no 1 type fits.
#[derive(Clone, PartialEq, Eq, Debug)]
pub enum Written {
    Is(String),
    Varies,
}

/// The facts of 1 read, with the types the program has.
#[derive(Default)]
pub(super) struct Found {
    /// The type of each new name, by the place of the name.
    names: HashMap<Pos, Vec<Type>>,
    /// What a function gives, by the place of its name.
    gives: HashMap<Pos, Type>,
    /// The type of each written number, by its place.
    numbers: HashMap<Pos, Vec<Type>>,
    /// The written numbers with a dot, whose own type is `F64`.
    dotted: HashSet<Pos>,
    /// The written numbers whose type a conversion writes, like the `200`
    /// of `U8(200)`.
    converted: HashSet<Pos>,
    /// A bare name that is a field or a method of `self`.
    of_self: HashSet<Pos>,
    /// A call with no `()`, by the place of its name.
    bare_calls: HashSet<Pos>,
    /// The type in front of a case or a struct value that writes none of
    /// it, by the place of the case or of the name of the struct.
    prefixes: HashMap<Pos, Vec<Type>>,
    /// The types of a template at a use that writes none, by the place of
    /// the use.
    types: HashMap<Pos, Vec<Vec<Type>>>,
    /// A method that changes its value, by the place of its name.
    changing: HashSet<Pos>,
    /// A parameter that its function changes, by the place of its name.
    changed: HashSet<Pos>,
    /// A value that moves and is lent, which explicit code writes with `&`
    /// in front: a parameter by the place of its name, a value of a call
    /// and a name a function made in place reads where it is.
    lent: HashSet<Pos>,
    /// A function written in place, by the place of its value: the types
    /// of its values, what it gives and the names it copies.
    lambdas: HashMap<Pos, (Vec<Type>, Type, Vec<String>)>,
    /// A value that became another type to fit its place, by its place.
    wraps: HashMap<Pos, (Wrap, Vec<Type>)>,
    /// The names of the locals whose `drop` runs where the code leaves a
    /// block, in their order: at the `}` of the block, or at a `break`, a
    /// `continue`, a `return` or a `?`.
    drops: HashMap<Pos, Vec<Dropped>>,
    /// The type of the value that waits for the drops at a place, by that
    /// place.
    held: HashMap<Pos, Type>,
    /// The values with no name that drop at the end of a line, by the
    /// place of the line: the place of each and its type, in the order
    /// they are made.
    temps: HashMap<Pos, Vec<(Pos, Type)>>,
    /// A value nothing takes, which drops at once, by its place.
    dropped_now: HashSet<Pos>,
    /// The locals that drop in an `else` the source does not write, by the
    /// place of its `if`.
    elses: HashMap<Pos, Vec<Dropped>>,
    /// A `?` that drops locals on its way out, by its place: whether it
    /// stands behind an optional value, and the type of what it gives on.
    tries: HashMap<Pos, (bool, Type)>,
}

/// A value that drops where the code leaves a block.
#[derive(Clone, PartialEq, Eq, Debug)]
pub enum Dropped {
    /// A local by its name.
    Name(String),
    /// A value with no name, by the place it is made at. Explicit code
    /// gives it a name.
    Value(Pos),
}

/// How a value became another type to fit its place.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Wrap {
    /// A number of another number type, like `I64(byte)`.
    Number,
    /// The `Some` of an optional type, like `Option<F64>.Some(5)`.
    Some,
    /// A `Weak` to a heap, like `Weak.new<Node>(root)`.
    Weak,
}

/// What the checker found in a whole program, by places of the source.
/// `C` is what each place holds: the text of a type, or while the copies
/// of the templates decide, each text that fits so far.
pub struct Sheet<C> {
    pub names: HashMap<Pos, C>,
    pub gives: HashMap<Pos, C>,
    pub numbers: HashMap<Pos, C>,
    /// The written numbers with a dot, whose own type is `F64`.
    pub dotted: HashSet<Pos>,
    /// The written numbers whose type a conversion writes.
    pub converted: HashSet<Pos>,
    pub of_self: HashSet<Pos>,
    pub bare_calls: HashSet<Pos>,
    pub prefixes: HashMap<Pos, C>,
    pub types: HashMap<Pos, Vec<C>>,
    pub changing: HashSet<Pos>,
    pub changed: HashSet<Pos>,
    pub lent: HashSet<Pos>,
    /// The head of each function written in place: the types of its
    /// values, what it gives, and the names it copies.
    pub lambdas: HashMap<Pos, (Vec<C>, C, Vec<String>)>,
    /// A value that became another type to fit its place, with that type.
    pub wraps: HashMap<Pos, (Wrap, C)>,
    /// The locals whose `drop` runs where the code leaves a block, by the
    /// place of the `}` or of the word that leaves.
    pub drops: HashMap<Pos, Vec<Dropped>>,
    /// The value that waits for the drops at a place, with its type.
    pub held: HashMap<Pos, C>,
    /// The values with no name that drop at the end of a line, by the
    /// place of the line, each with its place and its type.
    pub temps: HashMap<Pos, Vec<(Pos, C)>>,
    /// A value nothing takes, which drops at once.
    pub dropped_now: HashSet<Pos>,
    /// The locals that drop in an `else` the source does not write, by the
    /// place of its `if`.
    pub elses: HashMap<Pos, Vec<Dropped>>,
    /// A `?` that drops locals on its way out: whether it stands behind an
    /// optional value, and what it gives on.
    pub tries: HashMap<Pos, (bool, C)>,
}

impl<C> Default for Sheet<C> {
    fn default() -> Self {
        Self {
            names: HashMap::new(),
            gives: HashMap::new(),
            numbers: HashMap::new(),
            dotted: HashSet::new(),
            converted: HashSet::new(),
            of_self: HashSet::new(),
            bare_calls: HashSet::new(),
            prefixes: HashMap::new(),
            types: HashMap::new(),
            changing: HashSet::new(),
            changed: HashSet::new(),
            lent: HashSet::new(),
            lambdas: HashMap::new(),
            wraps: HashMap::new(),
            drops: HashMap::new(),
            held: HashMap::new(),
            temps: HashMap::new(),
            dropped_now: HashSet::new(),
            elses: HashMap::new(),
            tries: HashMap::new(),
        }
    }
}

/// The facts of a whole program, each type as explicit code writes it.
pub type Facts = Sheet<Written>;

impl Scope<'_> {
    /// The type of a new name the code declares at `pos`.
    pub(super) fn note_name(&mut self, pos: Pos, ty: Type) {
        self.found.names.entry(pos).or_default().push(ty);
    }

    /// A number written with a dot at `pos`.
    pub(super) fn note_dotted(&mut self, pos: Pos) {
        self.found.dotted.insert(pos);
    }

    /// A written number at `pos` whose type a conversion writes.
    pub(super) fn note_converted(&mut self, pos: Pos) {
        self.found.converted.insert(pos);
    }

    /// A bare name at `pos` that is a field or a method of `self`.
    pub(super) fn note_self(&mut self, pos: Pos) {
        self.found.of_self.insert(pos);
    }

    /// A call at `pos` that has no `()`.
    pub(super) fn note_bare_call(&mut self, pos: Pos) {
        self.found.bare_calls.insert(pos);
    }

    /// The type `ty` in front of a case or a struct value at `pos` that
    /// writes none of it.
    pub(super) fn note_prefix(&mut self, pos: Pos, ty: Type) {
        self.found.prefixes.entry(pos).or_default().push(ty);
    }

    /// The types of a template at a use at `pos` that writes none.
    pub(super) fn note_types(&mut self, pos: Pos, types: Vec<Type>) {
        self.found.types.entry(pos).or_default().push(types);
    }

    /// The value at `pos` became `after` to fit its place, from a value of
    /// the type `before`.
    pub(super) fn note_wrap(&mut self, pos: Pos, before: Type, after: &Expr) {
        if before == after.ty {
            return;
        }
        let mut ty = after.ty;
        let wrap = match &after.kind {
            ExprKind::Convert(_) => Wrap::Number,
            ExprKind::Call { function, .. }
                if matches!(before, Type::Heap(_))
                    && self.tables.signatures[*function].import_c.as_deref()
                        == Some("Weak_new") =>
            {
                // Explicit code writes the type of the value of the heap.
                if let Type::Weak(at) = after.ty {
                    ty = self.tables.heap_value(at);
                }
                Wrap::Weak
            }
            ExprKind::Variant { case: 0, .. } if self.some_of(after.ty).is_some() => Wrap::Some,
            _ => return,
        };
        self.found
            .wraps
            .entry(pos)
            .or_insert((wrap, Vec::new()))
            .1
            .push(ty);
    }

    /// A function written in place at `pos`, which takes values of the
    /// types `takes`, gives one of the type `gives` and copies `copies`.
    pub(super) fn note_lambda(
        &mut self,
        pos: Pos,
        takes: Vec<Type>,
        gives: Type,
        copies: Vec<String>,
    ) {
        self.found.lambdas.insert(pos, (takes, gives, copies));
    }
}

impl Found {
    /// What the function at `pos` gives.
    pub(super) fn note_gives(&mut self, pos: Pos, ty: Type) {
        self.gives.insert(pos, ty);
    }

    /// The values whose `drop` runs where the code leaves at `pos`, in
    /// their order, behind those noted there before.
    pub(super) fn note_drops(&mut self, pos: Pos, dropped: Vec<Dropped>) {
        if dropped.is_empty() {
            return;
        }
        let known = self.drops.entry(pos).or_default();
        for value in dropped {
            if !known.contains(&value) {
                known.push(value);
            }
        }
    }

    /// The value with no name of the type `ty` at `pos` drops at the end
    /// of the line at `line`.
    pub(super) fn note_temp(&mut self, line: Pos, pos: Pos, ty: Type) {
        let known = self.temps.entry(line).or_default();
        if !known.iter().any(|(at, _)| *at == pos) {
            known.push((pos, ty));
        }
    }

    /// The value at `pos` is taken by nothing, so it drops at once.
    pub(super) fn note_dropped_now(&mut self, pos: Pos) {
        self.dropped_now.insert(pos);
    }

    /// The values `dropped` drop in an `else` that the `if` at `pos` does
    /// not write.
    pub(super) fn note_else(&mut self, pos: Pos, dropped: Vec<Dropped>) {
        if dropped.is_empty() {
            return;
        }
        let known = self.elses.entry(pos).or_default();
        for value in dropped {
            if !known.contains(&value) {
                known.push(value);
            }
        }
    }

    /// Some `drop` runs where the code leaves at `pos`.
    pub(super) fn drops_at(&self, pos: Pos) -> bool {
        self.drops.contains_key(&pos)
    }

    /// The value of the type `ty` waits for the drops at `pos`.
    pub(super) fn note_held(&mut self, pos: Pos, ty: Type) {
        self.held.insert(pos, ty);
    }

    /// The `?` at `pos` drops locals on its way out. `option` says it
    /// stands behind an optional value, `gives` is what it gives on.
    pub(super) fn note_try(&mut self, pos: Pos, option: bool, gives: Type) {
        self.tries.insert(pos, (option, gives));
    }

    /// A method at `pos` that changes its value.
    pub(super) fn note_changing(&mut self, pos: Pos) {
        self.changing.insert(pos);
    }

    /// A parameter at `pos` that its function changes.
    pub(super) fn note_changed(&mut self, pos: Pos) {
        self.changed.insert(pos);
    }

    /// A value at `pos` that moves and is lent, which explicit code writes
    /// with `&` in front.
    pub(super) fn note_lent(&mut self, pos: Pos) {
        self.lent.insert(pos);
    }

    /// The type of each written number of the read.
    pub(super) fn note_numbers(&mut self, numbers: &[(Pos, Type)]) {
        for (pos, ty) in numbers {
            self.numbers.entry(*pos).or_default().push(*ty);
        }
    }
}

/// The facts of every read, gathered: the ones of a function that is no
/// copy as they are, and the ones of the copies of each template next to
/// each other, which decide together.
#[derive(Default)]
pub(super) struct Gathered<'a> {
    facts: Facts,
    /// The facts of each copy of a template, with the types of its type
    /// names.
    copies: Vec<(Told<'a>, Found)>,
}

impl<'a> Gathered<'a> {
    /// Takes the facts of a read. `told` are the types of the type names
    /// of a copy of a template, None for a function that is no copy.
    pub(super) fn take(&mut self, tables: &Tables, found: Found, told: Option<Told<'a>>) {
        match told {
            Some(told) => self.copies.push((told, found)),
            None => {
                let write = |types: &[Type]| written(tables, types);
                merge(&mut self.facts, &found, &write);
            }
        }
    }

    /// The type of the constant at `pos`.
    pub(super) fn note_constant(&mut self, tables: &Tables, pos: Pos, ty: Type) {
        self.facts.gives.insert(pos, written(tables, &[ty]));
    }

    /// The facts of the program. The copies of a template decide each type
    /// together: a text that fits each of them, a type name first, or none.
    pub(super) fn done(mut self, tables: &Tables) -> Facts {
        let mut copied: Option<Sheet<Vec<String>>> = None;
        for (told, found) in &self.copies {
            let write = |types: &[Type]| choices(tables, types, told);
            let mut one = Sheet::default();
            merge(&mut one, found, &write);
            copied = Some(match copied {
                None => one,
                Some(all) => fold(all, one),
            });
        }
        let Some(copied) = copied else {
            return self.facts;
        };
        let pick = |texts: Vec<String>| match texts.into_iter().next() {
            Some(text) => Written::Is(text),
            None => Written::Varies,
        };
        let picked = |map: HashMap<Pos, Vec<String>>| {
            map.into_iter().map(move |(pos, texts)| (pos, pick(texts)))
        };
        self.facts.names.extend(picked(copied.names));
        self.facts.gives.extend(picked(copied.gives));
        self.facts.numbers.extend(picked(copied.numbers));
        self.facts.prefixes.extend(picked(copied.prefixes));
        self.facts.dotted.extend(copied.dotted);
        self.facts.converted.extend(copied.converted);
        self.facts.of_self.extend(copied.of_self);
        self.facts.bare_calls.extend(copied.bare_calls);
        self.facts.changing.extend(copied.changing);
        self.facts.changed.extend(copied.changed);
        self.facts.lent.extend(copied.lent);
        for (pos, uses) in copied.types {
            self.facts
                .types
                .insert(pos, uses.into_iter().map(pick).collect());
        }
        for (pos, (takes, gives, copies)) in copied.lambdas {
            let takes = takes.into_iter().map(pick).collect();
            self.facts.lambdas.insert(pos, (takes, pick(gives), copies));
        }
        for (pos, (wrap, texts)) in copied.wraps {
            self.facts.wraps.insert(pos, (wrap, pick(texts)));
        }
        self.facts.drops.extend(copied.drops);
        self.facts.held.extend(picked(copied.held));
        for (line, values) in copied.temps {
            let values = values
                .into_iter()
                .map(|(pos, texts)| (pos, pick(texts)))
                .collect();
            self.facts.temps.insert(line, values);
        }
        self.facts.dropped_now.extend(copied.dropped_now);
        self.facts.elses.extend(copied.elses);
        for (pos, (option, texts)) in copied.tries {
            self.facts.tries.insert(pos, (option, pick(texts)));
        }
        self.facts
    }
}

/// The facts of 1 read into `sheet`, each type written by `write`.
fn merge<C>(sheet: &mut Sheet<C>, found: &Found, write: &dyn Fn(&[Type]) -> C) {
    for (pos, types) in &found.names {
        sheet.names.insert(*pos, write(types));
    }
    for (pos, ty) in &found.gives {
        sheet.gives.insert(*pos, write(&[*ty]));
    }
    for (pos, types) in &found.numbers {
        sheet.numbers.insert(*pos, write(types));
    }
    for (pos, types) in &found.prefixes {
        sheet.prefixes.insert(*pos, write(types));
    }
    for (pos, uses) in &found.types {
        let Some(first) = uses.first() else {
            continue;
        };
        let each = (0..first.len())
            .map(|at| {
                let at_place: Vec<Type> = uses
                    .iter()
                    .filter_map(|types| types.get(at).copied())
                    .collect();
                write(&at_place)
            })
            .collect();
        sheet.types.insert(*pos, each);
    }
    sheet.dotted.extend(found.dotted.iter().copied());
    sheet.converted.extend(found.converted.iter().copied());
    sheet.of_self.extend(found.of_self.iter().copied());
    sheet.bare_calls.extend(found.bare_calls.iter().copied());
    sheet.changing.extend(found.changing.iter().copied());
    sheet.changed.extend(found.changed.iter().copied());
    sheet.lent.extend(found.lent.iter().copied());
    for (pos, (takes, gives, copies)) in &found.lambdas {
        let takes = takes.iter().map(|ty| write(&[*ty])).collect();
        sheet
            .lambdas
            .insert(*pos, (takes, write(&[*gives]), copies.clone()));
    }
    for (pos, (wrap, types)) in &found.wraps {
        sheet.wraps.insert(*pos, (*wrap, write(types)));
    }
    for (pos, names) in &found.drops {
        sheet.drops.insert(*pos, names.clone());
    }
    for (pos, ty) in &found.held {
        sheet.held.insert(*pos, write(&[*ty]));
    }
    for (line, values) in &found.temps {
        let values = values
            .iter()
            .map(|(pos, ty)| (*pos, write(&[*ty])))
            .collect();
        sheet.temps.insert(*line, values);
    }
    sheet.dropped_now.extend(found.dropped_now.iter().copied());
    for (pos, names) in &found.elses {
        sheet.elses.insert(*pos, names.clone());
    }
    for (pos, (option, ty)) in &found.tries {
        sheet.tries.insert(*pos, (*option, write(&[*ty])));
    }
}

/// The facts of 2 groups of copies as 1: each place keeps the texts that
/// fit both. A place only 1 of them has keeps its own.
fn fold(mut all: Sheet<Vec<String>>, one: Sheet<Vec<String>>) -> Sheet<Vec<String>> {
    fn both(known: &mut Vec<String>, other: &[String]) {
        known.retain(|text| other.contains(text));
    }
    let join = |map: &mut HashMap<Pos, Vec<String>>, other: HashMap<Pos, Vec<String>>| {
        for (pos, texts) in other {
            match map.get_mut(&pos) {
                Some(known) => both(known, &texts),
                None => {
                    map.insert(pos, texts);
                }
            }
        }
    };
    join(&mut all.names, one.names);
    join(&mut all.gives, one.gives);
    join(&mut all.numbers, one.numbers);
    join(&mut all.prefixes, one.prefixes);
    for (pos, each) in one.types {
        match all.types.get_mut(&pos) {
            Some(known) => {
                for (known, texts) in known.iter_mut().zip(&each) {
                    both(known, texts);
                }
            }
            None => {
                all.types.insert(pos, each);
            }
        }
    }
    for (pos, (takes, gives, copies)) in one.lambdas {
        match all.lambdas.get_mut(&pos) {
            Some(known) => {
                for (known, texts) in known.0.iter_mut().zip(&takes) {
                    both(known, texts);
                }
                both(&mut known.1, &gives);
            }
            None => {
                all.lambdas.insert(pos, (takes, gives, copies));
            }
        }
    }
    for (pos, (wrap, texts)) in one.wraps {
        match all.wraps.get_mut(&pos) {
            Some(known) => both(&mut known.1, &texts),
            None => {
                all.wraps.insert(pos, (wrap, texts));
            }
        }
    }
    all.dotted.extend(one.dotted);
    all.converted.extend(one.converted);
    all.of_self.extend(one.of_self);
    all.bare_calls.extend(one.bare_calls);
    all.changing.extend(one.changing);
    all.changed.extend(one.changed);
    all.lent.extend(one.lent);
    for (pos, names) in one.drops {
        all.drops.entry(pos).or_insert(names);
    }
    join(&mut all.held, one.held);
    for (line, values) in one.temps {
        match all.temps.get_mut(&line) {
            Some(known) => {
                for ((_, known), (_, texts)) in known.iter_mut().zip(&values) {
                    both(known, texts);
                }
            }
            None => {
                all.temps.insert(line, values);
            }
        }
    }
    all.dropped_now.extend(one.dropped_now);
    for (pos, names) in one.elses {
        all.elses.entry(pos).or_insert(names);
    }
    for (pos, (option, texts)) in one.tries {
        match all.tries.get_mut(&pos) {
            Some(known) => both(&mut known.1, &texts),
            None => {
                all.tries.insert(pos, (option, texts));
            }
        }
    }
    all
}

/// The text of the type that every one of `types` is. More than 1 type,
/// or none, varies.
fn written(tables: &Tables, types: &[Type]) -> Written {
    match one_type(types) {
        Some(ty) => {
            let text = tables.written_as(ty, None);
            if text.is_empty() {
                Written::Varies
            } else {
                Written::Is(text)
            }
        }
        None => Written::Varies,
    }
}

/// Each text that fits the type that every one of `types` is in a copy
/// with the types `told`: the type names whose type it is first, then the
/// type with the names in its parts, then the type alone. None fits more
/// than 1 type.
fn choices(tables: &Tables, types: &[Type], told: &Told) -> Vec<String> {
    let Some(ty) = one_type(types) else {
        return Vec::new();
    };
    let mut texts: Vec<String> = (0..told.count())
        .filter(|at| told.get(*at) == Some(ty) && told.name(*at) != "_")
        .map(|at| told.name(at).to_string())
        .collect();
    for text in [
        tables.written_as(ty, Some(told)),
        tables.written_as(ty, None),
    ] {
        if !text.is_empty() && !texts.contains(&text) {
            texts.push(text);
        }
    }
    texts
}

/// The 1 type every one of `types` is, None for more than 1 or none.
fn one_type(types: &[Type]) -> Option<Type> {
    let first = *types.first()?;
    types.iter().all(|ty| *ty == first).then_some(first)
}

impl Tables<'_> {
    /// A type as explicit code writes it. A part that is the type of a
    /// type name of `told` is written with the name. Empty for a type that
    /// is not known.
    pub(super) fn written_as(&self, ty: Type, told: Option<&Told>) -> String {
        if let Some(told) = told
            && let Some(at) = (0..told.count()).find(|at| told.get(*at) == Some(ty))
            && told.name(at) != "_"
        {
            return told.name(at).to_string();
        }
        let part = |ty: Type| self.written_as(ty, told);
        match ty {
            Type::Real | Type::Float32 | Type::Whole(_) => name_of(ty).unwrap_or_default(),
            Type::Bool => BOOL.to_string(),
            Type::Text => TEXT.to_string(),
            Type::Unit => VOID.to_string(),
            Type::Array(at) => format!("{ARRAY}<{}>", part(self.element(at))),
            Type::Dict(at) => {
                let (key, value) = self.entry(at);
                format!("{DICTIONARY}<{}, {}>", part(key), part(value))
            }
            Type::Function(at) => {
                let (takes, gives) = self.callable(at);
                let one = matches!(takes.as_slice(), [only] if !matches!(only, Type::Function(_)));
                let taken: Vec<String> = takes.iter().map(|ty| part(*ty)).collect();
                function_type(&taken, one, &part(gives))
            }
            Type::Heap(at) => format!("{HEAP}<{}>", part(self.heap_value(at))),
            Type::Weak(at) => format!("{WEAK}<{}>", part(self.heap_value(at))),
            Type::Handle(at) => self.handles[at].name.clone(),
            Type::Meta(meta) => meta.name().to_string(),
            Type::Struct(index) => self.struct_written(index, told),
            Type::Unknown | Type::Open(_) | Type::Args(_) => String::new(),
        }
    }

    /// The struct at `index` as explicit code writes it: a builder by what
    /// it builds, a copy of a template with its types, a struct of another
    /// library with the library in front.
    fn struct_written(&self, index: usize, told: Option<&Told>) -> String {
        let part = |ty: Type| self.written_as(ty, told);
        if let Some(made) = self.built.get(&index) {
            let case = made.case.map_or_else(String::new, |case| {
                format!(".{}", self.structs[made.owner].cases[case].name)
            });
            return format!("{BUILDER}<{}{case}>", part(Type::Struct(made.owner)));
        }
        let item = &self.structs[index];
        let name = match item.unit {
            Unit::Library(at) => format!("{}.{}", self.world.library_name(at), item.name),
            Unit::Own | Unit::Std => item.name.clone(),
        };
        match item.of.as_slice() {
            [Type::Unit] if task_type(&name) => format!("{name}<{VOID}>"),
            [] | [Type::Unit] => name,
            types => {
                let written: Vec<String> = types.iter().map(|ty| part(*ty)).collect();
                format!("{name}<{}>", written.join(", "))
            }
        }
    }
}

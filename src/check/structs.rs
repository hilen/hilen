//! The structs of a program: the ones that are no templates, and the
//! templates, which every use makes a copy of.

use super::{
    Tables, World,
    names::{Names, Seen},
    not_small,
    parents::{depth, fields_once, parents},
    template::{Generics, Named, Pattern, StructTemplate, Told, holds_nothing},
};
use crate::{
    ast::{self, ANY, ARRAY, BOOL, DICTIONARY, HEAP, List, TEXT, TypeName, WEAK},
    error::{Error, Unit},
    library::{is_heap_type, shared_type},
    meta::{BUILDER, Meta},
    names::is_small_case,
    number,
    typed::{Case, Field, Struct, Type},
};

/// Refuses a field or a value of a case with a reflection type, which
/// exists only while the program is built.
fn only_built(pattern: &Pattern, ty: &TypeName) -> Result<(), Error> {
    match pattern.meta() {
        Some(meta) => Err(Error::at(
            ty.pos,
            format!(
                "a struct cannot hold a `{}`, which exists only while the program is built",
                meta.name()
            ),
        )),
        None => Ok(()),
    }
}

impl<'a> Tables<'a> {
    pub(super) fn read_structs(&mut self, program: &'a ast::Program) -> Result<(), Error> {
        // Each struct of the source by its name, as its place in the list
        // of the source.
        let mut places: Names<usize> = Names::default();
        for (index, item) in program.structs.iter().enumerate() {
            let name = item.name.as_str();
            let reflection = Meta::named(name).is_some() || name == BUILDER;
            let built_in =
                number::named(name).is_some() || [BOOL, TEXT, ARRAY, DICTIONARY].contains(&name);
            if built_in || reflection || is_heap_type(name) {
                return Err(Error::at(
                    item.pos,
                    format!("`{name}` is built in and cannot be defined"),
                ));
            }
            if name == ANY {
                return Err(Error::at(
                    item.pos,
                    format!(
                        "`{ANY}` stands for any type in a template, so no struct can have the name"
                    ),
                ));
            }
            self.can_define(&places, "struct", name, item.pos)?;
            places.insert(item.pos.origin.unit(), name, index);
        }
        let world = self.world;
        let place = |ty: &TypeName| struct_place(world, &places, ty);
        let templates = templates(program, &place);
        let parents = parents(program, &place, &templates)?;
        fields_once(program, &parents)?;
        // The place of each struct in the list of structs, None for a
        // template.
        let mut typed = Vec::with_capacity(program.structs.len());
        for (item, template) in program.structs.iter().zip(&templates) {
            let unit = item.pos.origin.unit();
            let named = if *template {
                let names = if item.types.is_empty() {
                    vec![ANY]
                } else {
                    item.types.iter().map(|named| named.name.as_str()).collect()
                };
                self.struct_templates.push(StructTemplate {
                    source: item,
                    names,
                    fields: Vec::new(),
                    cases: Vec::new(),
                });
                Named::Template(self.struct_templates.len() - 1)
            } else {
                self.structs.push(Struct {
                    name: item.name.clone(),
                    fields: Vec::new(),
                    cases: Vec::new(),
                    unit,
                    origin: item.pos.origin,
                    of: Vec::new(),
                    text: None,
                    live: false,
                    drop: None,
                    same: None,
                    less: None,
                    hash: None,
                    copy: None,
                    parent: None,
                    written: Some((item.pos, item.last_line)),
                });
                self.labels.push(item.name.clone());
                self.copied.push(None);
                Named::Struct(self.structs.len() - 1)
            };
            typed.push(match named {
                Named::Struct(index) => Some(index),
                Named::Template(_) | Named::Handle(_) => None,
            });
            self.struct_names.insert(unit, &item.name, named);
        }
        let mut patterns = Vec::with_capacity(program.structs.len());
        for item in &program.structs {
            let mut generics = self.struct_generics(item)?;
            for (at, param) in item.types.iter().enumerate() {
                if let Some(default) = &param.default {
                    let mut earlier = generics.fixed();
                    earlier.names.truncate(at);
                    let pattern = self.pattern(default, &mut earlier)?;
                    only_built(&pattern, default)?;
                    if pattern == Pattern::Unit && item.cases.is_empty() {
                        return Err(Error::at(
                            default.pos,
                            "a struct field cannot default to Void",
                        ));
                    }
                }
            }
            let mut fields = Vec::with_capacity(item.fields.len());
            for (at, field) in item.fields.iter().enumerate() {
                if !is_small_case(&field.name) {
                    return Err(not_small("field", &field.name, field.pos));
                }
                if item.fields[..at]
                    .iter()
                    .any(|known| known.name == field.name)
                {
                    return Err(Error::at(
                        field.pos,
                        format!("field `{}` is used twice", field.name),
                    ));
                }
                let pattern = self.pattern(&field.ty, &mut generics)?;
                only_built(&pattern, &field.ty)?;
                fields.push(pattern);
            }
            let mut cases = Vec::with_capacity(item.cases.len());
            for (at, case) in item.cases.iter().enumerate() {
                if item.cases[..at].iter().any(|known| known.name == case.name) {
                    return Err(Error::at(
                        case.pos,
                        format!("case `{}` is defined twice", case.name),
                    ));
                }
                let mut data = Vec::with_capacity(case.data.len());
                for ty in &case.data {
                    let pattern = self.pattern(ty, &mut generics)?;
                    only_built(&pattern, ty)?;
                    data.push(pattern);
                }
                cases.push(data);
            }
            told_by_values(item, &fields, &cases)?;
            patterns.push((fields, cases));
        }
        holds_itself(program, &place, &parents)?;
        // A field can be the copy of a template struct, like `Pair<F64>`,
        // and a copy needs the fields of its template. So every template
        // gets its fields first.
        let mut plain = Vec::new();
        for (source, (item, (fields, cases))) in program.structs.iter().zip(patterns).enumerate() {
            match self.struct_names.of(item.pos.origin.unit(), &item.name) {
                Some(Named::Template(template)) => {
                    let found = &mut self.struct_templates[template];
                    found.fields = fields;
                    found.cases = cases;
                }
                Some(Named::Struct(index)) => plain.push((source, index, item, fields, cases)),
                Some(Named::Handle(_)) | None => {}
            }
        }
        // A child starts with the fields of its parent, so each parent is
        // made first.
        plain.sort_by_key(|(source, ..)| depth(&parents, *source));
        for (source, index, item, field_patterns, case_patterns) in plain {
            let parent = parents[source].and_then(|parent| typed[parent]);
            let mut fields = match parent {
                Some(parent) => self.structs[parent].fields.clone(),
                None => Vec::with_capacity(field_patterns.len()),
            };
            for (field, pattern) in item.fields.iter().zip(&field_patterns) {
                fields.push(Field {
                    source: field.details.as_ref().map(|_| field.pos),
                    name: field.name.clone(),
                    ty: self.make(pattern, &Told::default(), field.ty.pos)?,
                });
            }
            let mut cases = Vec::with_capacity(case_patterns.len());
            for (case, patterns) in item.cases.iter().zip(&case_patterns) {
                let mut data = Vec::with_capacity(patterns.len());
                for pattern in patterns {
                    data.push(self.make(pattern, &Told::default(), case.pos)?);
                }
                cases.push(Case {
                    name: case.name.clone(),
                    data,
                });
            }
            let made = &mut self.structs[index];
            made.fields = fields;
            made.cases = cases;
            made.parent = parent;
        }
        // The copy with types that are not known. The try of a template
        // works with it.
        for template in 0..self.struct_templates.len() {
            let pos = self.struct_templates[template].source.pos;
            self.struct_copy(template, Type::Unknown, pos)?;
        }
        Ok(())
    }

    /// The type names the fields and the cases of a struct can use.
    fn struct_generics(&self, item: &'a ast::Struct) -> Result<Generics<'a>, Error> {
        match self.struct_names.of(item.pos.origin.unit(), &item.name) {
            Some(Named::Template(_)) if !item.types.is_empty() => {
                let mut generics = Generics::default();
                self.declare(&item.types, &mut generics)?;
                Ok(generics.fixed())
            }
            Some(Named::Template(template)) => Ok(Generics::of_struct(
                &self.struct_templates[template].names,
                false,
            )),
            _ => Ok(Generics::default()),
        }
    }
}

/// Each type name a struct declares stands in a field or in a case, so
/// the values of a struct value tell its type.
fn told_by_values(
    item: &ast::Struct,
    fields: &[Pattern],
    cases: &[Vec<Pattern>],
) -> Result<(), Error> {
    for (at, named) in item.types.iter().enumerate() {
        let mut held = fields.iter().chain(cases.iter().flatten());
        if !held.any(|pattern| pattern.holds(at)) {
            return Err(Error::at(
                named.pos,
                format!(
                    "the type name `{}` stands in no field and no case of `{}`, so no value could tell its type",
                    named.name, item.name
                ),
            ));
        }
    }
    Ok(())
}

/// The struct of the source a written type names, by its place in the list
/// of the source. None for a type that is no struct and for a name that is
/// not clear, the pass that reads the types tells that mistake.
fn struct_place(world: &World, places: &Names<usize>, ty: &TypeName) -> Option<usize> {
    let viewer = ty.pos.origin.unit();
    match &ty.library {
        Some(library) => {
            let library = world.library(viewer, library)?;
            places.of(Unit::Library(library), &ty.name)
        }
        None => match places.seen(world, viewer, &ty.name) {
            Seen::One(index) => Some(index),
            Seen::None | Seen::Many(_) => None,
        },
    }
}

/// The types a struct names: the ones of its fields, and the ones of the
/// values of its cases.
fn types_in(item: &ast::Struct) -> impl Iterator<Item = &TypeName> {
    let fields = item.fields.iter().map(|field| &field.ty);
    fields.chain(item.cases.iter().flat_map(|case| &case.data))
}

/// Which structs are templates: one that declares type names in `< >`,
/// one that names `T` in a field or in a case, or one that holds a template
/// struct with no type in `< >`, which then has the `T` of the struct
/// around it. `place` gives the struct a written type names.
fn templates(program: &ast::Program, place: &impl Fn(&TypeName) -> Option<usize>) -> Vec<bool> {
    let mut found: Vec<bool> = program
        .structs
        .iter()
        .map(|item| {
            !item.types.is_empty()
                || (item.pos.origin.unit() == Unit::Std && shared_type(&item.name))
        })
        .collect();
    loop {
        let mut grew = false;
        for (index, item) in program.structs.iter().enumerate() {
            let names = |ty: &TypeName| names_any(ty, place, &found, program);
            if !found[index] && types_in(item).any(names) {
                found[index] = true;
                grew = true;
            }
        }
        if !grew {
            return found;
        }
    }
}

/// A written type has a `T` in it: the word itself, or a template struct
/// with no type in `< >` but a bare `Result`. An array, a dictionary and
/// a function have it when a type they name has it.
fn names_any(
    ty: &TypeName,
    place: &impl Fn(&TypeName) -> Option<usize>,
    templates: &[bool],
    program: &ast::Program,
) -> bool {
    if ty.library.is_none() && ty.name == ANY {
        return true;
    }
    let inner = |ty: &TypeName| names_any(ty, place, templates, program);
    match &ty.list {
        Some(List::Array(of)) => return inner(of),
        Some(List::Dict(key, value)) => return inner(key) || inner(value),
        Some(List::Function(takes, gives)) => return takes.iter().any(inner) || inner(gives),
        None => {}
    }
    if !ty.args.is_empty() {
        return ty.args.iter().any(inner);
    }
    place(ty).is_some_and(|index| {
        let item = &program.structs[index];
        templates[index]
            && !holds_nothing(item)
            && !item
                .types
                .first()
                .is_some_and(|param| param.default.is_some())
    })
}

/// A struct that holds itself would be a row of parts with no end, and so
/// would an enum. A type in `< >` counts too: a template struct holds a
/// value of its `T`. A parent counts too, a child holds its fields.
fn holds_itself(
    program: &ast::Program,
    place: &impl Fn(&TypeName) -> Option<usize>,
    parents: &[Option<usize>],
) -> Result<(), Error> {
    let named = |ty: &TypeName| {
        let mut found = Vec::new();
        structs_in(ty, program, place, &mut found);
        found
    };
    let inside: Vec<Vec<usize>> = program
        .structs
        .iter()
        .zip(parents)
        .map(|(item, parent)| types_in(item).flat_map(named).chain(*parent).collect())
        .collect();
    for (index, item) in program.structs.iter().enumerate() {
        let fields = item.fields.iter().map(|field| (field.pos, vec![&field.ty]));
        let cases = item
            .cases
            .iter()
            .map(|case| (case.pos, case.data.iter().collect()));
        for (pos, types) in fields.chain(cases) {
            let mut seen = vec![false; program.structs.len()];
            let holds = types
                .into_iter()
                .flat_map(named)
                .any(|inner| inner == index || holds(&inside, inner, index, &mut seen));
            if holds {
                let message = if item.cases.is_empty() {
                    format!(
                        "a struct cannot hold itself, but `{}` holds itself through this field",
                        item.name
                    )
                } else {
                    format!(
                        "an enum cannot hold itself, its value would never end, but `{}` holds itself through this case",
                        item.name
                    )
                };
                return Err(Error::at(pos, message));
            }
        }
    }
    Ok(())
}

/// The structs a written type names, by their place in the source. A heap
/// and a `Weak` hold only the address of their value, so they end the walk.
fn structs_in(
    ty: &TypeName,
    program: &ast::Program,
    place: &impl Fn(&TypeName) -> Option<usize>,
    found: &mut Vec<usize>,
) {
    if ty.library.is_none() && (ty.name == HEAP || ty.name == WEAK) {
        return;
    }
    if let Some(index) = place(ty) {
        found.push(index);
        let params = &program.structs[index].types;
        if !ty.args.is_empty() || params.first().is_some_and(|param| param.default.is_some()) {
            for param in params.iter().skip(ty.args.len()) {
                if let Some(default) = &param.default {
                    structs_in(default, program, place, found);
                }
            }
        }
    }
    for arg in &ty.args {
        structs_in(arg, program, place, found);
    }
}

/// The struct `from` has the struct `wanted` somewhere inside it. `inside`
/// are the structs each struct names in its fields.
fn holds(inside: &[Vec<usize>], from: usize, wanted: usize, seen: &mut [bool]) -> bool {
    if seen[from] {
        return false;
    }
    seen[from] = true;
    inside[from]
        .iter()
        .any(|inner| *inner == wanted || holds(inside, *inner, wanted, seen))
}

//! The structs of a program: the ones that are no templates, and the
//! templates, which every use makes a copy of.

use std::collections::HashMap;

use super::{
    Tables, defined_twice, not_small,
    template::{Named, StructTemplate},
};
use crate::{
    ast::{self, ANY, REAL, TypeName},
    error::Error,
    names::is_small_case,
    typed::{Field, Struct, Type},
};

impl<'a> Tables<'a> {
    pub(super) fn read_structs(&mut self, program: &'a ast::Program) -> Result<(), Error> {
        let mut places: HashMap<&str, usize> = HashMap::new();
        for (index, item) in program.structs.iter().enumerate() {
            let name = item.name.as_str();
            if name == REAL {
                return Err(Error::at(
                    item.pos,
                    format!("`{REAL}` is built in and cannot be defined"),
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
            if let Some(&known) = places.get(name) {
                let first = program.structs[known].pos;
                let plain = format!("struct `{name}` is defined twice");
                return Err(defined_twice(first, item.pos, &format!("`{name}`"), plain));
            }
            places.insert(name, index);
        }
        for (item, template) in program.structs.iter().zip(templates(program, &places)) {
            let named = if template {
                self.struct_templates.push(StructTemplate {
                    source: item,
                    fields: Vec::new(),
                });
                Named::Template(self.struct_templates.len() - 1)
            } else {
                self.structs.push(Struct {
                    name: item.name.clone(),
                    fields: Vec::new(),
                });
                self.labels.push(item.name.clone());
                self.copied.push(None);
                Named::Struct(self.structs.len() - 1)
            };
            self.struct_names.insert(&item.name, named);
        }
        let mut patterns = Vec::with_capacity(program.structs.len());
        for item in &program.structs {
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
                fields.push(self.pattern(&field.ty)?);
            }
            patterns.push(fields);
        }
        holds_itself(program, &places)?;
        // A field can be the copy of a template struct, like `Pair<R>`,
        // and a copy needs the fields of its template. So every template
        // gets its fields first.
        let mut plain = Vec::new();
        for (item, fields) in program.structs.iter().zip(patterns) {
            match self.struct_names.get(item.name.as_str()) {
                Some(Named::Template(template)) => self.struct_templates[*template].fields = fields,
                Some(Named::Struct(index)) => plain.push((*index, item, fields)),
                None => {}
            }
        }
        for (index, item, patterns) in plain {
            let mut fields = Vec::with_capacity(patterns.len());
            for (field, pattern) in item.fields.iter().zip(&patterns) {
                fields.push(Field {
                    name: field.name.clone(),
                    ty: self.make(pattern, None, field.ty.pos)?,
                });
            }
            self.structs[index].fields = fields;
        }
        // The copy with a `T` that is not known. The try of a template
        // works with it.
        for template in 0..self.struct_templates.len() {
            let pos = self.struct_templates[template].source.pos;
            self.struct_copy(template, Type::Unknown, pos)?;
        }
        Ok(())
    }
}

/// Which structs are templates: one that names `T` in a field, or that
/// holds a template struct with no type in `< >`, which then has the `T`
/// of the struct around it.
fn templates(program: &ast::Program, places: &HashMap<&str, usize>) -> Vec<bool> {
    let mut found = vec![false; program.structs.len()];
    loop {
        let mut grew = false;
        for (index, item) in program.structs.iter().enumerate() {
            let names = |field: &ast::Binding| names_any(&field.ty, places, &found);
            if !found[index] && item.fields.iter().any(names) {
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
/// with no type in `< >`.
fn names_any(ty: &TypeName, places: &HashMap<&str, usize>, templates: &[bool]) -> bool {
    if ty.name == ANY {
        return true;
    }
    match &ty.of {
        Some(of) => names_any(of, places, templates),
        None => places
            .get(ty.name.as_str())
            .is_some_and(|index| templates[*index]),
    }
}

/// A struct that holds itself would be a row of reals with no end. A type
/// in `< >` counts too: a template struct holds a value of its `T`.
fn holds_itself(program: &ast::Program, places: &HashMap<&str, usize>) -> Result<(), Error> {
    let named = |ty: &TypeName| {
        let mut found = Vec::new();
        structs_in(ty, places, &mut found);
        found
    };
    let inside: Vec<Vec<usize>> = program
        .structs
        .iter()
        .map(|item| {
            item.fields
                .iter()
                .flat_map(|field| named(&field.ty))
                .collect()
        })
        .collect();
    for (index, item) in program.structs.iter().enumerate() {
        for field in &item.fields {
            let mut seen = vec![false; program.structs.len()];
            let holds = named(&field.ty)
                .into_iter()
                .any(|inner| inner == index || holds(&inside, inner, index, &mut seen));
            if holds {
                return Err(Error::at(
                    field.pos,
                    format!(
                        "a struct cannot hold itself, but `{}` holds itself through this field",
                        item.name
                    ),
                ));
            }
        }
    }
    Ok(())
}

/// The structs a written type names, by their place in the source.
fn structs_in(ty: &TypeName, places: &HashMap<&str, usize>, found: &mut Vec<usize>) {
    if let Some(&index) = places.get(ty.name.as_str()) {
        found.push(index);
    }
    if let Some(of) = &ty.of {
        structs_in(of, places, found);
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

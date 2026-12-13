//! Structs with a parent, like `Dog: Animal { .. }`. A child holds the fields
//! of its parent first and takes its methods, but not its operators and not the
//! methods of `OWN_ONLY`. No method and no field of a child has the name of a
//! method it takes.

use super::{
    Tables,
    body::Scope,
    template::{Callee, Named, Pattern},
};
use crate::{
    ast::{self, BinaryOp, OWN_ONLY, TypeName},
    error::Error,
    library::is_heap_type,
    typed::{Expr, ExprKind, Type, size},
};

/// The parent of each struct of the source, by its place in the list of
/// the source. `place` gives the struct a written type names, and
/// `templates` says which structs are templates.
pub(super) fn parents(
    program: &ast::Program,
    place: &impl Fn(&TypeName) -> Option<usize>,
    templates: &[bool],
) -> Result<Vec<Option<usize>>, Error> {
    let mut found = Vec::with_capacity(program.structs.len());
    for (index, item) in program.structs.iter().enumerate() {
        let Some(ty) = &item.parent else {
            found.push(None);
            continue;
        };
        let child = &item.name;
        if templates[index] {
            return Err(Error::at(
                item.pos,
                format!("`{child}` has a parent, so it cannot be a template"),
            ));
        }
        let parent = place(ty).filter(|_| ty.list.is_none());
        let refused = |what: &str| {
            Err(Error::at(
                ty.pos,
                format!(
                    "`{}` is {what}, so `{child}` cannot have it as its parent",
                    ty.name
                ),
            ))
        };
        let Some(parent) = parent else {
            return refused("no struct");
        };
        if !program.structs[parent].cases.is_empty() {
            return refused("an enum");
        }
        if templates[parent] {
            return refused("a template");
        }
        found.push(Some(parent));
    }
    for (index, item) in program.structs.iter().enumerate() {
        let mut at = found[index];
        // A loop of parents that does not reach this struct is told at a
        // struct inside it.
        for _ in 0..found.len() {
            let Some(parent) = at else {
                break;
            };
            if parent == index {
                return Err(Error::at(
                    item.pos,
                    format!(
                        "`{}` cannot be its own parent, but its parents lead back to it",
                        item.name
                    ),
                ));
            }
            at = found[parent];
        }
    }
    Ok(found)
}

/// No field of a child has the name of a field of a parent.
pub(super) fn fields_once(program: &ast::Program, parents: &[Option<usize>]) -> Result<(), Error> {
    for (index, item) in program.structs.iter().enumerate() {
        let mut at = parents[index];
        while let Some(up) = at {
            let parent = &program.structs[up];
            let known = |name: &str| parent.fields.iter().any(|field| field.name == name);
            if let Some(field) = item.fields.iter().find(|field| known(&field.name)) {
                return Err(Error::at(
                    field.pos,
                    format!(
                        "`{}` has a field `{}` already, so `{}` cannot have one",
                        parent.name, field.name, item.name
                    ),
                ));
            }
            at = parents[up];
        }
    }
    Ok(())
}

/// How many parents stand above the struct at `at`.
pub(super) fn depth(parents: &[Option<usize>], at: usize) -> usize {
    let mut count = 0;
    let mut up = parents[at];
    while let Some(parent) = up {
        count += 1;
        up = parents[parent];
    }
    count
}

impl<'a> Tables<'a> {
    /// The struct `owner` is a parent of `child`, at any height.
    pub(super) fn inherits(&self, child: usize, owner: usize) -> bool {
        let mut at = self.structs[child].parent;
        while let Some(parent) = at {
            if parent == owner {
                return true;
            }
            at = self.structs[parent].parent;
        }
        false
    }

    /// The method with this name of the struct `owner`, its own or one it
    /// takes from a parent, with the struct that defines it.
    pub(super) fn method_of(&self, owner: usize, name: &str) -> Option<(Callee, usize)> {
        let mut at = owner;
        loop {
            if let Some(found) = self.own_method(at, name) {
                return Some((found, at));
            }
            match self.structs[at].parent {
                Some(parent) if !OWN_ONLY.contains(&name) => at = parent,
                _ => return None,
            }
        }
    }

    /// No method and no field of a child has the name of a method it takes
    /// from a parent.
    pub(super) fn nothing_replaced(&self, program: &'a ast::Program) -> Result<(), Error> {
        let taken = |owner: usize, name: &str| {
            if OWN_ONLY.contains(&name) {
                return None;
            }
            let parent = self.structs[owner].parent?;
            let (_, from) = self.method_of(parent, name)?;
            Some(format!(
                "`{}` takes the method `{name}` from `{}`",
                self.structs[owner].name, self.structs[from].name
            ))
        };
        for block in &program.impls {
            // `Heap` and `Weak` are built in and have no parents.
            if block.target.library.is_none() && is_heap_type(&block.target.name) {
                continue;
            }
            let (Pattern::Struct(owner), _) = self.owner(&block.target)? else {
                continue;
            };
            for method in &block.methods {
                let name = method.name.as_str();
                if OWN_ONLY.contains(&name) || BinaryOp::of_operator(name).is_some() {
                    continue;
                }
                if let Some(taken) = taken(owner, name) {
                    return Err(Error::at(
                        method.pos,
                        format!("{taken}, so it cannot have its own `{name}`"),
                    ));
                }
            }
        }
        for item in &program.structs {
            let unit = item.pos.origin.unit();
            let Some(Named::Struct(owner)) = self.struct_names.of(unit, &item.name) else {
                continue;
            };
            for field in &item.fields {
                if let Some(taken) = taken(owner, &field.name) {
                    return Err(Error::at(
                        field.pos,
                        format!("{taken}, so it cannot have a field `{}`", field.name),
                    ));
                }
            }
        }
        Ok(())
    }
}

impl Scope<'_> {
    /// The value a method is called on. For a method of a parent it is
    /// the part of the child that holds the fields of that parent.
    pub(super) fn as_owner(&self, callee: Callee, receiver: Expr) -> Expr {
        let tables = self.tables;
        let owner = match callee {
            Callee::Function(function) => tables.signatures[function].owner,
            Callee::Template(template) => match &tables.templates[template].owner {
                Some(Pattern::Struct(owner)) => Some(Type::Struct(*owner)),
                _ => None,
            },
        };
        let (Some(Type::Struct(owner)), Type::Struct(child)) = (owner, self.now(receiver.ty))
        else {
            return receiver;
        };
        if !tables.inherits(child, owner) {
            return receiver;
        }
        let ty = Type::Struct(owner);
        Expr {
            kind: ExprKind::Part {
                base: Box::new(receiver),
                reals: 0..size(&tables.structs, ty),
            },
            ty,
        }
    }
}

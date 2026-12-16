//! A bare name as a value: a local, a field or a method of `self`, a
//! constant, a function that takes no value, or a name of a library.

use super::super::{
    body::Scope, names::Seen, numbers::decide, reflect::type_value, template::Named,
};
use super::unknown;
use crate::{
    ast::{self, ExprKind as Source, PARAM, SECOND, TYPE_OF, TypeName},
    error::{Error, Pos, Unit},
    typed::{Expr, ExprKind, Type},
};

impl<'a> Scope<'a> {
    /// A bare name: a local, inside a method a field of its struct or a
    /// method of it that takes no value, a constant, or a function that
    /// takes no value. A local comes first, like in C++. A method or a
    /// function is called here, with no `()`.
    pub(super) fn variable(&mut self, name: &str, pos: Pos) -> Result<Expr, Error> {
        if let Some(index) = self.find(name) {
            if let Some(moved) = self.moved_away(index, pos) {
                return Err(moved);
            }
            if !self.part_read
                && let Some(moved) = self.part_moved(index, None, pos)
            {
                return Err(moved);
            }
            return Ok(self.local(index));
        }
        let tables = self.tables;
        if let Some(Type::Struct(owner)) = self.signature.owner {
            let fields = &tables.structs[owner].fields;
            if let Some(index) = fields.iter().position(|field| field.name == name) {
                self.note_self(pos);
                return Ok(self.field_of(self.local(0), owner, index));
            }
            // A function of the same name takes the name when only the
            // function takes no value.
            if let Some(method) = tables.method(owner, name) {
                let fits = tables.takes(method) == 0;
                if fits || matches!(tables.function(self.unit, name), Seen::None) {
                    self.note_self(pos);
                    self.note_bare_call(pos);
                    let receiver = self.local(0);
                    return self.read(method, Some(receiver), pos);
                }
            }
        }
        match tables.constant_names.seen(tables.world, self.unit, name) {
            Seen::One(index) if self.sees(index) => return self.constant_value(index, pos),
            Seen::Many(libraries) => return Err(tables.in_many(name, &libraries, pos)),
            Seen::One(_) | Seen::None => {}
        }
        match tables.function(self.unit, name) {
            Seen::One(function) => {
                self.note_bare_call(pos);
                self.read(function, None, pos)
            }
            Seen::Many(libraries) => Err(tables.in_many(name, &libraries, pos)),
            Seen::None if name == PARAM || name == SECOND => Err(Error::at(
                pos,
                format!(
                    "`{name}` is a value of a function written in place, and no function is needed here. A name that holds one has its type written, like `f: F64 -> F64 = 2 * {PARAM}`"
                ),
            )),
            Seen::None => {
                if self.type_name_value(name, pos)?.is_some() {
                    return Err(Error::at(
                        pos,
                        format!("`{name}` is a type, its `Type` is `{name}.{TYPE_OF}`"),
                    ));
                }
                Err(self
                    .unknown_case(name, pos)
                    .unwrap_or_else(|| Error::at(pos, format!("unknown name `{name}`"))))
            }
        }
    }

    /// The library a name in front of a dot means, by its place in the
    /// list: a library the code uses has the name, and the name is no value
    /// here. So a local name comes first.
    pub(in crate::check) fn library_of(&self, base: &ast::Expr) -> Option<usize> {
        let Source::Variable(name) = &base.kind else {
            return None;
        };
        if self.names_value(name) {
            return None;
        }
        self.tables.world.library(self.unit, name)
    }

    /// The name means a value here: a local, a field or a method of the
    /// struct of the method, a constant or a function.
    pub(in crate::check) fn names_value(&self, name: &str) -> bool {
        if self.find(name).is_some() {
            return true;
        }
        let tables = self.tables;
        if let Some(Type::Struct(owner)) = self.signature.owner {
            let fields = &tables.structs[owner].fields;
            if fields.iter().any(|field| field.name == name) || tables.method(owner, name).is_some()
            {
                return true;
            }
        }
        !matches!(
            tables.constant_names.seen(tables.world, self.unit, name),
            Seen::None
        ) || !matches!(tables.function(self.unit, name), Seen::None)
    }

    /// A name with its library in front of it and no `()`, like `geo.TAU`:
    /// a constant, or a function that takes no value, which is called here.
    pub(super) fn library_value(
        &mut self,
        library: usize,
        name: &str,
        pos: Pos,
    ) -> Result<Expr, Error> {
        let tables = self.tables;
        let unit = Unit::Library(library);
        if let Some(index) = tables.constant_names.of(unit, name) {
            return self.constant_value(index, pos);
        }
        // A struct of the library is a type, like a struct of the code
        // itself, and no value.
        if let Some(Named::Struct(_)) = tables.struct_names.of(unit, name) {
            let library = tables.world.library_name(library);
            return Err(Error::at(
                pos,
                format!("`{library}.{name}` is a type, its `Type` is `{library}.{name}.{TYPE_OF}`"),
            ));
        }
        match tables.functions.of(unit, name) {
            Some(function) => self.read(function, None, pos),
            None => Err(Error::at(
                pos,
                format!(
                    "the library `{}` has no `{name}`",
                    tables.world.library_name(library)
                ),
            )),
        }
    }

    /// The value of a constant, put in where its name stands at `pos`.
    pub(in crate::check) fn constant_value(
        &mut self,
        index: usize,
        pos: Pos,
    ) -> Result<Expr, Error> {
        let constants = &self.tables.constants;
        if let Some(start) = self.expanding.iter().position(|known| *known == index) {
            // Each constant of the ring needs the one behind it, and the
            // last one needs the first.
            let ring = &self.expanding[start..];
            let name = |at: usize| constants[at].source.name.as_str();
            let needs: Vec<String> = ring
                .iter()
                .zip(ring.iter().skip(1).chain(ring.first()))
                .map(|(one, next)| format!("`{}` needs `{}`", name(*one), name(*next)))
                .collect();
            return Err(Error::at(
                pos,
                format!(
                    "{}, a constant cannot be defined through itself",
                    needs.join(" and ")
                ),
            ));
        }
        let constant = &constants[index];
        let unit = constant.source.pos.origin.unit();
        let signature = &constant.signature;
        let mut expanding = self.expanding.clone();
        expanding.push(index);
        let tables = self.tables;
        // The value has its own reads. The second one tells a mistake
        // that stops the first one.
        let reading = decide(|reading| {
            let mut first = Scope::new(tables, signature, Some(index), unit, reading);
            first.expanding.clone_from(&expanding);
            drop(first.constant(constant.source));
            first.reading
        });
        let mut scope = Scope::new(tables, signature, Some(index), unit, reading);
        scope.expanding = expanding;
        let value = scope.constant(constant.source);
        self.waits.append(&mut scope.waits);
        self.wants.append(&mut scope.wants);
        self.closures.append(&mut scope.closures);
        let value = value?;
        // A value the checker knows stays bare, it folds with what is
        // around it. A number and a text stay constants, which the C names.
        let named = value.ty.is_number() || value.ty == Type::Text;
        if !named || index >= tables.declared_constants || matches!(value.kind, ExprKind::Known(_))
        {
            return Ok(value);
        }
        Ok(Expr {
            ty: value.ty,
            kind: ExprKind::Constant {
                index,
                value: Box::new(value),
            },
        })
    }

    /// The value of the constant `name`, when it holds a function.
    pub(super) fn held_function(&mut self, name: &str, pos: Pos) -> Result<Option<Expr>, Error> {
        let tables = self.tables;
        let Seen::One(index) = tables.constant_names.seen(tables.world, self.unit, name) else {
            return Ok(None);
        };
        if !self.sees(index) {
            return Ok(None);
        }
        let value = self.constant_value(index, pos)?;
        Ok(matches!(value.ty, Type::Function(_)).then_some(value))
    }

    /// The `Type` of the type `ty`, like the one of `Point.type` or
    /// `T.type`.
    pub(super) fn type_of(&mut self, ty: &TypeName, pos: Pos) -> Result<Expr, Error> {
        if ty.library.is_none()
            && ty.args.is_empty()
            && ty.list.is_none()
            && let Some(value) = self.type_name_value(&ty.name, pos)?
        {
            return Ok(value);
        }
        Ok(match self.written(ty)? {
            Type::Unknown => unknown(),
            found => type_value(found),
        })
    }
}

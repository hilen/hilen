//! The functions behind `static` in the block of a struct, which code
//! calls on the name of the type, like `Point.origin` or
//! `Heap.new(Point { x: 3 y: 4 })`. They see no `self`. A template struct
//! gives them its type names, like the `T` of `Heap`.

use super::{
    Tables, bodiless,
    body::Scope,
    template::{Callee, Generics, Named, Owner, Pattern},
};
use crate::{
    ast::{self, ANY, Body, COPY, DROP, ExprKind as Source, HEAP, TypeName, WEAK},
    error::{Error, Pos, Unit},
    library::is_heap_type,
    names::starts_capital,
    typed::Type,
};

impl<'a> Tables<'a> {
    /// Takes the block of functions of `Heap` or `Weak` of `std/heap.hl`
    /// into the tables, and says if the block is one. Each method and each
    /// `static` function is a template by the `T` of its type. The compiler
    /// calls the C of `copy` and `drop` itself, so no code calls them.
    pub(super) fn heap_block(&mut self, block: &'a ast::Impl) -> Result<bool, Error> {
        let target = &block.target;
        let std = block
            .methods
            .iter()
            .chain(&block.statics)
            .all(|function| function.pos.origin.unit() == Unit::Std);
        if target.library.is_some() || !is_heap_type(&target.name) || !std {
            return Ok(false);
        }
        let any = Box::new(Pattern::Param(0));
        let (owner, key) = if target.name == HEAP {
            (Pattern::Heap(any), Owner::Heap)
        } else {
            (Pattern::Weak(any), Owner::Weak)
        };
        let generics = Generics::of_struct(&[ANY], false);
        for method in &block.methods {
            if [COPY, DROP].contains(&method.name.as_str()) {
                continue;
            }
            let found = self.template(method, Some(owner.clone()), generics.clone())?;
            self.method_templates
                .insert((key, method.name.as_str()), self.templates.len());
            self.templates.push(found);
        }
        for function in &block.statics {
            let found = self.template(function, None, generics.clone())?;
            let callee = Callee::Template(self.templates.len());
            self.statics.insert((key, function.name.as_str()), callee);
            self.templates.push(found);
        }
        Ok(true)
    }

    /// Takes the `static` function of the struct `owner` into the tables.
    pub(super) fn add_static(
        &mut self,
        owner: &Pattern,
        generics: &Generics<'a>,
        target: &TypeName,
        function: &'a ast::Function,
    ) -> Result<(), Error> {
        let name = function.name.as_str();
        let key = match owner {
            Pattern::Text if function.pos.origin.unit() == Unit::Std => Owner::Type(Type::Text),
            Pattern::Struct(index) => Owner::Struct(*index),
            Pattern::Of(template, _) => Owner::Template(*template),
            _ => {
                return Err(Error::at(
                    function.pos,
                    format!(
                        "`{}` is built in, only a struct has `static` functions",
                        target.name
                    ),
                ));
            }
        };
        if self.statics.contains_key(&(key, name)) {
            return Err(Error::at(
                function.pos,
                format!(
                    "`static` function `{name}` is defined twice for `{}`",
                    target.name
                ),
            ));
        }
        if let Body::Foreign(_) = function.body {
            return Err(Error::at(function.pos, format!("`{name}` needs a body")));
        }
        let found = self.template(function, None, generics.clone())?;
        let callee = if found.generic() {
            let callee = Callee::Template(self.templates.len());
            self.templates.push(found);
            callee
        } else {
            bodiless(function)?;
            let signature = self.signature(&found, None)?;
            let callee = Callee::Function(self.signatures.len());
            self.signatures.push(signature);
            self.sources.push(function);
            callee
        };
        self.statics.insert((key, name), callee);
        Ok(())
    }
}

impl<'a> Scope<'a> {
    /// The template method `name` of a class of the standard library, of a
    /// heap, a `Weak`, an array or a dictionary, by its place in the
    /// templates. None for any other type and name.
    pub(super) fn class_method(&self, ty: Type, name: &str) -> Option<usize> {
        let key = match self.now(ty) {
            Type::Heap(_) => Owner::Heap,
            Type::Weak(_) => Owner::Weak,
            Type::Array(_) => Owner::Array,
            Type::Dict(_) => Owner::Dictionary,
            _ => return None,
        };
        self.tables.method_templates.get(&(key, name)).copied()
    }

    /// The `static` function `name` of the type that `base` names, like
    /// the `origin` of `Point.origin` or of `geo.Point.origin`. None when
    /// `base` names no struct. A type as a value has no fields and no
    /// methods, so a struct with no such function is a mistake at `pos`.
    pub(super) fn static_of(
        &self,
        base: &ast::Expr,
        name: &str,
        pos: Pos,
    ) -> Result<Option<Callee>, Error> {
        let (library, type_name) = match &base.kind {
            Source::Variable(type_name) if self.find(type_name).is_none() => (None, type_name),
            Source::Field {
                base: library,
                name: type_name,
            } if self.library_of(library).is_some() => {
                let Source::Variable(library) = &library.kind else {
                    return Ok(None);
                };
                (Some(library.clone()), type_name)
            }
            _ => return Ok(None),
        };
        if !starts_capital(type_name) {
            return Ok(None);
        }
        let ty = TypeName {
            library,
            name: type_name.clone(),
            pos: base.pos,
            args: Vec::new(),
            list: None,
        };
        let tables = self.tables;
        let key = match tables.named(&ty)? {
            Some(Named::Struct(index)) => Owner::Struct(index),
            Some(Named::Template(template)) => Owner::Template(template),
            None if ty.library.is_none() && ty.name == ast::TEXT => Owner::Type(Type::Text),
            None if ty.library.is_none() && ty.name == HEAP => Owner::Heap,
            None if ty.library.is_none() && ty.name == WEAK => Owner::Weak,
            Some(Named::Handle(_)) | None => return Ok(None),
        };
        if let Some(&function) = tables.statics.get(&(key, name)) {
            return Ok(Some(function));
        }
        let written = match &ty.library {
            Some(library) => format!("{library}.{}", ty.name),
            None => ty.name.clone(),
        };
        Err(Error::at(
            pos,
            format!("`{written}` has no `static` function `{name}`"),
        ))
    }
}

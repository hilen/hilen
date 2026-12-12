//! The functions behind `static` in the block of a struct, which code
//! calls on the name of the type, like `Point.origin` or
//! `Heap.new(Point { x: 3 y: 4 })`. They see no `self`. A template struct
//! gives them its type names, like the `T` of `Heap`.

/// The `static` function of `Heap` that makes a heap, and the one of `Weak`
/// that makes a `Weak` to a heap.
const NEW: &str = "new";
/// The `static` function of `Weak` that makes an empty `Weak`.
const EMPTY: &str = "empty";

use super::{
    Tables, bodiless,
    body::Scope,
    template::{Callee, Generics, Named, Owner, Pattern},
};
use crate::{
    ast::{self, ANY, Body, ExprKind as Source, HEAP, TypeName, WEAK},
    error::{Error, Pos, Unit},
    library::is_heap_type,
    names::starts_capital,
    typed::{Expr, Type},
};

impl<'a> Tables<'a> {
    /// Takes the block of functions of `Heap` or `Weak` of `std/heap.math`
    /// into the tables, and says if the block is one. A function with a
    /// body of Math code is a method of the type, and the compiler makes the
    /// ones with a body of `..`.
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
            if let Body::Hidden { .. } = method.body {
                continue;
            }
            let found = self.template(method, Some(owner.clone()), generics.clone())?;
            self.method_templates
                .insert((key, method.name.as_str()), self.templates.len());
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
    /// `Heap.new(x)`, `Weak.new(h)` and `Weak.empty`, the `static`
    /// functions of `std/heap.math` that the compiler makes. `args` are the
    /// values in `()`, None with no `()`. `types` are the types written in
    /// `< >`, like the `Point` of `Heap.new<Point>(p)`. None for any other
    /// call.
    pub(super) fn heap_static(
        &mut self,
        base: &'a ast::Expr,
        name: &str,
        args: Option<&'a [ast::Expr]>,
        types: &'a [Option<TypeName>],
        hint: Option<Type>,
        pos: Pos,
    ) -> Result<Option<Expr>, Error> {
        let Source::Variable(type_name) = &base.kind else {
            return Ok(None);
        };
        if self.find(type_name).is_some() || !matches!(type_name.as_str(), HEAP | WEAK) {
            return Ok(None);
        }
        // A type in `< >` says the type the value is a heap of.
        let told = match types {
            [] => None,
            [Some(held)] => {
                let ty = TypeName {
                    library: None,
                    name: type_name.clone(),
                    pos,
                    args: vec![held.clone()],
                    list: None,
                };
                Some(self.written(&ty)?)
            }
            _ => {
                return Err(Error::at(
                    pos,
                    format!("`{type_name}.{name}` takes 1 type in `< >`, like `<Node>`"),
                ));
            }
        };
        let hint = told.or(hint);
        Ok(Some(match (type_name.as_str(), name, args) {
            (HEAP, NEW, Some(args)) => self.heap_new(args, hint, pos)?,
            (WEAK, NEW, Some(args)) => self.weak_new(args, told, pos)?,
            (WEAK, EMPTY, None | Some([])) => self.empty_weak(hint, pos)?,
            _ => return Ok(None),
        }))
    }

    /// The method `name` of `std/heap.math` of a heap or a `Weak`, by its
    /// place in the templates. None for any other type and name.
    pub(super) fn heap_method(&self, ty: Type, name: &str) -> Option<usize> {
        let key = match self.now(ty) {
            Type::Heap(_) => Owner::Heap,
            Type::Weak(_) => Owner::Weak,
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

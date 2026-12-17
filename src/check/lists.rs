//! Arrays and dictionaries: their types, their values, an element or a
//! value by `[ ]`, and their methods.

use crate::check::compound::Family;
use super::{
    Tables,
    body::Scope,
    expr::unknown,
    typing::{ListContext, ListRule},
    known::{constant, known},
    template::{Callee, Named, Owner, Want},
};
use crate::{
    ast::{self, HASH, OPTION, Overload},
    error::{Error, Pos, Unit},
    meta::{Known, Meta},
    typed::{Expr, ExprKind, Type},
};

/// An array or a dictionary, as a message names it.
pub(super) fn list_kind(ty: Type) -> &'static str {
    match ty {
        Type::Dict(_) => "a dictionary",
        _ => "an array",
    }
}

/// The error for a key type that holds an array, a dictionary or a
/// function.
fn listed_key(pos: Pos) -> Error {
    Error::at(
        pos,
        "the key of a dictionary cannot hold an array, a dictionary, a function, a heap or a `Weak`",
    )
}

impl Tables<'_> {
    /// The type of an array of `element`.
    pub(super) fn array_of(&self, element: Type) -> Type {
        Type::Array(self.intern(Family::Array, &self.arrays, element, |ty| vec![*ty]))
    }

    /// The type of a dictionary from `key` to `value`.
    pub(super) fn dict_of(&self, key: Type, value: Type) -> Type {
        Type::Dict(self.intern(Family::Dictionary, &self.dicts, (key, value), |pair| vec![pair.0, pair.1]))
    }

    /// The element type of the array type at `at`.
    pub(super) fn element(&self, at: usize) -> Type {
        self.arrays.borrow()[at]
    }

    /// The key type and the value type of the dictionary type at `at`.
    pub(super) fn entry(&self, at: usize) -> (Type, Type) {
        self.dicts.borrow()[at]
    }

    /// A value of the type holds an array, a dictionary, a function, a
    /// heap or a `Weak` somewhere. None of them can be a part of a key.
    pub(super) fn holds_list(&self, ty: Type) -> bool {
        match ty {
            Type::Array(_) | Type::Dict(_) | Type::Function(_) | Type::Heap(_) | Type::Weak(_) => {
                true
            }
            Type::Struct(index) => {
                let item = &self.structs[index];
                let fields = item.fields.iter().map(|field| field.ty);
                let cases = item.cases.iter().flat_map(|case| case.data.iter().copied());
                fields.chain(cases).any(|inner| self.holds_list(inner))
            }
            Type::Real
            | Type::Float32
            | Type::Whole(_)
            | Type::Bool
            | Type::Text
            | Type::Handle(_)
            | Type::Unit
            | Type::Unknown
            | Type::Open(_)
            | Type::Meta(_)
            | Type::Args(_) => false,
        }
    }

    /// The type of reflection a value of the type holds somewhere, like
    /// the `Field` of `[Field]`. The program never holds one.
    pub(super) fn meta_in(&self, ty: Type) -> Option<Meta> {
        match ty {
            Type::Meta(meta) => Some(meta),
            Type::Array(at) => self.meta_in(self.element(at)),
            Type::Dict(at) => {
                let (key, value) = self.entry(at);
                self.meta_in(key).or_else(|| self.meta_in(value))
            }
            Type::Struct(index) => self.copied[index].and_then(|(_, of)| self.meta_in(of)),
            Type::Args(at) => self.args_at(at).into_iter().find_map(|ty| self.meta_in(ty)),
            _ => None,
        }
    }

    /// Refuses a key of a dictionary whose struct has its own `==` and no
    /// `hash`: 2 keys that are `==` need the same hash, and only the
    /// struct knows which of its parts its `==` reads.
    pub(super) fn key_hashes(&self, key: Type, pos: Pos) -> Result<(), Error> {
        let Type::Struct(index) = key else {
            return Ok(());
        };
        if self.has_overload(Overload::Equal, key) && self.method(index, HASH).is_none() {
            let name = self.type_name(key);
            return Err(Error::at(
                pos,
                format!(
                    "`{name}` has its own `==`, so as the key of a dictionary it needs its own `hash -> U64`, which gives 2 keys that are `==` the same hash"
                ),
            ));
        }
        Ok(())
    }

    /// Refuses a dictionary type in `ty` whose key holds an array or a
    /// dictionary. `pos` is where the type is written.
    pub(super) fn keys_fit(&self, ty: Type, pos: Pos) -> Result<(), Error> {
        match ty {
            Type::Array(at) => self.keys_fit(self.element(at), pos),
            Type::Heap(at) | Type::Weak(at) => self.keys_fit(self.heap_value(at), pos),
            Type::Dict(at) => {
                let (key, value) = self.entry(at);
                if self.holds_list(key) {
                    return Err(listed_key(pos));
                }
                self.key_hashes(key, pos)?;
                self.keys_fit(value, pos)
            }
            Type::Function(at) => {
                let (takes, gives) = self.callable(at);
                for ty in takes {
                    self.keys_fit(ty, pos)?;
                }
                self.keys_fit(gives, pos)
            }
            Type::Real
            | Type::Float32
            | Type::Whole(_)
            | Type::Bool
            | Type::Text
            | Type::Handle(_)
            | Type::Unit
            | Type::Struct(_)
            | Type::Unknown
            | Type::Open(_)
            | Type::Meta(_)
            | Type::Args(_) => Ok(()),
        }
    }

    /// The template of `Option` of the standard library.
    pub(super) fn option(&self) -> Option<usize> {
        match self.struct_names.of(Unit::Std, OPTION) {
            Some(Named::Template(template)) => Some(template),
            Some(Named::Struct(_) | Named::Handle(_)) | None => None,
        }
    }
}

impl<'a> Scope<'a> {
    fn element_type(&self, expected: Option<Type>, first: Type) -> Type {
        let rule = ListContext {
            empty: false,
            expected: expected.is_some(),
            known: expected.is_some_and(|ty| self.tables.settled(ty)),
            unknown: false,
        }.decide();
        match rule {
            ListRule::Context => expected.unwrap(),
            ListRule::First => first,
            _ => unreachable!("invalid list element rule"),
        }
    }

    fn empty_list(&self, hint: Option<Type>, expected: bool, kind: ExprKind, pos: Pos) -> Result<Expr, Error> {
        let rule = ListContext {
            empty: true, expected, known: false, unknown: hint == Some(Type::Unknown),
        }.decide();
        match rule {
            ListRule::Context => Ok(Expr { kind, ty: hint.unwrap() }),
            ListRule::Wait => Ok(unknown()),
            ListRule::Missing => Err(Error::at(pos, match kind {
                ExprKind::Array(_) => "an empty array needs its type written, like `xs: [F64] = []`",
                _ => "an empty dictionary needs its type written, like `d: [F64: F64] = [:]`",
            })),
            ListRule::First => unreachable!("empty list has no first value"),
        }
    }

    /// The type `Option` of a value of the type `of`. None while that copy
    /// of `Option` is not made yet: the checker is asked for it, and reads
    /// the body again once it is there.
    pub(super) fn option_of(&mut self, of: Type, pos: Pos) -> Result<Option<Type>, Error> {
        let tables = self.tables;
        let Some(template) = tables.option() else {
            return Err(Error::at(pos, "the standard library has no `Option`"));
        };
        if let Some(owner) = tables.struct_copies.find(template, of, 0) {
            return Ok(Some(Type::Struct(owner)));
        }
        self.wants.push(Want::Struct { template, of, pos });
        Ok(None)
    }

    /// An array value, like `[3 1 4]`. `hint` is the type of its place,
    /// when it is known.
    pub(super) fn array(
        &mut self,
        elements: &'a [ast::Expr],
        hint: Option<Type>,
        pos: Pos,
    ) -> Result<Expr, Error> {
        let tables = self.tables;
        let wanted = match hint {
            Some(Type::Array(at)) => Some(tables.element(at)),
            _ => None,
        };
        let Some((first, rest)) = elements.split_first() else {
            return self.empty_list(hint, wanted.is_some(), ExprKind::Array(Vec::new()), pos);
        };
        let first = match wanted {
            Some(element) => self.typed(first, element)?,
            None => {
                let found = self.value(first)?;
                self.stored_element(found, first.pos)?
            }
        };
        let element = self.element_type(wanted, first.ty);
        let mut values = vec![first];
        for value in rest {
            values.push(self.typed(value, element)?);
        }
        // Written numbers that nothing gave a type have their own now.
        let element = self.pin(element);
        Ok(Expr {
            kind: ExprKind::Array(values),
            ty: tables.array_of(element),
        })
    }

    /// A dictionary value, like `[V4: 32 V6: 128]`. `hint` is the type of
    /// its place, when it is known.
    pub(super) fn dict(
        &mut self,
        entries: &'a [(ast::Expr, ast::Expr)],
        hint: Option<Type>,
        pos: Pos,
    ) -> Result<Expr, Error> {
        let tables = self.tables;
        let wanted = match hint {
            Some(Type::Dict(at)) => Some(tables.entry(at)),
            _ => None,
        };
        let Some(((key, value), rest)) = entries.split_first() else {
            return self.empty_list(hint, wanted.is_some(), ExprKind::Dict(Vec::new()), pos);
        };
        let (key, value) = match wanted {
            Some((key_type, value_type)) => {
                (self.typed(key, key_type)?, self.typed(value, value_type)?)
            }
            None => {
                let first = self.value(key)?;
                let first = self.stored_element(first, key.pos)?;
                let second = self.value(value)?;
                (first, self.stored_element(second, value.pos)?)
            }
        };
        let key_type = self.element_type(wanted.map(|pair| pair.0), key.ty);
        let value_type = self.element_type(wanted.map(|pair| pair.1), value.ty);
        if tables.holds_list(key_type) {
            return Err(listed_key(entries[0].0.pos));
        }
        tables.key_hashes(key_type, entries[0].0.pos)?;
        let mut values = vec![(key, value)];
        for (key, value) in rest {
            values.push((self.typed(key, key_type)?, self.typed(value, value_type)?));
        }
        let (key_type, value_type) = (self.pin(key_type), self.pin(value_type));
        Ok(Expr {
            kind: ExprKind::Dict(values),
            ty: tables.dict_of(key_type, value_type),
        })
    }

    /// `xs[i]`, an element of an array, or `bits[k]`, the value of a key.
    pub(super) fn index(
        &mut self,
        base: &'a ast::Expr,
        index: &'a ast::Expr,
        pos: Pos,
    ) -> Result<Expr, Error> {
        let base = self.value(base)?;
        let base = self.through(base);
        let tables = self.tables;
        let (kind, ty) = match base.ty {
            Type::Array(at) => {
                let index = self.place_in_array(index)?;
                if let ExprKind::Known(Known::List(items)) = &base.kind {
                    let element = tables.element(at);
                    let at = match constant(&index) {
                        Some(Known::Whole(at)) => usize::try_from(at).ok(),
                        _ => None,
                    };
                    match at.and_then(|at| items.get(at)) {
                        Some(item) => return Ok(known(item.clone(), element)),
                        None if at.is_some() => {
                            return Err(Error::at(
                                pos,
                                format!(
                                    "this index is not in the {} elements of the array",
                                    items.len()
                                ),
                            ));
                        }
                        None if tables.meta_in(element).is_some() => {
                            return Err(Error::at(
                                pos,
                                format!(
                                    "a `{}` is picked only by an index known while the program is built",
                                    self.type_name(element)
                                ),
                            ));
                        }
                        None => {}
                    }
                }
                let kind = ExprKind::Element {
                    base: Box::new(base),
                    index: Box::new(index),
                };
                (kind, tables.element(at))
            }
            Type::Dict(at) => {
                let (key_type, value_type) = tables.entry(at);
                let key = self.lent(index, key_type, false)?;
                let kind = ExprKind::Value {
                    base: Box::new(base),
                    key: Box::new(key),
                };
                (kind, value_type)
            }
            // The value is not known yet. Its place stays, so a new value
            // for it still finds the local it is in.
            Type::Unknown | Type::Args(_) => {
                let index = self.value(index)?;
                let kind = ExprKind::Element {
                    base: Box::new(base),
                    index: Box::new(index),
                };
                (kind, Type::Unknown)
            }
            Type::Struct(_) => return self.struct_index(base, index, pos),
            Type::Real
            | Type::Float32
            | Type::Whole(_)
            | Type::Open(_)
            | Type::Bool
            | Type::Text
            | Type::Unit
            | Type::Function(_)
            | Type::Handle(_)
            | Type::Heap(_)
            | Type::Weak(_)
            | Type::Meta(_) => {
                return Err(Error::at(
                    pos,
                    format!(
                        "{} has no elements, only an array or a dictionary has `[ ]`",
                        self.a(base.ty)
                    ),
                ));
            }
        };
        Ok(Expr { kind, ty })
    }

    /// The index of an element of an array: a whole number of any type.
    pub(super) fn place_in_array(&mut self, source: &'a ast::Expr) -> Result<Expr, Error> {
        let found = self.value(source)?;
        match self.now(found.ty) {
            Type::Whole(_) | Type::Open(_) | Type::Unknown => Ok(found),
            other => Err(Error::at(
                source.pos,
                format!(
                    "the index of an array is a whole number, but this is {}",
                    self.a(other)
                ),
            )),
        }
    }

    /// The method `name` of the standard library of the array or the
    /// dictionary type `ty`: one of a block of that 1 type, like
    /// `Array<Text> { .. }`, else one of the class. None when neither has
    /// it. A method only another type has is a mistake at `pos`.
    pub(super) fn list_callee(
        &self,
        ty: Type,
        name: &str,
        pos: Pos,
    ) -> Result<Option<Callee>, Error> {
        let tables = self.tables;
        let ty = self.now(ty);
        if let Some(&function) = tables.methods.get(&(Owner::Type(ty), name)) {
            return Ok(Some(Callee::Function(function)));
        }
        if let Some(template) = self.class_method(ty, name) {
            return Ok(Some(Callee::Template(template)));
        }
        let other = tables
            .methods
            .keys()
            .find_map(|(owner, known)| match owner {
                Owner::Type(other @ (Type::Array(_) | Type::Dict(_)))
                    if *known == name && list_kind(*other) == list_kind(ty) =>
                {
                    Some(*other)
                }
                _ => None,
            });
        match other {
            Some(other) => Err(Error::at(
                pos,
                format!(
                    "`{name}` is a method of `{}`, but this is {}",
                    tables.type_name(other),
                    self.a(ty)
                ),
            )),
            None => Ok(None),
        }
    }

    /// A method of the standard library of an array or a dictionary
    /// called with no `()`, like `xs.sorted`. None when it has none.
    pub(super) fn std_list_member(
        &mut self,
        base: Expr,
        name: &str,
        pos: Pos,
    ) -> Result<Option<Expr>, Error> {
        let Some(callee) = self.list_callee(base.ty, name, pos)? else {
            return Ok(None);
        };
        if self.tables.takes(callee) != 0 {
            return Err(Error::at(
                pos,
                format!(
                    "`{name}` of {} is called with `()`",
                    list_kind(self.now(base.ty))
                ),
            ));
        }
        self.read(callee, Some(base), pos).map(Some)
    }

    /// A method of the standard library of an array or a dictionary
    /// called with `()`, like `xs.insert(0, 2)`. None when it has none.
    pub(super) fn std_list_method(
        &mut self,
        base: Expr,
        name: &str,
        args: &'a [ast::Expr],
        pos: Pos,
    ) -> Result<Option<Expr>, Error> {
        let Some(callee) = self.list_callee(base.ty, name, pos)? else {
            return Ok(None);
        };
        if self.tables.takes(callee) == 0 && !args.is_empty() {
            return Err(Error::at(pos, format!("`{name}` takes no value")));
        }
        self.invoke(callee, Some(base), args, pos).map(Some)
    }
}

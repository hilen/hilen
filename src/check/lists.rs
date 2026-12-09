//! Arrays and dictionaries: their types, their values, an element or a
//! value by `[ ]`, and their built in methods.

use super::{
    Tables,
    body::Scope,
    call::wrong_count,
    expr::unknown,
    template::{Named, Want},
};
use crate::{
    ast::{self, OPTION},
    error::{Error, Pos, Unit},
    typed::{Builtin, Expr, ExprKind, Type},
};

/// The error for a key type that holds an array or a dictionary.
fn listed_key(pos: Pos) -> Error {
    Error::at(
        pos,
        "the key of a dictionary cannot hold an array or a dictionary",
    )
}

impl Tables<'_> {
    /// The type of an array of `element`.
    pub(super) fn array_of(&self, element: Type) -> Type {
        let mut arrays = self.arrays.borrow_mut();
        let at = match arrays.iter().position(|known| *known == element) {
            Some(at) => at,
            None => {
                arrays.push(element);
                arrays.len() - 1
            }
        };
        Type::Array(at)
    }

    /// The type of a dictionary from `key` to `value`.
    pub(super) fn dict_of(&self, key: Type, value: Type) -> Type {
        let mut dicts = self.dicts.borrow_mut();
        let pair = (key, value);
        let at = match dicts.iter().position(|known| *known == pair) {
            Some(at) => at,
            None => {
                dicts.push(pair);
                dicts.len() - 1
            }
        };
        Type::Dict(at)
    }

    /// The element type of the array type at `at`.
    pub(super) fn element(&self, at: usize) -> Type {
        self.arrays.borrow()[at]
    }

    /// The key type and the value type of the dictionary type at `at`.
    pub(super) fn entry(&self, at: usize) -> (Type, Type) {
        self.dicts.borrow()[at]
    }

    /// A value of the type holds an array or a dictionary somewhere.
    pub(super) fn holds_list(&self, ty: Type) -> bool {
        match ty {
            Type::Array(_) | Type::Dict(_) => true,
            Type::Struct(index) => {
                let item = &self.structs[index];
                let fields = item.fields.iter().map(|field| field.ty);
                let cases = item.cases.iter().flat_map(|case| case.data.iter().copied());
                fields.chain(cases).any(|inner| self.holds_list(inner))
            }
            Type::Real | Type::Bool | Type::Text | Type::Unit | Type::Unknown => false,
        }
    }

    /// Refuses a dictionary type in `ty` whose key holds an array or a
    /// dictionary. `pos` is where the type is written.
    pub(super) fn keys_fit(&self, ty: Type, pos: Pos) -> Result<(), Error> {
        match ty {
            Type::Array(at) => self.keys_fit(self.element(at), pos),
            Type::Dict(at) => {
                let (key, value) = self.entry(at);
                if self.holds_list(key) {
                    return Err(listed_key(pos));
                }
                self.keys_fit(value, pos)
            }
            Type::Real | Type::Bool | Type::Text | Type::Unit | Type::Struct(_) | Type::Unknown => {
                Ok(())
            }
        }
    }

    /// The template of `Option` of the standard library.
    fn option(&self) -> Option<usize> {
        match self.struct_names.of(Unit::Std, OPTION) {
            Some(Named::Template(template)) => Some(template),
            Some(Named::Struct(_)) | None => None,
        }
    }
}

impl<'a> Scope<'a> {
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
            return match hint {
                Some(ty @ Type::Array(_)) => Ok(Expr {
                    kind: ExprKind::Array(Vec::new()),
                    ty,
                }),
                Some(Type::Unknown) => Ok(unknown()),
                _ => Err(Error::at(
                    pos,
                    "an empty array needs its type written, like `xs: [R] = []`",
                )),
            };
        };
        let first = match wanted {
            Some(element) => self.typed(first, element)?,
            None => self.value(first)?,
        };
        let element = wanted
            .filter(|element| tables.settled(*element))
            .unwrap_or(first.ty);
        let mut values = vec![first];
        for value in rest {
            values.push(self.typed(value, element)?);
        }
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
            return match hint {
                Some(ty @ Type::Dict(_)) => Ok(Expr {
                    kind: ExprKind::Dict(Vec::new()),
                    ty,
                }),
                Some(Type::Unknown) => Ok(unknown()),
                _ => Err(Error::at(
                    pos,
                    "an empty dictionary needs its type written, like `d: [R: R] = [:]`",
                )),
            };
        };
        let (key, value) = match wanted {
            Some((key_type, value_type)) => {
                (self.typed(key, key_type)?, self.typed(value, value_type)?)
            }
            None => (self.value(key)?, self.value(value)?),
        };
        let settled = |ty: Type| tables.settled(ty);
        let key_type = wanted
            .map(|(ty, _)| ty)
            .filter(|ty| settled(*ty))
            .unwrap_or(key.ty);
        let value_type = wanted
            .map(|(_, ty)| ty)
            .filter(|ty| settled(*ty))
            .unwrap_or(value.ty);
        if tables.holds_list(key_type) {
            return Err(listed_key(entries[0].0.pos));
        }
        let mut values = vec![(key, value)];
        for (key, value) in rest {
            values.push((self.typed(key, key_type)?, self.typed(value, value_type)?));
        }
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
        let tables = self.tables;
        let (kind, ty) = match base.ty {
            Type::Array(at) => {
                let index = self.typed(index, Type::Real)?;
                let kind = ExprKind::Element {
                    base: Box::new(base),
                    index: Box::new(index),
                };
                (kind, tables.element(at))
            }
            Type::Dict(at) => {
                let (key_type, value_type) = tables.entry(at);
                let key = self.typed(index, key_type)?;
                let kind = ExprKind::Value {
                    base: Box::new(base),
                    key: Box::new(key),
                };
                (kind, value_type)
            }
            // The value is not known yet. Its place stays, so a new value
            // for it still finds the local it is in.
            Type::Unknown => {
                let index = self.value(index)?;
                let kind = ExprKind::Element {
                    base: Box::new(base),
                    index: Box::new(index),
                };
                (kind, Type::Unknown)
            }
            Type::Real | Type::Bool | Type::Text | Type::Unit | Type::Struct(_) => {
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

    /// A built in method of an array or a dictionary called with no `()`,
    /// like `xs.count`. None when it has no such method.
    pub(super) fn list_member(&self, base: Expr, name: &str) -> Option<Expr> {
        let tables = self.tables;
        let keys = match base.ty {
            Type::Dict(at) => Some(tables.array_of(tables.entry(at).0)),
            _ => None,
        };
        let (op, ty) = match name {
            "count" => (Builtin::Count, Type::Real),
            "is_empty" => (Builtin::Empty, Type::Bool),
            "keys" => (Builtin::Keys, keys?),
            _ => return None,
        };
        Some(Expr {
            kind: ExprKind::Builtin {
                op,
                args: vec![base],
                changed: None,
            },
            ty,
        })
    }

    /// A built in method of an array or a dictionary with `()`, like
    /// `xs.append(2)` or `bits.get(V4)`.
    pub(super) fn list_method(
        &mut self,
        base: Expr,
        name: &str,
        args: &'a [ast::Expr],
        pos: Pos,
    ) -> Result<Expr, Error> {
        let tables = self.tables;
        let kind = match base.ty {
            Type::Array(_) => "an array",
            _ => "a dictionary",
        };
        let (op, needed) = match (base.ty, name) {
            (Type::Array(at), "append") => (Builtin::Append, tables.element(at)),
            (Type::Dict(at), "contains") => (Builtin::Contains, tables.entry(at).0),
            (Type::Dict(at), "get") => (Builtin::Get, tables.entry(at).0),
            (Type::Dict(at), "remove") => (Builtin::Remove, tables.entry(at).0),
            _ => {
                let problem = if self.list_member(base, name).is_some() {
                    format!("`{name}` takes no value, so it is called with no `()`")
                } else {
                    format!("{kind} has no method `{name}`")
                };
                return Err(Error::at(pos, problem));
            }
        };
        let [arg] = args else {
            return Err(wrong_count(name, 1, args.len(), pos));
        };
        let value = self.typed(arg, needed)?;
        let ty = match (op, base.ty) {
            (Builtin::Contains, _) => Type::Bool,
            (Builtin::Get, Type::Dict(at)) => {
                let value_type = tables.entry(at).1;
                let Some(template) = tables.option() else {
                    return Err(Error::at(pos, "the standard library has no `Option`"));
                };
                match tables.struct_copies.get(&(template, value_type)) {
                    Some(&owner) => Type::Struct(owner),
                    None => {
                        self.wants.push(Want::Struct {
                            template,
                            of: value_type,
                            pos,
                        });
                        return Ok(unknown());
                    }
                }
            }
            _ => Type::Unit,
        };
        // `append` and `remove` change what they are called on.
        let changed = if matches!(op, Builtin::Append | Builtin::Remove) {
            let why = format!("`{name}` changes {kind}");
            let Some(place) = self.place(&base) else {
                return Err(Error::at(
                    pos,
                    format!("{why} and can only be called on a variable"),
                ));
            };
            if let Some(what) = self.fixed(&place, pos) {
                return Err(Error::at(
                    pos,
                    format!("{why}, and {what}, which cannot change"),
                ));
            }
            Some(place)
        } else {
            None
        };
        Ok(Expr {
            kind: ExprKind::Builtin {
                op,
                args: vec![base, value],
                changed,
            },
            ty,
        })
    }

    /// `+` of 2 arrays of the same type: an array of the elements of both.
    pub(super) fn join(&self, left: Expr, right: Expr, pos: Pos) -> Result<Expr, Error> {
        if !self.tables.same(left.ty, right.ty) {
            return Err(Error::at(
                pos,
                format!(
                    "`+` joins 2 arrays of the same type, but these are {} and {}",
                    self.a(left.ty),
                    self.a(right.ty)
                ),
            ));
        }
        let ty = left.ty;
        Ok(Expr {
            kind: ExprKind::Builtin {
                op: Builtin::Join,
                args: vec![left, right],
                changed: None,
            },
            ty,
        })
    }
}

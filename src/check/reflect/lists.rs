//! The methods of an array the checker knows, like `info.fields`. The
//! checker runs them while it builds, and a function written in place runs
//! on each element there.

use super::{held, truth, whole};
use crate::{
    ast,
    check::{
        body::Scope,
        call::wrong_count,
        captures::{names, read_names},
        functions::VALUES,
        known::{constant, known},
    },
    error::{Error, Pos},
    meta::Known,
    number::Whole,
    typed::{Expr, Type},
};

/// What a message says of a method that changes an array.
fn fixed_list(name: &str, pos: Pos) -> Error {
    Error::at(
        pos,
        format!(
            "`{name}` changes its array, and this array is known while the program is built, so it cannot change"
        ),
    )
}

fn index(value: &Known) -> Option<usize> {
    match value {
        Known::Whole(value) => usize::try_from(*value).ok(),
        _ => None,
    }
}

impl<'a> Scope<'a> {
    /// A method with no `()` of a known array, like `info.fields.count`.
    /// None for a name that is no such method.
    pub(in crate::check) fn known_list_member(
        &mut self,
        base: &Expr,
        items: Vec<Known>,
        name: &str,
        pos: Pos,
    ) -> Result<Option<Expr>, Error> {
        let Type::Array(at) = base.ty else {
            return Ok(None);
        };
        let element = self.tables.element(at);
        Ok(Some(match name {
            "count" => whole(items.len()),
            "is_empty" => truth(items.is_empty()),
            "first" | "last" => {
                let found = if name == "first" {
                    items.first()
                } else {
                    items.last()
                };
                let value = found.map(|value| (value.clone(), element));
                self.known_option(value, element, pos)?
            }
            "reversed" => {
                let mut items = items;
                items.reverse();
                known(Known::List(items), base.ty)
            }
            "sorted" => {
                let mut items = items;
                let ordered = items.iter().all(|item| matches!(item, Known::Whole(_)))
                    || items.iter().all(|item| matches!(item, Known::Text(_)));
                if !ordered {
                    return Err(Error::at(
                        pos,
                        format!(
                            "`sorted` puts numbers or texts in order, but this is {}. Say the order with `sorted_by`",
                            self.a(base.ty)
                        ),
                    ));
                }
                items.sort_by(|one, other| match (one, other) {
                    (Known::Whole(one), Known::Whole(other)) => one.cmp(other),
                    (Known::Text(one), Known::Text(other)) => one.as_bytes().cmp(other.as_bytes()),
                    _ => std::cmp::Ordering::Equal,
                });
                known(Known::List(items), base.ty)
            }
            "pop" | "shrink_to_fit" => return Err(fixed_list(name, pos)),
            _ => return Ok(None),
        }))
    }

    /// A method with `()` of a known array, like
    /// `info.fields.filter(a.type == F64)`. None for a name that is no such
    /// method.
    pub(in crate::check) fn known_list_method(
        &mut self,
        base: &Expr,
        items: Vec<Known>,
        name: &str,
        args: &'a [ast::Expr],
        pos: Pos,
    ) -> Result<Option<Expr>, Error> {
        let Type::Array(at) = base.ty else {
            return Ok(None);
        };
        if args.is_empty()
            && let Some(found) = self.known_list_member(base, items.clone(), name, pos)?
        {
            return Ok(Some(found));
        }
        let element = self.tables.element(at);
        let one = |args: &'a [ast::Expr]| match args {
            [arg] => Ok(arg),
            _ => Err(wrong_count(name, 1, args.len(), pos)),
        };
        Ok(Some(match name {
            "contains" | "index_of" => {
                let wanted = self.known_arg(one(args)?, element)?;
                let found = items.iter().position(|item| *item == wanted);
                if name == "contains" {
                    truth(found.is_some())
                } else {
                    let value = found.map(|at| (Known::Whole(at as i128), Type::Whole(Whole::I64)));
                    self.known_option(value, Type::Whole(Whole::I64), pos)?
                }
            }
            "slice" => {
                let [from, to] = args else {
                    return Err(wrong_count(name, 2, args.len(), pos));
                };
                let from = self.known_arg(from, Type::Whole(Whole::I64))?;
                let to = self.known_arg(to, Type::Whole(Whole::I64))?;
                match (index(&from), index(&to)) {
                    (Some(from), Some(to)) if from <= to && to < items.len() => {
                        known(Known::List(items[from..=to].to_vec()), base.ty)
                    }
                    _ => {
                        return Err(Error::at(
                            pos,
                            format!(
                                "this slice does not fit the {} elements of the array",
                                items.len()
                            ),
                        ));
                    }
                }
            }
            "join" => {
                let separator = self.known_arg(one(args)?, Type::Text)?;
                let (Known::Text(separator), true) = (separator, element == Type::Text) else {
                    return Err(Error::at(
                        pos,
                        format!(
                            "`join` makes 1 text of an array of texts, but this is {}",
                            self.a(base.ty)
                        ),
                    ));
                };
                let texts: Vec<&str> = items
                    .iter()
                    .filter_map(|item| match item {
                        Known::Text(text) => Some(text.as_str()),
                        _ => None,
                    })
                    .collect();
                known(Known::Text(texts.join(&separator)), Type::Text)
            }
            "map" => {
                let function = one(args)?;
                let mut made = Vec::with_capacity(items.len());
                let mut gives = None;
                for item in items {
                    let (value, ty) = self.run_in_place(function, &[(item, element)])?;
                    gives = Some(ty);
                    made.push(value);
                }
                let gives = match gives {
                    Some(ty) => ty,
                    None => self.in_place_type(function, element)?,
                };
                self.known_list(made, gives)
            }
            "filter" | "find" | "any" | "all" => {
                let function = one(args)?;
                let mut kept = Vec::new();
                for item in &items {
                    if self.run_test(function, &[(item.clone(), element)])? {
                        kept.push(item.clone());
                    }
                }
                match name {
                    "filter" => known(Known::List(kept), base.ty),
                    "find" => {
                        let value = kept.into_iter().next().map(|value| (value, element));
                        self.known_option(value, element, pos)?
                    }
                    "any" => truth(!kept.is_empty()),
                    _ => truth(kept.len() == items.len()),
                }
            }
            "fold" => {
                let [start, function] = args else {
                    return Err(wrong_count(name, 2, args.len(), pos));
                };
                let start = self.value(start)?;
                let Some(mut value) = held(&start) else {
                    return Err(Error::at(
                        args[0].pos,
                        "this array is known while the program is built, so `fold` starts with a value known then",
                    ));
                };
                for item in items {
                    value = self.run_in_place(function, &[value, (item, element)])?;
                }
                known(value.0, value.1)
            }
            "sorted_by" => {
                let function = one(args)?;
                let mut sorted: Vec<Known> = Vec::with_capacity(items.len());
                for item in items {
                    // Each element goes in front of the first one it goes
                    // in front of, so equal elements keep their order.
                    let mut at = sorted.len();
                    for (place, before) in sorted.iter().enumerate() {
                        let pair = [(item.clone(), element), (before.clone(), element)];
                        if self.run_test(function, &pair)? {
                            at = place;
                            break;
                        }
                    }
                    sorted.insert(at, item);
                }
                known(Known::List(sorted), base.ty)
            }
            "append" | "insert" | "remove" | "reserve" => return Err(fixed_list(name, pos)),
            _ => return Ok(None),
        }))
    }

    /// A value of a method of a known array, which the checker knows too.
    fn known_arg(&mut self, arg: &'a ast::Expr, wanted: Type) -> Result<Known, Error> {
        let value = self.typed(arg, wanted)?;
        constant(&value).ok_or_else(|| {
            Error::at(
                arg.pos,
                "this array is known while the program is built, so this value has to be known then too",
            )
        })
    }

    /// Runs a function written in place on known values, the first one as
    /// `a` and the second one as `b`. Gives what it gives, with its type.
    fn run_in_place(
        &mut self,
        function: &'a ast::Expr,
        values: &[(Known, Type)],
    ) -> Result<(Known, Type), Error> {
        let takes: Vec<Type> = values.iter().map(|(_, ty)| *ty).collect();
        let (value, own, result) = self.known_in_place(function, &takes)?;
        let copies = self.copies_of(value, &own);
        let outer = self.visible.clone();
        let locals = &self.locals;
        self.visible
            .retain(|local| !own.contains(&locals[*local].name));
        for (name, (known_value, ty)) in own.iter().zip(values) {
            self.declare_known(name, known_value.clone(), *ty);
        }
        let read = self.value(value);
        self.visible = outer;
        let found = read?;
        let held = held(&found).ok_or_else(|| {
            Error::at(
                function.pos,
                "this function runs while the program is built, so it has to give a value known then",
            )
        })?;
        self.gives_fit(function, result, held.1, takes, copies)?;
        Ok(held)
    }

    /// The value a function written in place on known values gives, with
    /// the names of its values and the type its head writes behind `->`.
    /// A short one is that value itself and names `a` and `b`. One with its
    /// head written has a body of 1 `return`.
    fn known_in_place(
        &mut self,
        function: &'a ast::Expr,
        takes: &[Type],
    ) -> Result<(&'a ast::Expr, Vec<&'a str>, Option<&'a ast::TypeName>), Error> {
        let ast::ExprKind::Lambda(lambda) = &function.kind else {
            if !names(function, takes.len() > 1) {
                return Err(Error::at(
                    function.pos,
                    "this array is known while the program is built, so its method runs then, with a function written in place, like `filter(a.name == \"id\")`",
                ));
            }
            return Ok((function, VALUES[..takes.len()].to_vec(), None));
        };
        let body = &lambda.body;
        let value = match (body.statements.as_slice(), &body.tail) {
            ([], Some(tail)) => tail.as_ref(),
            (
                [
                    ast::Statement::Return {
                        value: Some(value), ..
                    },
                ],
                None,
            ) => value,
            _ => {
                return Err(Error::at(
                    function.pos,
                    "this array is known while the program is built, so its method runs then, with a function that gives 1 value, like `fn(a: Field) -> Text { return a.name }`",
                ));
            }
        };
        if lambda.params.len() != takes.len() {
            return Err(Error::at(
                function.pos,
                format!(
                    "a function that takes {} values is needed here, but this one takes {}",
                    takes.len(),
                    lambda.params.len()
                ),
            ));
        }
        for (param, ty) in lambda.params.iter().zip(takes) {
            let written = self.written(&param.ty)?;
            if !self.meet(written, *ty) {
                return Err(Error::at(
                    param.ty.pos,
                    format!("this value is {}, not {}", self.a(*ty), self.a(written)),
                ));
            }
        }
        let own = lambda
            .params
            .iter()
            .map(|param| param.name.as_str())
            .collect();
        Ok((value, own, lambda.result.as_ref()))
    }

    /// The names of the code around that the value of a function written
    /// in place reads, with the names `own` of its values left out.
    fn copies_of(&self, value: &ast::Expr, own: &[&str]) -> Vec<String> {
        read_names(value)
            .into_iter()
            .filter(|name| !own.contains(&name.as_str()) && self.find(name).is_some())
            .collect()
    }

    /// What a function written in place on known values gives fits what
    /// its head writes behind `->`. A short one gets its head noted for
    /// explicit code.
    fn gives_fit(
        &mut self,
        function: &ast::Expr,
        result: Option<&ast::TypeName>,
        gives: Type,
        takes: Vec<Type>,
        copies: Vec<String>,
    ) -> Result<(), Error> {
        if let Some(result) = result {
            let written = self.written(result)?;
            if !self.meet(written, gives) {
                return Err(Error::at(
                    result.pos,
                    format!(
                        "the function gives {}, but its head says {}",
                        self.a(gives),
                        self.a(written)
                    ),
                ));
            }
        }
        if !matches!(function.kind, ast::ExprKind::Lambda(_)) {
            self.note_lambda(function.pos, takes, gives, copies);
        }
        Ok(())
    }

    /// Runs a function written in place that says `true` or `false`.
    fn run_test(
        &mut self,
        function: &'a ast::Expr,
        values: &[(Known, Type)],
    ) -> Result<bool, Error> {
        match self.run_in_place(function, values)? {
            (Known::Bool(holds), _) => Ok(holds),
            (_, ty) => Err(Error::at(
                function.pos,
                format!("a `Bool` is needed here, but this is {}", self.a(ty)),
            )),
        }
    }

    /// What a function written in place gives for an element of the type
    /// `element`, read with no element, for an array with none.
    fn in_place_type(&mut self, function: &'a ast::Expr, element: Type) -> Result<Type, Error> {
        let (value, own, result) = self.known_in_place(function, &[element])?;
        let copies = self.copies_of(value, &own);
        let outer = self.visible.clone();
        let locals = &self.locals;
        self.visible
            .retain(|local| !own.contains(&locals[*local].name));
        self.declare(own[0], element, crate::check::body::Kind::Variable);
        let read = self.value(value);
        self.visible = outer;
        let gives = read?.ty;
        self.gives_fit(function, result, gives, vec![element], copies)?;
        Ok(gives)
    }
}

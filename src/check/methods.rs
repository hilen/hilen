//! The blocks of methods: the type each one is for, and each method in
//! the tables, by its name or by the operator it gives a meaning to.

use super::{
    Operator, Signature, Tables, World, bodiless, of_library, of_standard_library,
    template::{Generics, Named, Owner, Pattern, Template},
};
use crate::{
    ast::{
        self, ANY, ARRAY, BOOL, BinaryOp, Body, DICTIONARY, DROP, KEY, Overload, TEXT, TypeName,
        VALUE,
    },
    error::{Error, Unit},
    number,
    typed::Type,
};

impl<'a> Tables<'a> {
    /// The type a block of methods is for, with the type names its methods
    /// have from it.
    pub(super) fn owner(&self, target: &TypeName) -> Result<(Pattern, Generics<'a>), Error> {
        let no_template = || match target.args.first() {
            Some(first) => Err(Error::at(
                first.pos,
                format!(
                    "`{}` is no template, so no `< >` stands behind it",
                    target.name
                ),
            )),
            None => Ok(()),
        };
        if target.library.is_none()
            && let Some(ty) = number::named(&target.name)
        {
            no_template()?;
            return Ok((Pattern::Number(ty), Generics::default()));
        }
        // The classes `Text`, `Array` and `Dictionary` have their methods
        // in the standard library.
        if target.library.is_none() && target.pos.origin.unit() == Unit::Std {
            let param = |at| Box::new(Pattern::Param(at));
            match target.name.as_str() {
                TEXT => {
                    no_template()?;
                    return Ok((Pattern::Text, Generics::default()));
                }
                // A block with types in `< >` holds the methods of 1 such
                // type, like `Array<Text> { .. }`.
                ARRAY | DICTIONARY if !target.args.is_empty() => {
                    let mut none = Generics::default();
                    let types = target
                        .args
                        .iter()
                        .map(|ty| self.pattern(ty, &mut none))
                        .collect::<Result<Vec<_>, _>>()?;
                    let owner = match types.as_slice() {
                        [element] if target.name == ARRAY => {
                            Pattern::Array(Box::new(element.clone()))
                        }
                        [key, value] => {
                            Pattern::Dict(Box::new(key.clone()), Box::new(value.clone()))
                        }
                        _ => {
                            return Err(Error::at(
                                target.pos,
                                format!("`{}` has the wrong count of types in `< >`", target.name),
                            ));
                        }
                    };
                    return Ok((owner, Generics::default()));
                }
                ARRAY => {
                    let generics = Generics::of_struct(&[ANY], false);
                    return Ok((Pattern::Array(param(0)), generics));
                }
                DICTIONARY => {
                    let generics = Generics::of_struct(&[KEY, VALUE], true);
                    return Ok((Pattern::Dict(param(0), param(1)), generics));
                }
                _ => {}
            }
        }
        if target.library.is_none() && (target.name == BOOL || target.name == TEXT) {
            return Err(Error::at(
                target.pos,
                format!("`{}` is built in and gets no methods", target.name),
            ));
        }
        match self.named(target)? {
            Some(Named::Struct(index)) => {
                no_template()?;
                Ok((Pattern::Struct(index), Generics::default()))
            }
            Some(Named::Template(template)) => {
                let found = &self.struct_templates[template];
                // Explicit code writes the type names of the struct behind
                // its name, like `impl Pair<T>`.
                let written: Vec<&str> = target.args.iter().map(|arg| arg.name.as_str()).collect();
                if !written.is_empty() && written != found.names {
                    return Err(Error::at(
                        target.args[0].pos,
                        format!(
                            "a block of methods writes the type names of `{0}` as `{0}` defines them, `<{1}>`",
                            target.name,
                            found.names.join(", ")
                        ),
                    ));
                }
                let args = (0..found.names.len()).map(Pattern::Param).collect();
                let declared = !found.source.types.is_empty();
                let generics = Generics::of_struct(&found.names, declared);
                Ok((Pattern::Of(template, args), generics))
            }
            Some(Named::Handle(_)) => Err(Error::at(
                target.pos,
                format!("`{}` is a handle of C and gets no methods", target.name),
            )),
            None => Err(Error::at(
                target.pos,
                format!("unknown struct `{}`", target.name),
            )),
        }
    }

    /// Takes a method into the tables: one with a name, or one that says
    /// what an operator does.
    pub(super) fn add_method(
        &mut self,
        owner: &Pattern,
        generics: &Generics<'a>,
        target: &TypeName,
        method: &'a ast::Function,
    ) -> Result<(), Error> {
        let name = method.name.as_str();
        // A struct with drop code marks each value of it as there or not.
        if name == DROP {
            match owner {
                Pattern::Struct(index) => self.structs[*index].live = true,
                Pattern::Of(template, _) => {
                    for index in 0..self.structs.len() {
                        if self.copied[index].is_some_and(|(made, _)| made == *template) {
                            self.structs[index].live = true;
                        }
                    }
                }
                _ => {}
            }
        }
        let found = self.template(method, Some(owner.clone()), generics.clone())?;
        match method.body {
            Body::Code(_) => {}
            Body::Foreign(_) => {
                return Err(Error::at(method.pos, format!("`{name}` needs a body")));
            }
            Body::Hidden { .. } if found.generic() => {
                return Err(Error::at(
                    method.pos,
                    format!("the template `{name}` needs its body, an export has it too"),
                ));
            }
            Body::Hidden { .. } | Body::ImportC => bodiless(method)?,
        }
        let world = self.world;
        let as_operator = BinaryOp::of_operator(name);
        let overload = Overload::of_operator(name);
        if let Some(op) = overload {
            overload_takes(op, method, found.params.len())?;
            if matches!(owner, Pattern::Number(_) | Pattern::Bool) {
                return Err(Error::at(
                    method.pos,
                    format!(
                        "`{name}` of `{}` is built in and cannot be defined",
                        target.name
                    ),
                ));
            }
        }
        // The standard library gives a number type a method with a name,
        // like `hash`.
        let std = method.pos.origin.unit() == Unit::Std;
        if as_operator.is_none()
            && overload.is_none()
            && !std
            && matches!(owner, Pattern::Number(_))
        {
            return Err(Error::at(
                method.pos,
                format!(
                    "`{}` is built in and gets only operators, like `+ C {{ .. }}`, no method with a name",
                    target.name
                ),
            ));
        }
        let twice_named = |first: &ast::Function| {
            let what = format!("the method `{name}` of `{}`", target.name);
            let plain = format!("method `{name}` is defined twice for `{}`", target.name);
            twice(world, first, method, &what, plain)
        };
        let twice_operator = |first: &ast::Function| {
            let what = format!("`{name}` for these types");
            let plain = format!("`{name}` is defined twice for these types");
            twice(world, first, method, &what, plain)
        };
        if found.generic() {
            let index = self.templates.len();
            if as_operator.is_some() || overload.is_some() {
                if let Some(op) = as_operator {
                    operator_takes(op, method, found.params.len())?;
                }
                let same = |known: &&Template| {
                    known.source.name == name
                        && known.owner == found.owner
                        && known.params == found.params
                };
                let mut operators = self
                    .operator_templates
                    .iter()
                    .map(|at| &self.templates[*at]);
                if let Some(known) = operators.find(same) {
                    return Err(twice_operator(known.source));
                }
                self.operator_templates.push(index);
            } else {
                let (key, plain) = match owner {
                    Pattern::Of(template, _) => (Owner::Template(*template), None),
                    Pattern::Array(_) => (Owner::Array, None),
                    Pattern::Dict(..) => (Owner::Dictionary, None),
                    Pattern::Struct(owner) => (
                        Owner::Struct(*owner),
                        self.methods
                            .get(&(Owner::Struct(*owner), name))
                            .map(|at| self.sources[*at]),
                    ),
                    Pattern::Number(_)
                    | Pattern::Bool
                    | Pattern::Text
                    | Pattern::Handle(_)
                    | Pattern::Meta(_)
                    | Pattern::Unit
                    | Pattern::Param(_)
                    | Pattern::Heap(_)
                    | Pattern::Weak(_)
                    | Pattern::Builder(..)
                    | Pattern::Function(..) => return Ok(()),
                };
                let template = self.method_templates.get(&(key, name));
                let first = template.map(|at| self.templates[*at].source).or(plain);
                if let Some(first) = first {
                    return Err(twice_named(first));
                }
                self.method_templates.insert((key, name), index);
            }
            self.templates.push(found);
            return Ok(());
        }
        let signature = self.signature(&found, None)?;
        let index = self.signatures.len();
        let known = match (as_operator, signature.owner) {
            (Some(op), Some(owner)) => {
                let operator = operator(op, owner, method, &signature)?;
                let known = self.operators.insert((owner, operator), index);
                known.map(|known| twice_operator(self.sources[known]))
            }
            (None, Some(owner)) if let Some(op) = overload => {
                let right = signature.params.first().copied().unwrap_or(Type::Unit);
                let known = self
                    .operators
                    .insert((owner, Operator::Overload(op, right)), index);
                known.map(|known| twice_operator(self.sources[known]))
            }
            (None, Some(Type::Struct(owner))) => {
                let template = self.method_templates.get(&(Owner::Struct(owner), name));
                let template = template.map(|at| self.templates[*at].source);
                let known = self.methods.insert((Owner::Struct(owner), name), index);
                known
                    .map(|known| self.sources[known])
                    .or(template)
                    .map(twice_named)
            }
            (None, Some(owner)) if !matches!(owner, Type::Struct(_)) => {
                let known = self.methods.insert((Owner::Type(owner), name), index);
                known.map(|known| twice_named(self.sources[known]))
            }
            _ => None,
        };
        if let Some(error) = known {
            return Err(error);
        }
        self.signatures.push(signature);
        self.sources.push(method);
        Ok(())
    }
}

/// The error for a method or an operator that is defined a second time. `what`
/// is the thing as a message quotes it, and `plain` the message when both
/// definitions are of the same unit.
fn twice(
    world: &World,
    first: &ast::Function,
    second: &ast::Function,
    what: &str,
    plain: String,
) -> Error {
    let (before, after) = (first.pos.origin.unit(), second.pos.origin.unit());
    let message = match before {
        _ if before == after => plain,
        Unit::Std => of_standard_library(what),
        Unit::Library(at) => of_library(world, what, at),
        Unit::Own => plain,
    };
    Error::at(second.pos, message)
}

/// What a method with an operator as its name says: the operator with the value
/// right of it, or the minus in front of a value.
fn operator(
    op: BinaryOp,
    owner: Type,
    method: &ast::Function,
    signature: &Signature,
) -> Result<Operator, Error> {
    let written = op.written();
    operator_takes(op, method, signature.params.len())?;
    let operator = match signature.params.first() {
        Some(right) => Operator::Binary(op, *right),
        None => Operator::Negate,
    };
    let built_in = owner.is_number()
        && match operator {
            Operator::Negate => true,
            Operator::Binary(_, right) => right.is_number(),
            Operator::Overload(..) => false,
        };
    if built_in {
        return Err(Error::at(
            method.pos,
            format!("`{written}` of numbers is built in and cannot be defined"),
        ));
    }
    Ok(operator)
}

/// `==`, `<` and `+=` take the value right of them, and `[ ]` and `[ ]=`
/// the index, with the type of the element behind the `->`. The parser
/// gives a body of Hilen of `[ ]=` the new element as its second value.
fn overload_takes(op: Overload, method: &ast::Function, params: usize) -> Result<(), Error> {
    let written = op.written();
    let code = !matches!(method.body, Body::ImportC);
    match op {
        Overload::Equal | Overload::Less | Overload::AddAssign if params == 1 => Ok(()),
        Overload::Equal | Overload::Less | Overload::AddAssign => Err(Error::at(
            method.pos,
            format!(
                "`{written}` stands between 2 values, so it takes the right one as its 1 parameter"
            ),
        )),
        Overload::Index | Overload::IndexMut if method.result.is_some() && params == 1 => Ok(()),
        Overload::IndexMut if code && method.result.is_none() && params == 2 => Ok(()),
        Overload::Index | Overload::IndexMut => Err(Error::at(
            method.pos,
            format!(
                "`{written}` takes the index as its 1 parameter and writes the type of the element behind `->`, like `{written} I64 -> F64`"
            ),
        )),
    }
}

/// An operator stands between 2 values, so its method takes the right one. Only
/// the minus stands in front of 1 value too, and takes none then.
fn operator_takes(op: BinaryOp, method: &ast::Function, params: usize) -> Result<(), Error> {
    if params == 1 || (params == 0 && op == BinaryOp::Subtract) {
        return Ok(());
    }
    Err(Error::at(
        method.pos,
        format!(
            "`{}` stands between 2 values, so it takes the right one as its 1 parameter",
            op.written()
        ),
    ))
}

//! The built in methods of an array, like `xs.sorted` and `xs.map(2 * a)`.

use super::{body::Scope, call::wrong_count, expr::unknown};
use crate::{
    ast::{self, OPTION},
    error::{Error, Pos},
    number::Whole,
    typed::{ArrayOp, Builtin, Expr, ExprKind, Place, Type},
};

/// What a message calls the thing a method changes.
const ARRAY: &str = "an array";

fn built(op: ArrayOp, args: Vec<Expr>, changed: Option<Place>, ty: Type) -> Expr {
    Expr {
        kind: ExprKind::Builtin {
            op: Builtin::Array(op),
            args,
            changed,
        },
        ty,
    }
}

/// How many values a method takes in its `()`.
fn takes(op: ArrayOp) -> usize {
    match op {
        ArrayOp::Pop
        | ArrayOp::ShrinkToFit
        | ArrayOp::Sorted
        | ArrayOp::Reversed
        | ArrayOp::First
        | ArrayOp::Last => 0,
        ArrayOp::Insert | ArrayOp::Slice | ArrayOp::Fold => 2,
        ArrayOp::Remove
        | ArrayOp::Contains
        | ArrayOp::IndexOf
        | ArrayOp::Map
        | ArrayOp::Filter
        | ArrayOp::SortedBy
        | ArrayOp::Find
        | ArrayOp::Any
        | ArrayOp::All
        | ArrayOp::Join
        | ArrayOp::Reserve => 1,
    }
}

impl<'a> Scope<'a> {
    /// A method of an array called with no `()`, like `xs.sorted`.
    pub(super) fn array_member(
        &mut self,
        base: Expr,
        op: ArrayOp,
        pos: Pos,
    ) -> Result<Expr, Error> {
        let Type::Array(at) = base.ty else {
            return Ok(unknown());
        };
        let element = self.tables.element(at);
        let ty = match op {
            ArrayOp::Sorted => {
                let ordered = element.is_number() || element == Type::Text;
                if !ordered && self.tables.settled(element) {
                    return Err(Error::at(
                        pos,
                        format!(
                            "`sorted` puts numbers or texts in order, but this is {}. Say the order with `sorted_by`, like `xs.sorted_by(a.size < b.size)`",
                            self.a(base.ty)
                        ),
                    ));
                }
                base.ty
            }
            ArrayOp::Reversed => base.ty,
            _ => match self.std_copy(OPTION, element, pos)? {
                Some(ty) => ty,
                None => return Ok(unknown()),
            },
        };
        Ok(built(op, vec![base], None, ty))
    }

    /// A method of an array with `()`, like `xs.insert(0, 2)`.
    pub(super) fn array_method(
        &mut self,
        base: Expr,
        op: ArrayOp,
        args: &'a [ast::Expr],
        pos: Pos,
    ) -> Result<Expr, Error> {
        let Type::Array(at) = base.ty else {
            return Ok(unknown());
        };
        let tables = self.tables;
        let element = tables.element(at);
        let name = op.name();
        match (op, args) {
            (ArrayOp::Remove, [index]) => {
                let index = self.place_in_array(index)?;
                let place = self.changed_place(&base, name, ARRAY, pos)?;
                Ok(built(op, vec![base, index], Some(place), Type::Unit))
            }
            (ArrayOp::Insert, [index, value]) => {
                let index = self.place_in_array(index)?;
                let value = self.typed(value, element)?;
                let place = self.changed_place(&base, name, ARRAY, pos)?;
                Ok(built(op, vec![base, index, value], Some(place), Type::Unit))
            }
            (ArrayOp::Reserve, [count]) => {
                let count = self.typed(count, Type::Whole(Whole::Z))?;
                let place = self.changed_place(&base, name, ARRAY, pos)?;
                Ok(built(op, vec![base, count], Some(place), Type::Unit))
            }
            (ArrayOp::ShrinkToFit, []) => {
                let place = self.changed_place(&base, name, ARRAY, pos)?;
                Ok(built(op, vec![base], Some(place), Type::Unit))
            }
            (ArrayOp::Pop, []) => {
                let place = self.changed_place(&base, name, ARRAY, pos)?;
                match self.std_copy(OPTION, element, pos)? {
                    Some(ty) => Ok(built(op, vec![base], Some(place), ty)),
                    None => Ok(unknown()),
                }
            }
            (ArrayOp::Contains | ArrayOp::IndexOf, [value]) => {
                if tables.holds_list(element) {
                    return Err(Error::at(
                        pos,
                        format!(
                            "`{name}` compares the elements, and an element that holds an array, a dictionary or a function cannot be compared"
                        ),
                    ));
                }
                let value = self.lent(value, element, false)?;
                let ty = if op == ArrayOp::Contains {
                    Type::Bool
                } else {
                    match self.std_copy(OPTION, Type::Whole(Whole::Z), pos)? {
                        Some(ty) => ty,
                        None => return Ok(unknown()),
                    }
                };
                Ok(built(op, vec![base, value], None, ty))
            }
            (ArrayOp::Slice, [from, to]) => {
                let from = self.place_in_array(from)?;
                let to = self.place_in_array(to)?;
                let ty = base.ty;
                Ok(built(op, vec![base, from, to], None, ty))
            }
            (ArrayOp::Map, [function]) => {
                let function =
                    self.reading(|scope| scope.function_arg(function, &[element], None))?;
                let Type::Function(made) = function.ty else {
                    return Ok(unknown());
                };
                let ty = tables.array_of(tables.callable(made).1);
                Ok(built(op, vec![base, function], None, ty))
            }
            (ArrayOp::Filter | ArrayOp::Find | ArrayOp::Any | ArrayOp::All, [function]) => {
                let wanted = tables.function_of(vec![element], Type::Bool);
                let function = self.lent(function, wanted, false)?;
                let ty = match op {
                    ArrayOp::Filter => base.ty,
                    ArrayOp::Find => match self.std_copy(OPTION, element, pos)? {
                        Some(ty) => ty,
                        None => return Ok(unknown()),
                    },
                    _ => Type::Bool,
                };
                Ok(built(op, vec![base, function], None, ty))
            }
            (ArrayOp::SortedBy, [function]) => {
                let wanted = tables.function_of(vec![element, element], Type::Bool);
                let function = self.lent(function, wanted, false)?;
                let ty = base.ty;
                Ok(built(op, vec![base, function], None, ty))
            }
            (ArrayOp::Fold, [start, function]) => {
                // The function takes the value so far as its `a`, so that
                // value and what the function gives are of 1 type.
                let start = self.value(start)?;
                let function = self.reading(|scope| {
                    scope.function_arg(function, &[start.ty, element], Some(start.ty))
                })?;
                let ty = self.pin(start.ty);
                Ok(built(op, vec![base, start, function], None, ty))
            }
            (ArrayOp::Join, [separator]) => {
                if element != Type::Text && tables.settled(element) {
                    return Err(Error::at(
                        pos,
                        format!(
                            "`join` makes 1 text of an array of texts, but this is {}",
                            self.a(base.ty)
                        ),
                    ));
                }
                let separator = self.lent(separator, Type::Text, false)?;
                Ok(built(op, vec![base, separator], None, Type::Text))
            }
            _ => Err(wrong_count(name, takes(op), args.len(), pos)),
        }
    }
}

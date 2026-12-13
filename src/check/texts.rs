//! Texts: a text with values in braces, `+` of 2 texts, the built in
//! methods of a text, and the file functions of the standard library.

use super::{
    body::Scope,
    call::wrong_count,
    expr::unknown,
    template::{Named, Want},
};
use crate::{
    ast::{self, OPTION, RESULT, TEXT},
    builtins::{FileOp, Gives},
    error::{Error, Pos, Unit},
    number::Whole,
    typed::{Builtin, Expr, ExprKind, Piece, TextOp, Type},
};

/// The file function a name means, None for any other name.
pub(super) fn file_op(name: &str) -> Option<FileOp> {
    FileOp::named(name)
}

fn built_in(op: Builtin, args: Vec<Expr>, ty: Type) -> Expr {
    Expr {
        kind: ExprKind::Builtin {
            op,
            args,
            changed: None,
        },
        ty,
    }
}

pub(super) const BYTE: Type = Type::Whole(Whole {
    bits: 8,
    signed: false,
});

/// The method of a text a name means, among `ops`.
fn text_op(ops: &[TextOp], name: &str) -> Option<TextOp> {
    ops.iter().copied().find(|op| op.name() == name)
}

impl<'a> Scope<'a> {
    /// A text with values in braces, like `"total {sum}"`.
    pub(super) fn format(&mut self, pieces: &'a [ast::Piece]) -> Result<Expr, Error> {
        let mut typed = Vec::with_capacity(pieces.len());
        for piece in pieces {
            match piece {
                ast::Piece::Letters(letters) if letters.is_empty() => {}
                ast::Piece::Letters(letters) => typed.push(Piece::Letters(letters.clone())),
                ast::Piece::Value(value) => {
                    let found = self.value(value)?;
                    typed.push(Piece::Value(self.printable(found, value.pos)?));
                }
            }
        }
        Ok(Expr {
            kind: ExprKind::Format(typed),
            ty: Type::Text,
        })
    }

    /// `+` of 2 texts: a text of the letters of both.
    pub(super) fn join_texts(&self, left: Expr, right: Expr) -> Expr {
        built_in(Builtin::Text(TextOp::Join), vec![left, right], Type::Text)
    }

    /// A method of a text called with no `()`, like `line.trim`.
    pub(super) fn text_member(&mut self, base: Expr, name: &str, pos: Pos) -> Result<Expr, Error> {
        let Some(op) = text_op(&TextOp::MEMBERS, name) else {
            let takes = text_op(&TextOp::METHODS, name).or(text_op(&TextOp::PLACES, name));
            let problem = if takes.is_some() {
                format!("`{name}` takes a value, so it is called with `()`")
            } else {
                format!("a `{TEXT}` has no method `{name}`")
            };
            return Err(Error::at(pos, problem));
        };
        let texts = self.tables.array_of(Type::Text);
        let ty = match op {
            TextOp::Count | TextOp::Size => Type::Whole(Whole::Z),
            TextOp::Byte => BYTE,
            TextOp::Empty => Type::Bool,
            TextOp::Append => Type::Unit,
            TextOp::Number => match self.std_copy(OPTION, Type::Real, pos)? {
                Some(ty) => ty,
                None => return Ok(unknown()),
            },
            TextOp::Lines | TextOp::Words => texts,
            TextOp::Trim
            | TextOp::Split
            | TextOp::Contains
            | TextOp::StartsWith
            | TextOp::EndsWith
            | TextOp::Join
            | TextOp::Part
            | TextOp::Letter => Type::Text,
        };
        Ok(built_in(Builtin::Text(op), vec![base], ty))
    }

    /// `byte(at)` or `part(from, to)` of a text.
    fn text_places(
        &mut self,
        base: Expr,
        op: TextOp,
        args: &'a [ast::Expr],
        pos: Pos,
    ) -> Result<Expr, Error> {
        let (needed, ty) = if op == TextOp::Byte {
            (1, BYTE)
        } else {
            (2, Type::Text)
        };
        if args.len() != needed {
            return Err(wrong_count(op.name(), needed, args.len(), pos));
        }
        let mut values = vec![base];
        for arg in args {
            values.push(self.place_in_text(arg)?);
        }
        Ok(built_in(Builtin::Text(op), values, ty))
    }

    /// A place of a byte in a text, or the number of a letter: a whole
    /// number of any type.
    fn place_in_text(&mut self, source: &'a ast::Expr) -> Result<Expr, Error> {
        let found = self.value(source)?;
        match self.now(found.ty) {
            Type::Whole(_) | Type::Open(_) | Type::Unknown => Ok(found),
            other => Err(Error::at(
                source.pos,
                format!(
                    "a whole number is needed here, but this is {}",
                    self.a(other)
                ),
            )),
        }
    }

    /// `letter(code)`: the text of the letter with this number.
    pub(super) fn letter(&mut self, args: &'a [ast::Expr], pos: Pos) -> Result<Expr, Error> {
        let [code] = args else {
            return Err(wrong_count(TextOp::Letter.name(), 1, args.len(), pos));
        };
        let code = self.place_in_text(code)?;
        Ok(built_in(
            Builtin::Text(TextOp::Letter),
            vec![code],
            Type::Text,
        ))
    }

    /// A method of a text with `()`, like `line.split(",")`. Each takes 1
    /// text.
    pub(super) fn text_method(
        &mut self,
        base: Expr,
        name: &str,
        args: &'a [ast::Expr],
        pos: Pos,
    ) -> Result<Expr, Error> {
        if let Some(op) = text_op(&TextOp::PLACES, name) {
            return self.text_places(base, op, args, pos);
        }
        let Some(op) = text_op(&TextOp::METHODS, name) else {
            let member = text_op(&TextOp::MEMBERS, name).is_some();
            // A member called with `()` and no value is the member.
            if member && args.is_empty() {
                return self.text_member(base, name, pos);
            }
            let problem = if member {
                format!("`{name}` takes no value")
            } else {
                format!("a `{TEXT}` has no method `{name}`")
            };
            return Err(Error::at(pos, problem));
        };
        let [arg] = args else {
            return Err(wrong_count(name, 1, args.len(), pos));
        };
        let value = self.lent(arg, Type::Text, false)?;
        let ty = match op {
            TextOp::Split => self.tables.array_of(Type::Text),
            _ => Type::Bool,
        };
        Ok(built_in(Builtin::Text(op), vec![base, value], ty))
    }

    /// A call of a file function, like `read_file("data.txt")`.
    pub(super) fn file_call(
        &mut self,
        op: FileOp,
        name: &str,
        args: &'a [ast::Expr],
        pos: Pos,
    ) -> Result<Expr, Error> {
        let needed = op.params().len();
        if args.len() != needed {
            return Err(wrong_count(name, needed, args.len(), pos));
        }
        let mut values = Vec::with_capacity(args.len());
        for arg in args {
            values.push(self.lent(arg, Type::Text, false)?);
        }
        let given = match op.gives() {
            Gives::Bool => return Ok(built_in(Builtin::File(op), values, Type::Bool)),
            Gives::Done => Type::Unit,
            Gives::Text => Type::Text,
            Gives::Texts => self.tables.array_of(Type::Text),
        };
        match self.std_copy(RESULT, given, pos)? {
            Some(ty) => Ok(built_in(Builtin::File(op), values, ty)),
            None => Ok(unknown()),
        }
    }

    /// The copy of the template enum `name` of the standard library for
    /// `of` as its `T`. None while it is not made yet, which asks for it.
    pub(super) fn std_copy(
        &mut self,
        name: &str,
        of: Type,
        pos: Pos,
    ) -> Result<Option<Type>, Error> {
        let tables = self.tables;
        let Some(Named::Template(template)) = tables.struct_names.of(Unit::Std, name) else {
            return Err(Error::at(
                pos,
                format!("the standard library has no `{name}`"),
            ));
        };
        match tables.struct_copies.get(&(template, of)) {
            Some(&owner) => Ok(Some(Type::Struct(owner))),
            None => {
                self.wants.push(Want::Struct { template, of, pos });
                Ok(None)
            }
        }
    }
}

//! The type of every value of a body.

use super::body::{Kind, Scope};
use crate::{
    ast::{self, COMPLEX, Condition, ExprKind as Source, FieldInit},
    error::{Error, Pos},
    typed::{self, Expr, ExprKind, Place, Type, part, size},
};

/// The 2 fields of the struct that a number like `4i` is.
const REAL_PART: &str = "r";
const IMAGINARY_PART: &str = "i";

pub(super) fn real(kind: ExprKind) -> Expr {
    Expr {
        kind,
        ty: Type::Real,
    }
}

impl<'a> Scope<'a> {
    pub(super) fn expr(&mut self, source: &'a ast::Expr) -> Result<Expr, Error> {
        let pos = source.pos;
        match &source.kind {
            Source::Number(number) => Ok(real(ExprKind::Number(*number))),
            Source::Imaginary(number) => self.imaginary(*number, pos),
            Source::Variable(name) => self.variable(name, pos),
            Source::SelfValue => match self.signature.owner {
                Some(_) => Ok(self.local(0)),
                None => Err(Error::at(pos, "`self` is only known inside a method")),
            },
            Source::Negate(inner) => self.negate(inner, pos),
            Source::Binary { op, left, right } => self.binary(*op, left, right, pos),
            Source::Call { name, args } => self.call(name, args, pos),
            Source::Field { base, name } => {
                let base = self.expr(base)?;
                self.field(base, name, pos)
            }
            Source::MethodCall { base, name, args } => self.method_call(base, name, args, pos),
            Source::Literal { name, fields } => self.literal(name, fields, pos),
            Source::If {
                condition,
                then,
                otherwise,
            } => self.branch(condition, then, otherwise.as_ref()),
        }
    }

    /// A value of 1 given type.
    pub(super) fn typed(&mut self, source: &'a ast::Expr, wanted: Type) -> Result<Expr, Error> {
        let found = self.expr(source)?;
        if found.ty == wanted {
            return Ok(found);
        }
        let wanted = self.a(wanted);
        let problem = match found.ty {
            Type::Unit => format!("this call gives no value, but {wanted} is needed here"),
            Type::Real | Type::Struct(_) => {
                format!("{wanted} is needed here, but this is {}", self.a(found.ty))
            }
        };
        Err(Error::at(source.pos, problem))
    }

    /// A value of any type, where a call that gives none is a mistake.
    pub(super) fn value(&mut self, source: &'a ast::Expr) -> Result<Expr, Error> {
        let found = self.expr(source)?;
        match found.ty {
            Type::Real | Type::Struct(_) => Ok(found),
            Type::Unit => Err(Error::at(
                source.pos,
                "this call gives no value, but a value is needed here",
            )),
        }
    }

    pub(super) fn local(&self, index: usize) -> Expr {
        Expr {
            kind: ExprKind::Local(index),
            ty: self.locals[index].ty,
        }
    }

    /// A bare name: a local, inside a method a field of its struct, or a
    /// constant. A local comes first, like in C++.
    fn variable(&mut self, name: &str, pos: Pos) -> Result<Expr, Error> {
        if let Some(index) = self.find(name) {
            return Ok(self.local(index));
        }
        if let Some(Type::Struct(owner)) = self.signature.owner {
            let fields = &self.tables.structs[owner].fields;
            if fields.iter().any(|field| field.name == name) {
                return self.field(self.local(0), name, pos);
            }
        }
        match self.tables.constant_names.get(name) {
            Some(&index) => self.constant_value(index),
            None => Err(Error::at(pos, format!("unknown variable `{name}`"))),
        }
    }

    /// The value of a constant, put in where its name stands.
    fn constant_value(&self, index: usize) -> Result<Expr, Error> {
        let constant = &self.tables.constants[index];
        let mut scope = Scope::new(self.tables, &constant.signature, true);
        scope.value(&constant.source.value)
    }

    /// A number like `4i`: the complex number of the standard library
    /// with no real part.
    fn imaginary(&self, number: f64, pos: Pos) -> Result<Expr, Error> {
        let structs = &self.tables.structs;
        let found = self.tables.struct_names.get(COMPLEX).and_then(|&owner| {
            let fields = &structs[owner].fields;
            let at = |name: &str| {
                fields
                    .iter()
                    .position(|field| field.name == name && field.ty == Type::Real)
            };
            let parts = (at(REAL_PART)?, at(IMAGINARY_PART)?);
            (fields.len() == 2).then_some((owner, parts))
        });
        let Some((owner, (real_part, imaginary_part))) = found else {
            return Err(Error::at(
                pos,
                format!("the standard library has no `{COMPLEX}` that holds this number"),
            ));
        };
        let values = vec![
            (
                part(structs, owner, real_part).start,
                real(ExprKind::Number(0.0)),
            ),
            (
                part(structs, owner, imaginary_part).start,
                real(ExprKind::Number(number)),
            ),
        ];
        Ok(Expr {
            kind: ExprKind::Literal(values),
            ty: Type::Struct(owner),
        })
    }

    /// An `if`. Both blocks have to give the same, and with no `else` that
    /// is no value.
    fn branch(
        &mut self,
        condition: &'a Condition,
        then: &'a ast::Block,
        otherwise: Option<&'a ast::Block>,
    ) -> Result<Expr, Error> {
        let left = Box::new(self.typed(&condition.left, Type::Real)?);
        let right = Box::new(self.typed(&condition.right, Type::Real)?);
        let first = self.block(then)?;
        let ty = first.ty();
        let second = match otherwise {
            Some(block) => {
                let second = self.block(block)?;
                if second.ty() != ty {
                    let pos = block.tail.as_ref().map_or(block.end, |tail| tail.pos);
                    return Err(Error::at(
                        pos,
                        format!(
                            "this `else` gives {}, but its `if` gives {}",
                            self.a(second.ty()),
                            self.a(ty)
                        ),
                    ));
                }
                second
            }
            None => {
                if let Some(tail) = &then.tail
                    && ty != Type::Unit
                {
                    return Err(Error::at(
                        tail.pos,
                        "an `if` with no `else` gives no value, end this line with `;` or add an `else`",
                    ));
                }
                typed::Block::default()
            }
        };
        Ok(Expr {
            kind: ExprKind::If {
                left,
                op: condition.op,
                right,
                then: first,
                otherwise: second,
            },
            ty,
        })
    }

    pub(super) fn field(&self, base: Expr, name: &str, pos: Pos) -> Result<Expr, Error> {
        let structs = &self.tables.structs;
        let owner = match base.ty {
            Type::Struct(owner) => owner,
            Type::Real => return Err(Error::at(pos, "a number has no fields")),
            Type::Unit => {
                return Err(Error::at(
                    pos,
                    "this call gives no value, so it has no fields",
                ));
            }
        };
        let fields = &structs[owner].fields;
        let Some(index) = fields.iter().position(|field| field.name == name) else {
            return Err(Error::at(
                pos,
                format!("`{}` has no field `{name}`", structs[owner].name),
            ));
        };
        Ok(Expr {
            kind: ExprKind::Part {
                base: Box::new(base),
                reals: part(structs, owner, index),
            },
            ty: fields[index].ty,
        })
    }

    fn literal(&mut self, name: &str, inits: &'a [FieldInit], pos: Pos) -> Result<Expr, Error> {
        let structs = &self.tables.structs;
        let Some(&owner) = self.tables.struct_names.get(name) else {
            return Err(Error::at(pos, format!("unknown struct `{name}`")));
        };
        let fields = &structs[owner].fields;
        let mut given = vec![false; fields.len()];
        let mut values = Vec::with_capacity(inits.len());
        for init in inits {
            let Some(index) = fields.iter().position(|field| field.name == init.name) else {
                return Err(Error::at(
                    init.pos,
                    format!("`{name}` has no field `{}`", init.name),
                ));
            };
            if given[index] {
                return Err(Error::at(
                    init.pos,
                    format!("field `{}` is given twice", init.name),
                ));
            }
            given[index] = true;
            let value = self.typed(&init.value, fields[index].ty)?;
            values.push((part(structs, owner, index).start, value));
        }
        if let Some(missing) = given.iter().position(|given| !given) {
            return Err(Error::at(
                pos,
                format!("missing field `{}` of `{name}`", fields[missing].name),
            ));
        }
        Ok(Expr {
            kind: ExprKind::Literal(values),
            ty: Type::Struct(owner),
        })
    }

    /// Where a value lives, when it is a local or a field inside one.
    pub(super) fn place(&self, expr: &Expr) -> Option<Place> {
        match &expr.kind {
            ExprKind::Local(local) => Some(Place {
                local: *local,
                reals: 0..self.size(expr.ty),
            }),
            ExprKind::Part { base, reals } => {
                let outer = self.place(base)?;
                let start = outer.reals.start;
                Some(Place {
                    local: outer.local,
                    reals: start + reals.start..start + reals.end,
                })
            }
            _ => None,
        }
    }

    /// The local of a place, when that local must stay as it is: its name
    /// and how it came to be. A change of `self` is allowed and noted: it
    /// makes the method a changing one.
    pub(super) fn fixed(&mut self, place: &Place, pos: Pos) -> Option<(&'a str, Kind)> {
        let local = &self.locals[place.local];
        let (name, kind) = (local.name, local.kind);
        match kind {
            Kind::Variable => None,
            Kind::SelfValue => {
                if self.changes.is_none() {
                    self.changes = Some(pos);
                }
                None
            }
            Kind::Constant | Kind::Parameter => Some((name, kind)),
        }
    }

    pub(super) fn size(&self, ty: Type) -> usize {
        size(&self.tables.structs, ty)
    }

    pub(super) fn type_name(&self, ty: Type) -> &'a str {
        self.tables.type_name(ty)
    }

    /// A type as a message names a value of it.
    pub(super) fn a(&self, ty: Type) -> String {
        match ty {
            Type::Real => "a number".to_string(),
            Type::Struct(_) => format!("a `{}`", self.type_name(ty)),
            Type::Unit => "no value".to_string(),
        }
    }
}

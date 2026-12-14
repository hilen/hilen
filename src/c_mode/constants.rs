//! The constants of the Math file of the C. A number constant whose value
//! C computes while it compiles, like `TAU = 2 * PI`, is a `static
//! constexpr` that each use names, and a text constant whose letters the
//! checker knows is a `static const TextView`. Any other constant, and a
//! constant of another file, is computed where its name stands.

use super::{
    Writer,
    emit::{CExpr, Frame, declare},
    names::clean,
    numbers::letters_of,
    parens::bare,
    places::c_string,
    texts::VIEW,
};
use crate::{
    ast::BinaryOp,
    error::Error,
    macros::is_macro,
    meta::Known,
    typed::{Expr, ExprKind, Type},
};

/// A constant the C defines.
pub(super) struct Defined {
    /// Its place in `Program::constants`.
    pub(super) index: usize,
    pub(super) name: String,
    pub(super) c_type: String,
    pub(super) value: String,
}

impl Defined {
    pub(super) fn definition(&self) -> String {
        // A `constexpr` of C holds no pointer but null, and a view has one.
        let keyword = if self.c_type == VIEW {
            "const"
        } else {
            "constexpr"
        };
        let line = format!(
            "static {keyword} {} = {};",
            declare(&self.c_type, &self.name),
            self.value
        );
        bare(&line).unwrap_or(line)
    }
}

impl Writer<'_> {
    /// Gives each constant of the file its C name before any function is
    /// written, so no local of the C takes it.
    pub(super) fn name_constants(&mut self) {
        for (at, constant) in self.program.constants.iter().enumerate() {
            if constant.pos.origin != self.origin {
                continue;
            }
            // A macro of the same name, like `SIZE_MAX`, would replace it.
            let name = if is_macro(&clean(&constant.name)) {
                self.names.fresh_apart(&constant.name)
            } else {
                self.names.fresh(&constant.name)
            };
            self.constant_names.insert(at, name);
        }
    }

    /// The C of the constant at `index` where its name stands, with its
    /// value `value`. Code above the constant in the source writes the
    /// value, a `constexpr` has no declaration in front of its definition.
    pub(super) fn constant_use(
        &mut self,
        index: usize,
        value: &Expr,
        f: &mut Frame,
    ) -> Result<CExpr, Error> {
        let here = self
            .defining
            .unwrap_or(self.program.functions[f.function].pos);
        let there = self.program.constants[index].pos;
        if here.origin == there.origin && (here.line, here.column) < (there.line, there.column) {
            return self.value(value, f);
        }
        match self.defined_constant(index, value, f.function)? {
            Some(name) if value.ty == Type::Text => {
                Ok(CExpr::fixed(format!("(Text){{{name}, 0}}")))
            }
            Some(name) => Ok(CExpr::fixed(name)),
            None => self.value(value, f),
        }
    }

    /// The C name of the constant at `index` when the C defines it. The
    /// first use decides, `function` is the function it stands in.
    fn defined_constant(
        &mut self,
        index: usize,
        value: &Expr,
        function: usize,
    ) -> Result<Option<String>, Error> {
        let Some(name) = self.constant_names.get(&index).cloned() else {
            return Ok(None);
        };
        if let Some(defined) = self.decided.get(&index) {
            return Ok(defined.then_some(name));
        }
        let mut defined = false;
        if let Some(letters) = known_letters(value) {
            self.defined.push(Defined {
                index,
                name: name.clone(),
                c_type: VIEW.to_string(),
                value: format!("{{{}, {}}}", c_string(letters), letters.len()),
            });
            defined = true;
        } else if computed_by_c(value) {
            let mut apart = Frame::new(self.names.clone(), function);
            let outer = self.defining.replace(self.program.constants[index].pos);
            let text = self.value(value, &mut apart);
            self.defining = outer;
            let text = text?;
            if apart.done().is_empty() && text.reads.is_empty() {
                let c_type = self.c_type(value.ty);
                self.defined.push(Defined {
                    index,
                    name: name.clone(),
                    c_type,
                    value: text.text,
                });
                defined = true;
            }
        }
        self.decided.insert(index, defined);
        Ok(defined.then_some(name))
    }
}

/// The letters of a text the checker knows: a text in quotes or a constant
/// that is one.
fn known_letters(expr: &Expr) -> Option<&str> {
    match &expr.kind {
        ExprKind::Constant { value, .. } => known_letters(value),
        _ => letters_of(expr).filter(|_| expr.ty == Type::Text),
    }
}

/// C computes the value while it compiles: written numbers, other
/// constants and the operators of C on real numbers. A whole number
/// operator checks its result, and `%` and `^` call a function.
fn computed_by_c(expr: &Expr) -> bool {
    let real = matches!(expr.ty, Type::Real | Type::Float32);
    let narrow = !matches!(expr.ty, Type::Whole(whole) if whole.wide());
    match &expr.kind {
        ExprKind::Number(_) | ExprKind::Whole(_) | ExprKind::Known(Known::Whole(_)) => narrow,
        ExprKind::Constant { value, .. } => computed_by_c(value),
        ExprKind::Negate(inner) => real && computed_by_c(inner),
        ExprKind::Binary { op, left, right } => {
            real && matches!(
                op,
                BinaryOp::Add | BinaryOp::Subtract | BinaryOp::Multiply | BinaryOp::Divide
            ) && computed_by_c(left)
                && computed_by_c(right)
        }
        ExprKind::Convert(inner) => {
            let from = match inner.ty {
                Type::Real | Type::Float32 => true,
                Type::Whole(whole) => !whole.wide(),
                _ => false,
            };
            real && from && computed_by_c(inner)
        }
        _ => false,
    }
}

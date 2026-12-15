//! A match as C: a `switch` on the case of its value, with each arm in
//! braces behind its `case`, and `_` behind `default`. An `Option` with no
//! tag asks for its case with an `if`.

use super::{
    Writer,
    emit::{CExpr, Frame, Node},
    value::refused,
};
use crate::{
    error::Error,
    typed::{Block, Expr, Type},
};

/// An arm of a match with its lines of C.
type Body = (Option<usize>, Vec<Node>);

impl Writer<'_> {
    /// A match, which gives a value of the type `ty`.
    pub(super) fn switch(
        &mut self,
        value: &Expr,
        arms: &[(Option<usize>, Block)],
        ty: Type,
        f: &mut Frame,
    ) -> Result<CExpr, Error> {
        let result = if ty == Type::Unit {
            None
        } else {
            let c_type = self.c_type(ty);
            Some(f.slot(&c_type, "chosen", &self.zero_init(ty)))
        };
        let (read, owned) = self.operand(value, f)?;
        let read = if owned {
            self.fixed(read, value.ty, "value", f)
        } else {
            read
        };
        let tagless = matches!(value.ty, Type::Struct(index) if self.spared(index).is_some());
        if !tagless {
            f.switches.push(f.loops.len());
        }
        let mut bodies = Vec::with_capacity(arms.len());
        for (case, block) in arms {
            f.open();
            let given = self.block(block, f)?;
            // A block that leaves its function or its loop gives no value.
            if let Some(result) = &result
                && block.tail.is_some()
                && !given.text.is_empty()
            {
                f.line(format!("{result} = {};", given.text));
            }
            bodies.push((*case, f.close()));
        }
        if tagless {
            self.ifs(value.ty, &read.text, bodies, f)?;
        } else {
            f.switches.pop();
            self.cases(value.ty, &read.text, bodies, f);
        }
        self.done_with(value.ty, &read.text, owned, f);
        Ok(result.map_or_else(CExpr::none, CExpr::fixed))
    }

    /// The arms in a `switch` on the case of `value`, of the enum `ty`.
    /// Each arm but the last ends with a `break`, and a last arm with
    /// nothing to do is left out.
    fn cases(&self, ty: Type, value: &str, mut bodies: Vec<Body>, f: &mut Frame) {
        if bodies.last().is_some_and(|(_, lines)| lines.is_empty()) {
            bodies.pop();
        }
        let count = bodies.len();
        f.open();
        for (at, (case, lines)) in bodies.into_iter().enumerate() {
            let head = match case {
                Some(case) => format!("case {}:", self.case_label(ty, case)),
                None => "default:".to_string(),
            };
            f.open();
            let jumps = ends_with_jump(&lines);
            f.extend(lines);
            if at + 1 < count && !jumps {
                f.line("break;".to_string());
            }
            let inside = f.close();
            f.nest(vec![(head, inside)]);
        }
        let inside = f.close();
        f.nest(vec![(
            format!("switch ({})", self.case_of(ty, value)),
            inside,
        )]);
    }

    /// The arms of an `Option` with no tag, each behind an `if` that asks
    /// for its case. The last arm runs when no arm before it did.
    fn ifs(
        &self,
        ty: Type,
        value: &str,
        mut bodies: Vec<Body>,
        f: &mut Frame,
    ) -> Result<(), Error> {
        let mut rest = bodies.pop().map(|(_, lines)| lines).unwrap_or_default();
        while let Some((case, lines)) = bodies.pop() {
            let case = case.ok_or_else(refused)?;
            let mut arms = vec![(format!("if ({})", self.is_case(ty, value, case)), lines)];
            if !rest.is_empty() {
                arms.push(("else".to_string(), rest));
            }
            f.open();
            f.nest(arms);
            rest = f.close();
        }
        f.extend(rest);
        Ok(())
    }
}

/// The last line leaves the arm: a `return`, a `goto`, a `break` or a
/// `continue`.
fn ends_with_jump(lines: &[Node]) -> bool {
    matches!(lines.last(), Some(Node::Line { text, .. })
        if text.starts_with("return") || text.starts_with("goto ") || text == "break;" || text == "continue;")
}

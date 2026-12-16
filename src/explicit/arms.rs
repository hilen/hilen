//! The matches of explicit code, written like Rust: `match` in front of
//! the value, each case with its enum in front of it and a `=>` behind
//! it, and the value of each arm in `{ }`.

use super::{
    Printer,
    doc::{Doc, text},
    type_text,
};
use crate::{
    ast::{Arm, Expr, TEXT, VOID},
    check::Written,
    error::Pos,
};

impl Printer<'_> {
    /// A match on `value`, with 1 arm to a line.
    pub(super) fn matched(&mut self, value: &Expr, arms: &[Arm]) -> Doc {
        let value = self.value(value, 0);
        let mut inside = Vec::new();
        for arm in arms {
            inside.push(Doc::Hard);
            inside.extend(self.comments_before(arm.pos.line));
            inside.push(Doc::Mark(arm.pos.line));
            inside.push(self.arm(arm));
        }
        written_match(value, inside)
    }

    /// An arm whose value stands on the line of its case keeps that 1
    /// line, like `Shape.Circle(r: F64) => { PI * r^2 }`.
    fn arm(&mut self, arm: &Arm) -> Doc {
        let head = self.arm_head(arm);
        let body = &arm.body;
        let body = match &body.tail {
            Some(tail)
                if body.statements.is_empty()
                    && tail.pos.line == arm.pos.line
                    && body.end.line == arm.pos.line
                    && !self.facts().drops.contains_key(&body.end) =>
            {
                Doc::Group(None, vec![text("{ "), self.value(tail, 0), text(" }")])
            }
            _ => self.block(body, false),
        };
        Doc::Group(None, vec![text(format!("{head} => ")), body])
    }

    /// The case of an arm with its enum in front of it and the names of
    /// its values with their types, or `_`.
    fn arm_head(&self, arm: &Arm) -> String {
        let Some(case) = &arm.case else {
            return "_".to_string();
        };
        let owner = match (self.facts().prefixes.get(&arm.pos), &arm.owner) {
            (Some(Written::Is(found)), _) => Some(found.clone()),
            (_, Some(written)) => Some(type_text(written)),
            (_, None) => None,
        };
        let mut head = match owner {
            Some(owner) => format!("{owner}.{case}"),
            None => case.clone(),
        };
        if !arm.binds.is_empty() {
            let binds: Vec<String> = arm
                .binds
                .iter()
                .map(|bind| match &bind.name {
                    None => "_".to_string(),
                    Some(name) => match bind
                        .ty
                        .as_ref()
                        .map(type_text)
                        .or_else(|| self.name_type(bind.pos))
                    {
                        Some(ty) => format!("{name}: {ty}"),
                        None => name.clone(),
                    },
                })
                .collect();
            head.push_str(&format!("({})", binds.join(" ")));
        }
        head
    }

    /// A `?` at `pos` that drops locals on its way out, written out as a
    /// match. The first case gives what it holds, the other one runs the
    /// drops and leaves the function with that case. `gives` is the type
    /// of what the first case holds.
    pub(super) fn try_out(
        &mut self,
        inner: &Expr,
        error: Option<&Written>,
        gives: &Written,
        pos: Pos,
    ) -> Doc {
        let option = error.is_none();
        let value = self.value(inner, 0);
        let found = self.free_name("found");
        let base = if option { "Option" } else { "Result" };
        let matched = match (gives, error) {
            (Written::Is(ty), Some(Written::Is(reason))) if reason != TEXT => {
                format!("Result<{ty}, {reason}>")
            }
            (_, Some(Written::Varies)) => base.to_string(),
            (Written::Is(ty), _) if ty != VOID => format!("{base}<{ty}>"),
            _ => base.to_string(),
        };
        let first = if option { "Some" } else { "Ok" };
        let first = match gives {
            Written::Is(ty) if ty == VOID => format!("{matched}.{first} => {{}}"),
            Written::Is(ty) => format!("{matched}.{first}({found}: {ty}) => {{ {found} }}"),
            Written::Varies => format!("{matched}.{first}({found}) => {{ {found} }}"),
        };
        let owner = self.gives.as_deref().unwrap_or_default();
        let (head, back) = if option {
            (format!("{matched}.None"), format!("return {owner}.None"))
        } else {
            let why = self.free_name("why");
            let bind = match error {
                Some(Written::Is(ty)) => format!("{why}: {ty}"),
                _ => why.clone(),
            };
            (
                format!("{matched}.Err({bind})"),
                format!("return {owner}.Err({why})"),
            )
        };
        let mut leave = self.drops_at(pos);
        leave.push(Doc::Hard);
        leave.push(text(back));
        let other = Doc::Group(
            Some(0),
            vec![
                text(format!("{head} => {{")),
                Doc::Nest(leave),
                Doc::Hard,
                text("}"),
            ],
        );
        written_match(value, vec![Doc::Hard, text(first), Doc::Hard, other])
    }
}

/// `match`, the value and the arms in `{ }`.
fn written_match(value: Doc, arms: Vec<Doc>) -> Doc {
    Doc::Group(
        Some(0),
        vec![
            text("match "),
            value,
            text(" {"),
            Doc::Nest(arms),
            Doc::Hard,
            text("}"),
        ],
    )
}

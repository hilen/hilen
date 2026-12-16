//! The blocks of a function in explicit code: their statements, the
//! drops where the code leaves them, and the values that wait for those
//! drops.

use std::{
    collections::{HashMap, HashSet},
    mem::{replace, take},
};

use super::{
    Printer,
    doc::{Doc, text},
    type_text,
    value::ATOM,
};
use crate::{
    ast::{Block, Expr, ExprKind, Statement, VOID},
    check::{Dropped, Written},
    error::Pos,
};

impl Printer<'_> {
    /// The statements of a block in `{ }`. `gives` says the block is the
    /// body of a function, whose value stands behind `return`.
    pub(super) fn block(&mut self, block: &Block, gives: bool) -> Doc {
        let handed = self.handed.clone();
        let mut inside = Vec::new();
        for statement in &block.statements {
            let pos = statement.pos();
            let line = pos.line;
            inside.push(Doc::Hard);
            inside.extend(self.comments_before(line));
            inside.push(Doc::Mark(line));
            let outer = self.start_line(pos);
            let doc = self.statement(statement);
            inside.extend(self.end_line(outer));
            inside.push(doc);
            inside.extend(self.trailing(line));
            // A way out writes the drops of its line in front of its word.
            let leaves = matches!(
                statement,
                Statement::Return { .. } | Statement::Break(_) | Statement::Continue(_)
            );
            if self.facts.tries.contains_key(&pos) {
                // Named locals drop only on the error path of a standalone question mark.
                let values = self
                    .facts
                    .drops
                    .get(&pos)
                    .into_iter()
                    .flatten()
                    .filter(|value| matches!(value, Dropped::Value(_)));
                inside.extend(self.drop_lines(values));
            } else if !leaves {
                inside.extend(self.drops_at(pos));
            }
        }
        let end = Doc::Mark(block.end.line);
        match &block.tail {
            Some(tail) => {
                let line = tail.pos.line;
                inside.push(Doc::Hard);
                inside.extend(self.comments_before(line));
                inside.push(Doc::Mark(line));
                let outer = self.start_line(tail.pos);
                let value = self.value(tail, 0);
                inside.extend(self.end_line(outer));
                let mut drops = self.drops_at(block.end);
                let word = if gives { "return " } else { "" };
                match self.facts.held.get(&block.end) {
                    // The drops run after the last line, which gives no value.
                    Some(Written::Is(ty)) if ty == VOID => {
                        inside.push(value);
                        inside.extend(self.trailing(line));
                        if !drops.is_empty() {
                            inside.push(Doc::Hard);
                            inside.push(end);
                            drops.remove(0);
                            inside.append(&mut drops);
                        }
                    }
                    // The value waits in a new local for the drops.
                    Some(held) => {
                        let name = self.new_name("value");
                        inside.push(Doc::Group(None, vec![text(waiting(&name, held)), value]));
                        inside.extend(self.trailing(line));
                        inside.append(&mut drops);
                        inside.push(Doc::Hard);
                        inside.push(text(format!("{word}{name}")));
                    }
                    None => {
                        if !drops.is_empty() {
                            drops.remove(0);
                            inside.append(&mut drops);
                            inside.push(Doc::Hard);
                        }
                        inside.push(Doc::Group(None, vec![text(word), value]));
                        inside.extend(self.trailing(line));
                    }
                }
            }
            None => {
                let mut drops = self.drops_at(block.end);
                if !drops.is_empty() {
                    inside.push(Doc::Hard);
                    inside.push(end);
                    drops.remove(0);
                    inside.append(&mut drops);
                }
            }
        }
        self.handed = handed;
        inside.extend(
            self.comments_before(block.end.line)
                .into_iter()
                .flat_map(|doc| [Doc::Hard, doc]),
        );
        if inside.is_empty() {
            return text("{}");
        }
        Doc::Group(
            Some(0),
            vec![
                text("{"),
                Doc::Nest(inside),
                Doc::Hard,
                Doc::Mark(block.end.line),
                text("}"),
            ],
        )
    }

    /// The line at `pos` starts: its values with no name get a name and a
    /// `let` line each while it is written. Gives what the line around it
    /// had, for `end_line`.
    fn start_line(&mut self, pos: Pos) -> (HashMap<Pos, Written>, Vec<Doc>) {
        let values = self.facts.temps.get(&pos).cloned().unwrap_or_default();
        let hoisting = values.into_iter().collect();
        (replace(&mut self.hoisting, hoisting), take(&mut self.lets))
    }

    /// The line ends: its `let` lines, each with a new line behind it, and
    /// the line around it goes on.
    fn end_line(&mut self, outer: (HashMap<Pos, Written>, Vec<Doc>)) -> Vec<Doc> {
        let (hoisting, lets) = outer;
        self.hoisting = hoisting;
        replace(&mut self.lets, lets)
            .into_iter()
            .flat_map(|doc| [doc, Doc::Hard])
            .collect()
    }

    /// The value with no name at `pos`, when it is one of the line being
    /// written: its `let` line goes in front of the line, and the value
    /// itself is its new name.
    pub(super) fn hoisted(&mut self, value: &Expr) -> Option<Doc> {
        // A match stands at the place of the value it matches.
        if matches!(value.kind, ExprKind::Match { .. }) {
            return None;
        }
        let ty = self.hoisting.remove(&value.pos)?;
        let made = self.value(value, 0);
        let name = self.new_name("value");
        self.named.insert(value.pos, name.clone());
        self.lets
            .push(Doc::Group(None, vec![text(waiting(&name, &ty)), made]));
        Some(text(name))
    }

    fn statement(&mut self, statement: &Statement) -> Doc {
        match statement {
            Statement::Declare {
                name,
                pos,
                ty,
                value,
            } => {
                let ty = ty.as_ref().map(type_text).or_else(|| self.name_type(*pos));
                self.binding(name, ty, value, None)
            }
            Statement::Assign { target, value, .. } => {
                if let crate::ast::ExprKind::Variable(name) = &target.kind
                    && self.facts.names.contains_key(&target.pos)
                {
                    let ty = self.name_type(target.pos);
                    return self.binding(name, ty, value, None);
                }
                Doc::Group(
                    None,
                    vec![self.value(target, 0), text(" = "), self.value(value, 0)],
                )
            }
            Statement::Guard {
                target,
                ty,
                value,
                otherwise,
                fresh,
                ..
            } => {
                let new = *fresh || ty.is_some() || self.facts.names.contains_key(&target.pos);
                if let (true, crate::ast::ExprKind::Variable(name)) = (new, &target.kind) {
                    let ty = ty
                        .as_ref()
                        .map(type_text)
                        .or_else(|| self.name_type(target.pos));
                    return self.binding(name, ty, value, Some(otherwise));
                }
                let otherwise = self.block(otherwise, false);
                Doc::Group(
                    None,
                    vec![
                        self.value(target, 0),
                        text(" = "),
                        self.value(value, 0),
                        text(" else "),
                        otherwise,
                    ],
                )
            }
            Statement::Update { target, value, .. } => {
                let target = self.value(target, 0);
                // `x++` holds the 1 it adds, which the source does not write.
                if matches!(value.kind, crate::ast::ExprKind::Whole(1))
                    && self.token_text(value.pos) == Some("++")
                {
                    return Doc::Group(None, vec![target, text("++")]);
                }
                Doc::Group(None, vec![target, text(" += "), self.value(value, 0)])
            }
            Statement::Expr(value) if self.facts.dropped_now.contains(&value.pos) => {
                Doc::Group(None, vec![self.value(value, ATOM), text(".drop()")])
            }
            Statement::Expr(value) => self.value(value, 0),
            Statement::Drop { value, .. } => {
                Doc::Group(None, vec![self.value(value, 0), text(";")])
            }
            Statement::While { condition, body } => {
                let condition = self.value(condition, 0);
                Doc::Group(
                    None,
                    vec![
                        text("while "),
                        condition,
                        text(" "),
                        self.block(body, false),
                    ],
                )
            }
            Statement::For {
                name,
                pos,
                ty,
                from,
                to,
                inclusive,
                body,
            } => {
                let ty = ty.as_ref().map(type_text).or_else(|| self.name_type(*pos));
                let head = match ty {
                    Some(ty) => format!("for {name}: {ty} = "),
                    None => format!("for {name} = "),
                };
                let (from, to) = (self.value(from, 5), self.value(to, 5));
                Doc::Group(
                    None,
                    vec![
                        text(head),
                        from,
                        text(if *inclusive { "..=" } else { ".." }),
                        to,
                        text(" "),
                        self.block(body, false),
                    ],
                )
            }
            Statement::Each {
                name,
                pos,
                ty,
                list,
                body,
            } => {
                let ty = ty.as_ref().map(type_text).or_else(|| self.name_type(*pos));
                let head = match ty {
                    Some(ty) => format!("for {name}: {ty} in "),
                    None => format!("for {name} in "),
                };
                let list = self.value(list, 0);
                Doc::Group(
                    None,
                    vec![text(head), list, text(" "), self.block(body, false)],
                )
            }
            Statement::Break(pos) => self.leaving(*pos, "break"),
            Statement::Continue(pos) => self.leaving(*pos, "continue"),
            Statement::Return { value, pos } => {
                let held = self.facts.held.get(pos);
                match (value, held) {
                    (Some(value), Some(held)) if !matches!(held, Written::Is(ty) if ty == VOID) => {
                        let value = self.value(value, 0);
                        let name = self.new_name("value");
                        let mut lines = self.drops_at(*pos);
                        lines.insert(0, Doc::Group(None, vec![text(waiting(&name, held)), value]));
                        lines.push(Doc::Hard);
                        lines.push(text(format!("return {name}")));
                        Doc::Group(None, lines)
                    }
                    (Some(value), _) => {
                        let value = self.value(value, 0);
                        self.after(
                            self.drops_at(*pos),
                            Doc::Group(None, vec![text("return "), value]),
                        )
                    }
                    (None, _) => self.after(self.drops_at(*pos), text("return")),
                }
            }
        }
    }

    /// `break` or `continue` at `pos`, behind the drops it runs.
    fn leaving(&self, pos: Pos, word: &str) -> Doc {
        self.after(self.drops_at(pos), text(word))
    }

    /// `last` on a line of its own behind the lines `lines`, which each
    /// start with a new line.
    fn after(&self, mut lines: Vec<Doc>, last: Doc) -> Doc {
        if lines.is_empty() {
            return last;
        }
        lines.remove(0);
        lines.push(Doc::Hard);
        lines.push(last);
        Doc::Group(None, lines)
    }

    /// A line for each `drop` that runs where the code leaves at `pos`,
    /// each one behind a new line.
    pub(super) fn drops_at(&self, pos: Pos) -> Vec<Doc> {
        let dropped = self.facts.drops.get(&pos).into_iter().flatten();
        self.drop_lines(dropped)
    }

    /// A line for each of the values `dropped`, each one behind a new line.
    pub(super) fn drop_lines<'d>(
        &self,
        dropped: impl IntoIterator<Item = &'d Dropped>,
    ) -> Vec<Doc> {
        dropped
            .into_iter()
            .flat_map(|value| {
                let name = match value {
                    Dropped::Name(name) => name.as_str(),
                    Dropped::Value(at) => self.named.get(at).map_or("", String::as_str),
                };
                [Doc::Hard, text(format!("{name}.drop()"))]
            })
            .collect()
    }

    /// `base`, or `base` with the first number behind it that makes a name
    /// the source does not write.
    pub(super) fn free_name(&self, base: &str) -> String {
        self.name_besides(base, &HashSet::new())
    }

    /// A name like `free_name` that also differs from each name explicit
    /// code added so far in this block and the blocks around it.
    fn new_name(&mut self, base: &str) -> String {
        let name = self.name_besides(base, &self.handed);
        self.handed.insert(name.clone());
        name
    }

    fn name_besides(&self, base: &str, taken: &HashSet<String>) -> String {
        let free = |name: &String| !self.words.contains(name) && !taken.contains(name);
        std::iter::once(base.to_string())
            .chain((2..).map(|number| format!("{base}{number}")))
            .find(free)
            .unwrap_or_default()
    }

    /// A new name with its value, and the block of its `else` for a guard.
    fn binding(
        &mut self,
        name: &str,
        ty: Option<String>,
        value: &crate::ast::Expr,
        otherwise: Option<&Block>,
    ) -> Doc {
        let head = match ty {
            Some(ty) => format!("let {name}: {ty} = "),
            None => format!("let {name} = "),
        };
        let mut docs = vec![text(head), self.value(value, 0)];
        if let Some(otherwise) = otherwise {
            docs.push(text(" else "));
            docs.push(self.block(otherwise, false));
        }
        Doc::Group(None, docs)
    }

    /// The type the checker found for the new name at `pos`, None where no
    /// 1 type fits it.
    pub(super) fn name_type(&self, pos: Pos) -> Option<String> {
        match self.facts.names.get(&pos) {
            Some(Written::Is(ty)) => Some(ty.clone()),
            _ => None,
        }
    }
}

/// The head of the new local `name` that keeps a value while drops run.
fn waiting(name: &str, held: &Written) -> String {
    match held {
        Written::Is(ty) => format!("let {name}: {ty} = "),
        Written::Varies => format!("let {name} = "),
    }
}

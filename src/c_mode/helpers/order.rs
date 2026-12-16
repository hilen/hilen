use std::collections::{HashMap, HashSet};

use super::{Kind, Out, Region, Writer};
use crate::{
    c_mode::tokens::{Kind as TokenKind, piece, tokens},
    typed::Type,
};

struct Section {
    after: usize,
    body: Out,
    kind: Part,
}

enum Part {
    Constant(usize),
    Copies,
    Table,
    Helper(usize),
    Method(usize),
}

impl Part {
    fn owner(&self, writer: &Writer<'_>) -> Option<usize> {
        match *self {
            Self::Method(at) => writer.function_at(at).method_of,
            Self::Helper(at) => {
                let kind = &writer.helpers.asked[at].0;
                let target = match kind {
                    Kind::Callback(target) => target.as_ref(),
                    _ => kind,
                };
                match *target {
                    Kind::Fields(index)
                    | Kind::Clone(Type::Struct(index))
                    | Kind::Drop(Type::Struct(index))
                    | Kind::Hash(Type::Struct(index))
                    | Kind::Same(Type::Struct(index))
                    | Kind::Predicate(Type::Struct(index), _)
                    | Kind::Less(Type::Struct(index), _)
                    | Kind::Order(Type::Struct(index))
                    | Kind::Write(Type::Struct(index)) => Some(index),
                    _ => None,
                }
            }
            Self::Copies | Self::Constant(_) | Self::Table => None,
        }
    }
}

fn words(text: &str) -> impl Iterator<Item = &str> {
    let mut field = false;
    tokens(text).into_iter().filter_map(move |token| {
        let word = piece(text, &token);
        let include = !field && token.kind == TokenKind::Word;
        field = matches!(word, "." | "->");
        include.then_some(word)
    })
}

fn last_type(body: &Out, positions: &HashMap<String, usize>) -> Option<usize> {
    words(body.text())
        .filter_map(|word| positions.get(word))
        .copied()
        .max()
}

fn need_tables(body: &Out, after: usize, needed: &mut HashMap<String, usize>) {
    for word in words(body.text()) {
        if let Some(slot) = needed.get_mut(word) {
            *slot = after.min(*slot);
        }
    }
}

impl Writer<'_> {
    pub(in crate::c_mode) fn write_types(&self, out: &mut Out) {
        let mut regions = Vec::new();
        for ty in self.type_order() {
            self.write_type(ty, out, &mut regions);
        }
    }

    fn type_positions(&self, types: &[Type]) -> HashMap<String, usize> {
        let mut positions = HashMap::new();
        for (index, ty) in types.iter().enumerate() {
            let name = match *ty {
                Type::Function(at) => {
                    let name = self.callable(at);
                    positions.insert(format!("closure_{name}"), index + 1);
                    name
                }
                Type::Struct(at) => {
                    for case in &self.cases[at] {
                        positions.insert(case.clone(), index + 1);
                    }
                    self.structs[at].clone()
                }
                _ => continue,
            };
            positions.insert(name, index + 1);
        }
        // These prototypes need the type before the first call.
        for (kind, name) in &self.helpers.asked {
            if let Some(slot) = words(&self.helper_head(kind, name))
                .filter_map(|word| positions.get(word))
                .copied()
                .max()
            {
                positions.insert(name.clone(), slot);
            }
        }
        // A call needs the types in the callee's prototype.
        for at in self
            .written
            .iter()
            .map(|(at, _)| *at)
            .chain(self.externs.borrow().iter().copied())
            .chain(self.called_across.borrow().iter().copied())
        {
            let prototype = self.prototype(at);
            let slot = words(&prototype)
                .filter_map(|word| positions.get(word))
                .copied()
                .max();
            if let Some(slot) = slot {
                positions.insert(self.functions[at].clone(), slot);
            }
        }
        positions
    }

    fn sections(&mut self, types: &[Type]) -> Vec<Section> {
        let mut positions = self.type_positions(types);
        let mut sections = Vec::new();
        for at in self.helpers.copies_of() {
            let mut body = Out::default();
            self.write_copies(at, &mut body);
            let after = last_type(&body, &positions).unwrap_or(0);
            positions.insert(self.copies_name(at), after);
            sections.push(Section {
                after,
                body,
                kind: Part::Copies,
            });
        }
        let mut tables = Vec::new();
        for (key, value, name) in self.helpers.tables.clone() {
            let mut table = Out::default();
            self.write_table(key, value, &name, &mut table);
            positions.insert(name.clone(), last_type(&table, &positions).unwrap_or(0));
            tables.push((name, table));
        }
        for (name, body) in self.closure_tables() {
            positions.insert(name.clone(), last_type(&body, &positions).unwrap_or(0));
            tables.push((name, body));
        }
        let last = types.len();
        let mut needed = tables
            .iter()
            .map(|(name, _)| (name.clone(), last + 1))
            .collect::<HashMap<_, _>>();
        for (index, nodes) in self.helpers.code.iter().enumerate() {
            let mut body = Out::default();
            body.nodes(nodes, 0);
            let after = last_type(&body, &positions).unwrap_or(last);
            sections.push(Section {
                after,
                body,
                kind: Part::Helper(index),
            });
        }
        let names: HashSet<_> = self.defined.iter().map(|d| d.name.as_str()).collect();
        let mut constants = HashSet::new();
        for (at, nodes) in &self.written {
            let Some(owner) = self.function_at(*at).method_of else {
                continue;
            };
            let mut body = Out::default();
            body.nodes(nodes, 0);
            let start = positions.get(&self.structs[owner]).copied().unwrap_or(last);
            let after = start.max(last_type(&body, &positions).unwrap_or(0));
            sections.push(Section {
                after,
                body,
                kind: Part::Method(*at),
            });
        }
        // Keep the entire group together when one method needs a later type.
        let mut group_end = vec![0; self.structs.len()];
        for section in &sections {
            constants.extend(
                words(section.body.text())
                    .filter(|word| names.contains(word))
                    .map(String::from),
            );
            if let Some(owner) = section.kind.owner(self) {
                group_end[owner] = group_end[owner].max(section.after);
            }
        }
        for section in &mut sections {
            if let Some(owner) = section.kind.owner(self) {
                section.after = group_end[owner];
            }
            need_tables(&section.body, section.after, &mut needed);
        }
        for defined in self.defined.iter().rev() {
            if constants.contains(&defined.name) {
                let mut body = Out::default();
                let pos = self.program.constants[defined.index].pos;
                body.marked(&defined.definition(), pos.line);
                constants.extend(words(body.text()).map(String::from));
                sections.push(Section {
                    after: 0,
                    body,
                    kind: Part::Constant(defined.index),
                });
            }
        }
        self.defined
            .retain(|defined| !constants.contains(&defined.name));
        let table_start = sections.len();
        // A table goes before its first use. Outer tables need their inner tables first.
        for (name, body) in tables.into_iter().rev() {
            let after = needed[name.as_str()];
            need_tables(&body, after, &mut needed);
            sections.push(Section {
                after,
                body,
                kind: Part::Table,
            });
        }
        sections[table_start..].reverse();
        sections.sort_by_key(|section| {
            let order = match section.kind {
                Part::Constant(at) => (0, None, 0, self.program.constants[at].pos.line),
                Part::Copies => (1, None, 0, 0),
                Part::Table => (2, None, 0, 0),
                Part::Helper(at) => (3, section.kind.owner(self), 0, at),
                Part::Method(at) => (
                    3,
                    section.kind.owner(self),
                    1,
                    self.function_at(at).pos.line,
                ),
            };
            (section.after, order)
        });
        sections
    }

    pub(in crate::c_mode) fn write_type_groups(
        &mut self,
        out: &mut Out,
    ) -> (Vec<Region>, HashSet<usize>) {
        let types = self.type_order();
        let mut sections = self.sections(&types).into_iter().peekable();
        let mut helpers: HashMap<_, _> = self
            .helpers
            .asked
            .iter()
            .map(|(kind, name)| (name.as_str(), kind))
            .collect();
        let mut functions: HashMap<_, _> = self
            .written
            .iter()
            .map(|(at, _)| *at)
            .chain(self.externs.borrow().iter().copied())
            .chain(self.called_across.borrow().iter().copied())
            .filter(|at| !self.declared_elsewhere(*at))
            .map(|at| (self.functions[at].as_str(), at))
            .collect();
        let mut regions = Vec::new();
        let mut declared = HashSet::new();
        for slot in 0..=types.len() + 1 {
            if slot > 0 && slot <= types.len() {
                self.write_type(types[slot - 1], out, &mut regions);
            }
            while let Some(section) = sections.next_if(|section| section.after == slot) {
                match section.kind {
                    Part::Helper(index) => {
                        helpers.remove(self.helpers.asked[index].1.as_str());
                    }
                    Part::Method(at) => {
                        functions.remove(self.functions[at].as_str());
                        declared.insert(at);
                    }
                    _ => {}
                }
                let mut heads = Vec::new();
                for word in words(section.body.text()) {
                    if let Some(kind) = helpers.remove(word) {
                        heads.push(self.helper_head(kind, word));
                    } else if let Some(at) = functions.remove(word) {
                        heads.push(self.prototype(at));
                        declared.insert(at);
                    }
                }
                if !heads.is_empty() {
                    out.gap();
                    for head in heads {
                        out.line(&format!("{head};"));
                    }
                }
                out.gap();
                let first = out.at();
                out.append(section.body);
                match section.kind {
                    Part::Method(at) if self.mine(at) => {
                        regions.push(self.function_region(at, first, out.at()));
                    }
                    Part::Helper(index) => {
                        let hook = match self.helpers.asked[index].0 {
                            Kind::Clone(Type::Struct(i)) => self.program.structs[i].copy,
                            Kind::Drop(Type::Struct(i)) => self.program.structs[i].drop,
                            _ => None,
                        };
                        if let Some(at) = hook.filter(|at| self.mine(*at) && self.local_hook(*at)) {
                            regions.push(self.function_region(at, first, out.at()));
                        }
                    }
                    Part::Constant(at) => {
                        let constant = &self.program.constants[at];
                        regions.push(Region {
                            first: constant.pos.line,
                            last: constant.last_line,
                            lines: first..out.at(),
                        });
                    }
                    _ => {}
                }
            }
        }
        (regions, declared)
    }
}

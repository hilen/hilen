//! The C functions and tables the code needs besides the functions of the
//! program: the copy and the drop of a struct, the functions the standard
//! library calls on 1 element of a list, the table of each list type, the hash
//! and the compare of a key, the orders `sorted` and `sorted_by` ask for, the
//! writing of a value, and the table of each function value.

use std::{
    collections::{BTreeSet, HashMap},
    iter::repeat,
};

use super::{
    Region, Writer,
    emit::{CExpr, Frame, Node, Out, address_of, declare, member, pointer},
    names::clean,
    texts::VIEW,
    types::list_class,
};
use crate::{
    ast::Comparison,
    error::Error,
    typed::{self, Type},
};

/// The start of the name of the table of a list type, a `static const`
/// that no call changes.
pub(super) const TABLE: &str = "table_";

/// What a helper is for.
#[derive(Clone, PartialEq, Eq, Hash)]
pub(super) enum Kind {
    /// Copies the struct value at an address where it stands, so it shares
    /// nothing with the value its bits came from. The table of a list of it
    /// calls it too.
    Clone(Type),
    /// Drops the struct value at an address: runs its `drop`, then drops
    /// its fields. The table of a list of it calls it too.
    Drop(Type),
    Hash(Type),
    Same(Type),
    /// Gives 2 elements to a function value and says if the first goes in
    /// front, for `sorted_by`.
    Less(Type),
    /// Says if the first of 2 elements is less than the second, for
    /// `sorted`.
    Order(Type),
    /// Writes a value the way `print` writes it inside another value.
    Write(Type),
    /// Writes the fields of a struct in braces.
    Fields(usize),
    /// Drops or copies the copies of the function value at a place.
    CopiesDrop(usize),
    CopiesClone(usize),
}

#[derive(Default)]
pub(super) struct Helpers {
    /// Each helper with its C name, in the order they were asked for.
    asked: Vec<(Kind, String)>,
    named: HashMap<Kind, String>,
    /// The code of the helpers that are done, the first `asked` ones.
    code: Vec<Vec<Node>>,
    /// The table of each list type: its key and value types and its name.
    tables: Vec<(Option<Type>, Type, String)>,
    /// The table of each function value: its function, the copies that are
    /// lent, and its name.
    closures: Vec<(usize, Vec<bool>, String)>,
    /// The function values whose copies have a struct of C.
    copies: BTreeSet<usize>,
    /// The helpers whose code `one_line` writes now. A value that holds a
    /// value of its own type reaches its own helper again, which ends there.
    trying: Vec<Kind>,
}

impl Helpers {
    pub(super) fn copies_of(&self) -> Vec<usize> {
        self.copies.iter().copied().collect()
    }
}

impl Writer<'_> {
    /// The name of a helper, which the C then writes.
    fn helper(&mut self, kind: Kind, base: &str) -> String {
        if let Some(name) = self.helpers.named.get(&kind) {
            return name.clone();
        }
        let name = self.names.fresh(base);
        self.helpers.named.insert(kind.clone(), name.clone());
        self.helpers.asked.push((kind, name.clone()));
        name
    }

    /// The line that `code` writes for `value` when it writes only 1, so
    /// the line stands where a call of a helper would. The value is a
    /// place, or the line reads it once, so it is computed once. None when
    /// the code needs a helper.
    pub(super) fn one_line(
        &mut self,
        kind: Kind,
        value: &str,
        code: impl FnOnce(&mut Self, &mut Frame),
    ) -> Option<String> {
        if self.helpers.named.contains_key(&kind) || self.helpers.trying.contains(&kind) {
            return None;
        }
        self.helpers.trying.push(kind);
        let mut scratch = Frame::new(self.names.clone(), usize::MAX);
        code(self, &mut scratch);
        self.helpers.trying.pop();
        let lines = scratch.done();
        let [Node::Line { text, .. }] = lines.as_slice() else {
            return None;
        };
        let once = CExpr::fixed(value).is_place() || text.matches(value).count() == 1;
        once.then(|| text.clone())
    }

    pub(super) fn clone_helper(&mut self, ty: Type) -> String {
        let base = format!("clone_{}", self.tag(ty));
        self.helper(Kind::Clone(ty), &base)
    }

    pub(super) fn drop_helper(&mut self, ty: Type) -> String {
        let base = format!("drop_{}", self.tag(ty));
        self.helper(Kind::Drop(ty), &base)
    }

    /// The function a table names to drop an element of the type where it
    /// stands: one of the standard library, the drop of a struct, or
    /// nullptr when the element holds nothing to drop.
    fn in_place_drop(&mut self, ty: Type) -> String {
        if !self.counted(ty) {
            return "nullptr".to_string();
        }
        match ty {
            Type::Text => "Text_drop_at".to_string(),
            Type::Array(_) => "Array_drop_at".to_string(),
            Type::Dict(_) => "Dictionary_drop_at".to_string(),
            Type::Heap(_) => "Heap_drop_at".to_string(),
            Type::Weak(_) => "Weak_drop_at".to_string(),
            Type::Function(_) => "math_function_drop_at".to_string(),
            _ => self.drop_helper(ty),
        }
    }

    /// The function a table names to copy an element of the type where it
    /// stands, like `in_place_drop`. A struct that runs a `drop` and has no
    /// `clone` is never copied, like a heap.
    fn in_place_clone(&mut self, ty: Type) -> String {
        if !self.counted(ty) {
            return "nullptr".to_string();
        }
        match ty {
            Type::Text => "Text_clone_at".to_string(),
            Type::Array(_) => "Array_clone_at".to_string(),
            Type::Dict(_) => "Dictionary_clone_at".to_string(),
            Type::Heap(_) => "Heap_clone_at".to_string(),
            Type::Weak(_) => "Weak_copy_at".to_string(),
            Type::Function(_) => "math_function_clone_at".to_string(),
            Type::Struct(index)
                if self.program.structs[index].drop.is_some()
                    && self.program.structs[index].copy.is_none() =>
            {
                "Heap_clone_at".to_string()
            }
            _ => self.clone_helper(ty),
        }
    }

    /// The table a table of elements of the type passes to their
    /// functions: the one of the elements of a list or a dictionary, or of
    /// the value of a heap. None for any other type.
    fn inner_table(&mut self, ty: Type) -> Option<String> {
        match ty {
            Type::Array(_) | Type::Dict(_) => Some(self.table(ty)),
            Type::Heap(at) => Some(self.table_of(None, self.program.heaps[at])),
            _ => None,
        }
    }

    pub(super) fn same_helper(&mut self, ty: Type) -> String {
        let base = format!("same_{}", self.tag(ty));
        self.helper(Kind::Same(ty), &base)
    }

    fn hash_helper(&mut self, ty: Type) -> String {
        let base = format!("hash_{}", self.tag(ty));
        self.helper(Kind::Hash(ty), &base)
    }

    pub(super) fn less_helper(&mut self, ty: Type) -> String {
        let base = format!("less_{}", self.tag(ty));
        self.helper(Kind::Less(ty), &base)
    }

    /// The C name of a method of the struct `ty` that `pick` names, like
    /// its own `==`, which the C then has.
    pub(super) fn own(
        &mut self,
        ty: Type,
        pick: impl Fn(&typed::Struct) -> Option<usize>,
    ) -> Option<String> {
        let Type::Struct(index) = ty else {
            return None;
        };
        let function = pick(&self.program.structs[index])?;
        self.ask(function);
        Some(self.functions[function].clone())
    }

    pub(super) fn order_helper(&mut self, ty: Type) -> String {
        let base = format!("order_{}", self.tag(ty));
        self.helper(Kind::Order(ty), &base)
    }

    pub(super) fn write_helper(&mut self, ty: Type) -> String {
        let base = format!("write_{}", self.tag(ty));
        self.helper(Kind::Write(ty), &base)
    }

    pub(super) fn fields_helper(&mut self, index: usize) -> String {
        let base = format!("write_fields_{}", self.tag(Type::Struct(index)));
        self.helper(Kind::Fields(index), &base)
    }

    /// The table of the array or dictionary type `ty`.
    pub(super) fn table(&mut self, ty: Type) -> String {
        let (key, value) = match ty {
            Type::Array(at) => (None, self.program.arrays[at]),
            Type::Dict(at) => {
                let (key, value) = self.program.dicts[at];
                (Some(key), value)
            }
            _ => (None, Type::Unit),
        };
        self.table_of(key, value)
    }

    /// The C type of a value of the type, None for a type with no bytes.
    fn sized(&self, ty: Type) -> Option<String> {
        let c = self.c_type(ty);
        (c != "void").then_some(c)
    }

    /// The table of a list of values of the type `value`, with a key of
    /// the type `key` for a dictionary.
    pub(super) fn table_of(&mut self, key: Option<Type>, value: Type) -> String {
        if let Some((_, _, name)) = self
            .helpers
            .tables
            .iter()
            .find(|(known_key, known_value, _)| *known_key == key && *known_value == value)
        {
            return name.clone();
        }
        let base = match key {
            Some(key) => format!("{}_{}_dict", self.tag(key), self.tag(value)),
            None => format!("{}_list", self.tag(value)),
        };
        let name = self.names.fresh(&format!("{TABLE}{base}"));
        // The helpers and the structs of the table are asked for now, so
        // the C has them.
        // An inner table goes into the list first, so the C defines it
        // above the table that names it.
        self.c_type(value);
        self.in_place_clone(value);
        self.in_place_drop(value);
        self.inner_table(value);
        if let Some(key) = key {
            self.c_type(key);
            self.in_place_clone(key);
            self.in_place_drop(key);
            self.inner_table(key);
            self.hash_helper(key);
            self.same_helper(key);
        }
        self.helpers.tables.push((key, value, name.clone()));
        name
    }

    /// The table of the function value of the function at `at`, whose
    /// copies `lent` marks are names that stay where they are.
    pub(super) fn closure_table(&mut self, at: usize, lent: &[bool]) -> String {
        if let Some((_, _, name)) = self
            .helpers
            .closures
            .iter()
            .find(|(known, known_lent, _)| *known == at && known_lent == lent)
        {
            return name.clone();
        }
        let name = self.names.fresh(&format!("{}_type", self.functions[at]));
        if self.has_copies(at) {
            self.helpers.copies.insert(at);
        }
        if self.owns_copies(at, lent) {
            let base = format!("drop_copies_{}", self.functions[at]);
            self.helper(Kind::CopiesDrop(at), &base);
            let base = format!("clone_copies_{}", self.functions[at]);
            self.helper(Kind::CopiesClone(at), &base);
        }
        self.helpers
            .closures
            .push((at, lent.to_vec(), name.clone()));
        name
    }

    /// The function value at `at` keeps copies of names of the code around
    /// it.
    pub(super) fn has_copies(&self, at: usize) -> bool {
        let function = self.function_at(at);
        function.captures.as_ref().is_some_and(|captures| {
            captures
                .iter()
                .any(|local| function.locals[*local] != Type::Unit)
        })
    }

    /// A copy of the function value at `at` holds a list, a text or a
    /// function, which a drop of the value drops.
    fn owns_copies(&self, at: usize, lent: &[bool]) -> bool {
        let function = self.function_at(at);
        function
            .captures
            .iter()
            .flatten()
            .zip(lent)
            .any(|(local, lent)| !lent && self.counted(function.locals[*local]))
    }

    /// The C struct of the copies of the function value at `at`, which the
    /// C then defines.
    pub(super) fn copies_type(&mut self, at: usize) -> String {
        self.helpers.copies.insert(at);
        self.copies_name(at)
    }

    pub(super) fn copies_name(&self, at: usize) -> String {
        format!("{}_copies", self.functions[at])
    }

    /// Writes the code of each helper asked for that has none yet. Says if
    /// it wrote one, which can ask for more functions.
    pub(super) fn write_helpers(&mut self) -> Result<bool, Error> {
        let mut wrote = false;
        while self.helpers.code.len() < self.helpers.asked.len() {
            let (kind, name) = self.helpers.asked[self.helpers.code.len()].clone();
            let code = self.helper_code(&kind, &name)?;
            self.helpers.code.push(code);
            wrote = true;
        }
        Ok(wrote || !self.queue.is_empty())
    }

    /// The head of a helper, with the names of what it takes.
    fn helper_head(&self, kind: &Kind, name: &str) -> String {
        match kind {
            Kind::Write(ty) => {
                format!(
                    "static void {name}({})",
                    declare(&self.c_type(*ty), "value")
                )
            }
            Kind::Fields(index) => {
                format!(
                    "static void {name}({})",
                    declare(&self.c_type(Type::Struct(*index)), "value")
                )
            }
            // A table passes the table of what an element holds, which a
            // struct does not need.
            Kind::Clone(_) | Kind::Drop(_) => {
                format!("static void {name}(void *at, const math_type *)")
            }
            Kind::CopiesDrop(_) | Kind::CopiesClone(_) => {
                format!("static void {name}(void *at)")
            }
            Kind::Hash(_) => format!("static uint64_t {name}(const void *at)"),
            Kind::Same(_) | Kind::Order(_) => {
                format!("static bool {name}(const void *first, const void *second)")
            }
            Kind::Less(_) => {
                format!(
                    "static bool {name}(const void *function, const void *first, const void *second)"
                )
            }
        }
    }

    fn helper_code(&mut self, kind: &Kind, name: &str) -> Result<Vec<Node>, Error> {
        let head = self.helper_head(kind, name);
        let mut f = Frame::new(self.names.clone(), usize::MAX);
        for taken in [
            "value", "at", "first", "second", "function", "copy", "copies", "one", "other", "hash",
            "same",
        ] {
            f.names.keep(taken);
        }
        match kind {
            Kind::Clone(ty) => {
                let place = pointer(&self.c_type(*ty));
                f.line(format!("{} = at;", declare(&place, "value")));
                self.clone_code(*ty, "(*value)", &mut f);
            }
            Kind::Drop(ty) => {
                let place = pointer(&self.c_type(*ty));
                f.line(format!("{} = at;", declare(&place, "value")));
                self.drop_code(*ty, "(*value)", &mut f);
            }
            Kind::Hash(ty) => {
                let c_type = self.c_type(*ty);
                let place = pointer(&c_type);
                f.line(format!("{} = ({place})at;", declare(&place, "value")));
                if let Some(own) = self.own(*ty, |item| item.hash) {
                    f.line(format!("return {own}(*value);"));
                } else {
                    f.line("uint64_t hash = 0x9e3779b97f4a7c15u;");
                    self.leaves(*ty, &["(*value)".to_string()], false, &mut f);
                    f.line("return hash;");
                }
            }
            Kind::Same(ty) => {
                let c_type = self.c_type(*ty);
                let place = pointer(&c_type);
                f.line(format!("{} = ({place})first;", declare(&place, "one")));
                f.line(format!("{} = ({place})second;", declare(&place, "other")));
                if let Some(own) = self.own(*ty, |item| item.same) {
                    f.line(format!("return {own}(*one, *other);"));
                } else {
                    f.line("bool same = true;");
                    self.leaves(
                        *ty,
                        &["(*one)".to_string(), "(*other)".to_string()],
                        true,
                        &mut f,
                    );
                    f.line("return same;");
                }
            }
            Kind::Less(ty) => {
                let c_type = self.c_type(*ty);
                let place = pointer(&c_type);
                // The code of a function value takes a text as its view.
                let (taken, read) = if *ty == Type::Text {
                    (VIEW.to_string(), ".view")
                } else {
                    (c_type.clone(), "")
                };
                let call = format!(
                    "((bool (*)(math_function *, {taken}, {taken}))((const math_function *)function)->type->code)((math_function *)function, (*({place})first){read}, (*({place})second){read})"
                );
                f.line(format!("return {call};"));
            }
            Kind::Order(ty) => {
                let place = pointer(&self.c_type(*ty));
                let one = format!("(*({place})first)");
                let other = format!("(*({place})second)");
                let less = if *ty == Type::Text {
                    format!("Text_lt({one}.view, {other}.view)")
                } else if let Some(own) = self.own(*ty, |item| item.less) {
                    format!("{own}({one}, {other})")
                } else {
                    self.number_holds(Comparison::Less, (&one, *ty), (&other, *ty))
                };
                f.line(format!("return {less};"));
            }
            Kind::Write(ty) => self.write_code(*ty, "value", &mut f),
            Kind::Fields(index) => self.fields_code(*index, "value", &mut f),
            Kind::CopiesDrop(at) | Kind::CopiesClone(at) => {
                let up = matches!(kind, Kind::CopiesClone(_));
                self.copies_code(*at, up, &mut f);
            }
        }
        let lines = f.done();
        Ok(vec![Node::Nest {
            arms: vec![(head, lines)],
            effect: super::emit::Effect::default(),
            mark: None,
            end: None,
        }])
    }

    /// The code that copies the struct at `place` where it stands, after
    /// its bits were copied there: each list, text and function value in it
    /// is copied, then its `clone` runs on the copy.
    pub(super) fn clone_code(&mut self, ty: Type, place: &str, f: &mut Frame) {
        let Type::Struct(index) = ty else {
            return;
        };
        let program = self.program;
        let item = &program.structs[index];
        if item.cases.is_empty() {
            for (at, field) in item.fields.iter().enumerate() {
                let name = self.field_name(index, at).to_string();
                if let Some(line) = self.clone_line(field.ty, &member(place, &format!(".{name}"))) {
                    f.call(line);
                }
            }
        } else {
            for (case_at, case) in item.cases.iter().enumerate() {
                if !case.data.iter().any(|data| self.counted(*data)) {
                    continue;
                }
                f.open();
                for (data_at, data) in case.data.iter().enumerate() {
                    let path = self.case_value(ty, case_at, data_at);
                    if let Some(line) = self.clone_line(*data, &member(place, &path)) {
                        f.call(line);
                    }
                }
                let inside = f.close();
                f.nest(vec![(
                    format!("if ({})", self.is_case(ty, place, case_at)),
                    inside,
                )]);
            }
        }
        if let Some(own) = item.copy {
            self.ask(own);
            f.call(format!("{}({});", self.functions[own], given_value(place)));
        }
    }

    /// The line that copies the value at `place` where it stands, after its
    /// bits were copied there. None for a value that shares nothing.
    pub(super) fn clone_line(&mut self, ty: Type, place: &str) -> Option<String> {
        if !self.counted(ty) {
            return None;
        }
        let set = given_value(place);
        Some(match ty {
            Type::Text => format!("{set} = Text_clone({});", member(place, ".view")),
            Type::Function(_) => {
                format!("{set} = math_function_clone({});", address_of(place))
            }
            Type::Array(_) | Type::Dict(_) => {
                let table = self.table(ty);
                format!(
                    "{set} = {}_clone({}, &{table});",
                    list_class(ty),
                    address_of(place)
                )
            }
            Type::Weak(_) => format!("Weak_copy({place});"),
            Type::Struct(index) => {
                let item = &self.program.structs[index];
                if item.drop.is_some() && item.copy.is_none() {
                    return Some("Heap_clone();".to_string());
                }
                let clone = |writer: &mut Self, f: &mut Frame| writer.clone_code(ty, place, f);
                if let Some(line) = self.one_line(Kind::Clone(ty), place, clone) {
                    return Some(line);
                }
                format!("{}({}, nullptr);", self.clone_helper(ty), address_of(place))
            }
            _ => "Heap_clone();".to_string(),
        })
    }

    /// The code of a drop of the struct `value`: its `drop` runs when the
    /// value is there, then each list, text and heap inside it is dropped.
    /// The ones of an enum depend on its case.
    pub(super) fn drop_code(&mut self, ty: Type, value: &str, f: &mut Frame) {
        let Type::Struct(index) = ty else {
            return;
        };
        let program = self.program;
        let item = &program.structs[index];
        if let Some(drop) = item.drop {
            self.ask(drop);
            let live = self.live_name(index).to_string();
            let given = given_value(value);
            f.call(format!(
                "if ({}) {}({given});",
                member(value, &format!(".{live}")),
                self.functions[drop]
            ));
        }
        if item.cases.is_empty() {
            for (at, field) in item.fields.iter().enumerate() {
                if !self.counted(field.ty) {
                    continue;
                }
                let name = self.field_name(index, at).to_string();
                self.release(field.ty, &member(value, &format!(".{name}")), f);
            }
            return;
        }
        for (case_at, case) in item.cases.iter().enumerate() {
            if !case.data.iter().any(|data| self.counted(*data)) {
                continue;
            }
            f.open();
            for (data_at, data) in case.data.iter().enumerate() {
                if self.counted(*data) {
                    let path = self.case_value(ty, case_at, data_at);
                    self.release(*data, &member(value, &path), f);
                }
            }
            let inside = f.close();
            f.nest(vec![(
                format!("if ({})", self.is_case(ty, value, case_at)),
                inside,
            )]);
        }
    }

    /// The code that drops the copies of the function value at `at`, or
    /// with `up` copies them where they stand. A copy of a name that stays
    /// where it is is left.
    fn copies_code(&mut self, at: usize, up: bool, f: &mut Frame) {
        let copies_type = self.copies_type(at);
        let lent = self
            .helpers
            .closures
            .iter()
            .find(|(known, _, _)| *known == at)
            .map(|(_, lent, _)| lent.clone())
            .unwrap_or_default();
        f.line(format!("{copies_type} *copies = at;"));
        let function = self.function_at(at);
        let names: Vec<String> = function
            .captures
            .iter()
            .flatten()
            .map(|local| clean(function.names.get(*local).map_or("copy", String::as_str)))
            .collect();
        let captures: Vec<usize> = function.captures.iter().flatten().copied().collect();
        for ((local, name), lent) in captures
            .iter()
            .zip(&names)
            .zip(lent.iter().chain(repeat(&false)))
        {
            let ty = function.locals[*local];
            if *lent || !self.counted(ty) {
                continue;
            }
            let place = format!("copies->{name}");
            if up {
                let copy = self.cloned(ty, CExpr::fixed(place.clone()), f);
                f.line(format!("{place} = {};", copy.text));
            } else {
                self.release(ty, &place, f);
            }
        }
    }

    /// The declarations the code needs in front of it: the head of each
    /// function and helper, and the tables.
    /// Gives the line of the prototype of each function of `written`, and
    /// where the head of each function of the file stands whose code is in
    /// another unit.
    pub(super) fn write_declarations(
        &mut self,
        out: &mut Out,
    ) -> (Vec<(usize, usize)>, Vec<Region>) {
        out.gap();
        let linked: Vec<usize> = self.externs.borrow().iter().copied().collect();
        let across: Vec<usize> = self.called_across.borrow().iter().copied().collect();
        let mut heads = Vec::new();
        for at in linked.into_iter().chain(across) {
            if self.declared_elsewhere(at) {
                continue;
            }
            let head = format!("{};", self.prototype(at));
            if self.mine(at) {
                let line = self.function_at(at).pos.line;
                let first = out.at();
                out.marked(&head, line);
                heads.push(Region {
                    first: line,
                    last: line,
                    lines: first..out.at(),
                });
            } else {
                out.line(&head);
            }
        }
        let mut prototypes = Vec::with_capacity(self.written.len());
        for (at, _) in &self.written {
            if self.declared_elsewhere(*at) {
                continue;
            }
            prototypes.push((*at, out.at()));
            out.line(&format!("{};", self.prototype(*at)));
        }
        for (kind, name) in &self.helpers.asked {
            out.line(&format!("{};", self.helper_head(kind, name)));
        }
        let tables = self.helpers.tables.clone();
        for (key, value, name) in tables {
            out.gap();
            self.write_table(key, value, &name, out);
        }
        let closures = self.helpers.closures.clone();
        for (at, lent, name) in closures {
            out.gap();
            let copies = if self.has_copies(at) {
                format!("sizeof({}_copies)", self.functions[at])
            } else {
                "0".to_string()
            };
            let (drop, clone) = if self.owns_copies(at, &lent) {
                (
                    self.helpers
                        .named
                        .get(&Kind::CopiesDrop(at))
                        .cloned()
                        .unwrap_or_else(|| "nullptr".to_string()),
                    self.helpers
                        .named
                        .get(&Kind::CopiesClone(at))
                        .cloned()
                        .unwrap_or_else(|| "nullptr".to_string()),
                )
            } else {
                ("nullptr".to_string(), "nullptr".to_string())
            };
            out.line(&format!("static const math_function_type {name} = {{"));
            out.line(&format!("    .code = (void *){},", self.functions[at]));
            out.line(&format!("    .drop = {drop},"));
            out.line(&format!("    .size = {copies},"));
            out.line(&format!("    .clone = {clone},"));
            out.line("};");
        }
        (prototypes, heads)
    }

    /// A header the C includes declares the function at `at`.
    fn declared_elsewhere(&self, at: usize) -> bool {
        let name = &self.functions[at];
        self.std.declares(name) || self.own.declares(name)
    }

    /// The table of a list type, which the standard library reads. C gives
    /// the sizes, a dictionary keeps a key and its value in a slot struct.
    fn write_table(&mut self, key: Option<Type>, value: Type, name: &str, out: &mut Out) {
        let value_c = self.sized(value);
        let size = size_of(value_c.as_deref());
        let (key_size, value_at, slot) = match key {
            None => ("0".to_string(), "0".to_string(), size.clone()),
            Some(key) => match (self.sized(key), value_c) {
                (Some(key_c), Some(value_c)) => {
                    let slot = self.names.fresh(&format!("{name}_slot"));
                    out.line(&format!("typedef struct {slot} {{"));
                    out.line(&format!("    {};", declare(&key_c, "key")));
                    out.line(&format!("    {};", declare(&value_c, "value")));
                    out.line(&format!("}} {slot};"));
                    out.gap();
                    (
                        format!("sizeof({key_c})"),
                        format!("offsetof({slot}, value)"),
                        format!("sizeof({slot})"),
                    )
                }
                (key_c, None) => {
                    let key_size = size_of(key_c.as_deref());
                    (key_size.clone(), key_size.clone(), key_size)
                }
                (None, Some(_)) => ("0".to_string(), "0".to_string(), size.clone()),
            },
        };
        let clone = self.in_place_clone(value);
        let release = self.in_place_drop(value);
        out.line(&format!("static const math_type {name} = {{"));
        out.line(&format!("    .size = {size},"));
        out.line(&format!("    .key_size = {key_size},"));
        out.line(&format!("    .value_at = {value_at},"));
        out.line(&format!("    .slot = {slot},"));
        out.line(&format!("    .clone = {clone},"));
        out.line(&format!("    .release = {release},"));
        if let Some(inner) = self.inner_table(value) {
            out.line(&format!("    .inner = &{inner},"));
        }
        if let Some(key) = key {
            let key_clone = self.in_place_clone(key);
            let key_release = self.in_place_drop(key);
            let hash = self.hash_helper(key);
            let same = self.same_helper(key);
            out.line(&format!("    .key_clone = {key_clone},"));
            out.line(&format!("    .key_release = {key_release},"));
            out.line(&format!("    .key_hash = {hash},"));
            out.line(&format!("    .key_same = {same},"));
            if let Some(inner) = self.inner_table(key) {
                out.line(&format!("    .key_inner = &{inner},"));
            }
        }
        out.line("};");
    }

    /// The code of every helper.
    pub(super) fn write_helper_code(&self, out: &mut Out) {
        for nodes in &self.helpers.code {
            out.gap();
            out.nodes(nodes, 0);
        }
    }
}

/// The C of the bytes of a value of the C type, 0 for a type with no bytes.
fn size_of(c_type: Option<&str>) -> String {
    c_type.map_or_else(|| "0".to_string(), |c_type| format!("sizeof({c_type})"))
}

/// A value at a place for a call that takes it, `*value` for `(*value)`.
fn given_value(place: &str) -> String {
    place
        .strip_prefix("(*")
        .and_then(|inner| inner.strip_suffix(')'))
        .map_or_else(|| place.to_string(), |inner| format!("*{inner}"))
}

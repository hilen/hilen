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
    emit::{CExpr, Frame, Node, Out, declare, pointer},
    names::clean,
    texts::VIEW,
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
    /// A copy of a struct value that shares nothing with it.
    Clone(Type),
    /// Drops a struct value: runs its `drop`, then drops its fields.
    Drop(Type),
    /// Copies the value at an address where it stands, for the standard
    /// library.
    CloneInPlace(Type),
    /// Drops the value at an address, for the standard library.
    DropInPlace(Type),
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

    pub(super) fn clone_helper(&mut self, ty: Type) -> String {
        let base = format!("clone_{}", self.tag(ty));
        self.helper(Kind::Clone(ty), &base)
    }

    pub(super) fn drop_helper(&mut self, ty: Type) -> String {
        let base = format!("drop_{}", self.tag(ty));
        self.helper(Kind::Drop(ty), &base)
    }

    /// The helper that drops a value of the type where it stands, or nullptr
    /// when the value holds nothing to drop.
    pub(super) fn in_place_drop(&mut self, ty: Type) -> String {
        if !self.counted(ty) {
            return "nullptr".to_string();
        }
        let base = format!("drop_in_place_{}", self.tag(ty));
        self.helper(Kind::DropInPlace(ty), &base)
    }

    fn in_place_clone(&mut self, ty: Type) -> String {
        if !self.counted(ty) {
            return "nullptr".to_string();
        }
        let base = format!("clone_in_place_{}", self.tag(ty));
        self.helper(Kind::CloneInPlace(ty), &base)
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
        self.c_type(value);
        self.in_place_clone(value);
        self.in_place_drop(value);
        if let Some(key) = key {
            self.c_type(key);
            self.in_place_clone(key);
            self.in_place_drop(key);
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
            Kind::Clone(ty) => {
                let c_type = self.c_type(*ty);
                format!(
                    "static {}",
                    declare(&c_type, &format!("{name}({})", declare(&c_type, "value")))
                )
            }
            Kind::Drop(ty) | Kind::Write(ty) => {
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
            Kind::CloneInPlace(_)
            | Kind::DropInPlace(_)
            | Kind::CopiesDrop(_)
            | Kind::CopiesClone(_) => {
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
            Kind::Clone(ty) => self.clone_code(*ty, &mut f),
            Kind::Drop(ty) => self.drop_code(*ty, &mut f),
            Kind::CloneInPlace(ty) => {
                let c_type = self.c_type(*ty);
                let place = pointer(&c_type);
                f.line(format!("{} = at;", declare(&place, "value")));
                let copy = self.cloned(*ty, CExpr::fixed("*value"), &mut f);
                f.line(format!("*value = {};", copy.text));
            }
            Kind::DropInPlace(ty) => {
                let c_type = self.c_type(*ty);
                let line = self.release_line(*ty, &format!("*({})at", pointer(&c_type)));
                f.call(line);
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

    /// The code of a copy of a struct value: each list, text and function
    /// value in it is copied, then its `clone` runs on the copy.
    fn clone_code(&mut self, ty: Type, f: &mut Frame) {
        let Type::Struct(index) = ty else {
            return;
        };
        let program = self.program;
        let item = &program.structs[index];
        let c_type = self.c_type(ty);
        f.line(format!("{} = value;", declare(&c_type, "copy")));
        if item.cases.is_empty() {
            for (at, field) in item.fields.iter().enumerate() {
                if !self.counted(field.ty) {
                    continue;
                }
                let name = self.field_name(index, at).to_string();
                let copy = self.cloned(field.ty, CExpr::fixed(format!("value.{name}")), f);
                f.line(format!("copy.{name} = {};", copy.text));
            }
        } else {
            for (case_at, case) in item.cases.iter().enumerate() {
                if !case.data.iter().any(|data| self.counted(*data)) {
                    continue;
                }
                f.open();
                for (data_at, data) in case.data.iter().enumerate() {
                    if !self.counted(*data) {
                        continue;
                    }
                    let path = self.case_value(ty, case_at, data_at);
                    let copy = self.cloned(*data, CExpr::fixed(format!("value{path}")), f);
                    f.line(format!("copy{path} = {};", copy.text));
                }
                let inside = f.close();
                f.nest(vec![(
                    format!("if ({})", self.is_case(ty, "value", case_at)),
                    inside,
                )]);
            }
        }
        if let Some(own) = item.copy {
            self.ask(own);
            f.call(format!("{}(copy);", self.functions[own]));
        }
        f.line("return copy;");
    }

    /// The code of a drop of a struct value: its `drop` runs when the value
    /// is there, then each list, text and heap inside it is dropped. The
    /// ones of an enum depend on its case.
    fn drop_code(&mut self, ty: Type, f: &mut Frame) {
        let Type::Struct(index) = ty else {
            return;
        };
        let program = self.program;
        let item = &program.structs[index];
        if let Some(drop) = item.drop {
            self.ask(drop);
            let live = self.live_name(index).to_string();
            f.call(format!(
                "if (value.{live}) {}(value);",
                self.functions[drop]
            ));
        }
        if item.cases.is_empty() {
            for (at, field) in item.fields.iter().enumerate() {
                if !self.counted(field.ty) {
                    continue;
                }
                let name = self.field_name(index, at).to_string();
                self.release(field.ty, &format!("value.{name}"), f);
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
                    self.release(*data, &format!("value{path}"), f);
                }
            }
            let inside = f.close();
            f.nest(vec![(
                format!("if ({})", self.is_case(ty, "value", case_at)),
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

    /// The declarations the code needs in front of it: the C functions it
    /// calls, the head of each function and helper, and the tables.
    /// Gives the line of the prototype of each function of `written`, and
    /// where the head of each function of the file stands whose code is in
    /// another unit.
    pub(super) fn write_declarations(
        &mut self,
        out: &mut Out,
    ) -> (Vec<(usize, usize)>, Vec<Region>) {
        out.gap();
        if *self.power.borrow() {
            out.line("double pow(double, double);");
        }
        let foreign: Vec<usize> = self.foreign.borrow().iter().copied().collect();
        for at in foreign {
            if let Some(head) = self.foreign_head(at) {
                out.line(&head);
            }
        }
        let frees: Vec<String> = self.frees.borrow().iter().cloned().collect();
        for free in frees {
            out.line(&format!("void {free}(void *);"));
        }
        let linked: Vec<usize> = self.externs.borrow().iter().copied().collect();
        let across: Vec<usize> = self.called_across.borrow().iter().copied().collect();
        let mut heads = Vec::new();
        for at in linked.into_iter().chain(across) {
            if self.std.declares(&self.functions[at]) {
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
            if self.std.declares(&self.functions[*at]) {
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
        if let Some(key) = key {
            let key_clone = self.in_place_clone(key);
            let key_release = self.in_place_drop(key);
            let hash = self.hash_helper(key);
            let same = self.same_helper(key);
            out.line(&format!("    .key_clone = {key_clone},"));
            out.line(&format!("    .key_release = {key_release},"));
            out.line(&format!("    .key_hash = {hash},"));
            out.line(&format!("    .key_same = {same},"));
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

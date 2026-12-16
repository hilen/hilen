//! The C functions and tables the code needs besides the functions of the
//! program: the copy and the drop of a struct, the functions the standard
//! library calls on 1 element of a list, the table of each list type, the hash
//! and the compare of a key, the orders `sorted` and `sorted_by` ask for, the
//! writing of a value, and the table of each function value.

mod order;

use std::{
    collections::{BTreeSet, HashMap, HashSet},
    iter::repeat,
};

use super::{
    Region, Writer,
    emit::{CExpr, Frame, Node, Out, address_of, declare, member, pointer},
    names::clean,
    types::{PARENT, list_class},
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
    DropAt(Type),
    Hash(Type),
    Same(Type),
    /// Gives 2 elements to a function value and says if the first goes in
    /// front, for `sorted_by`.
    Less(Type, usize),
    /// Says if the first of 2 elements is less than the second, for
    /// `sorted`.
    Order(Type),
    /// Writes the value at an address the way `print` writes it inside
    /// another value. The table of a list of it names it too.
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
    pub(super) tables: Vec<(Option<Type>, Type, String)>,
    /// The tables of the list types the program writes, which name the
    /// functions that write their elements.
    pub(super) writes: HashSet<String>,
    /// The table of each function value: its function, the copies that are
    /// lent, and its name.
    closures: Vec<(usize, Vec<bool>, String)>,
    /// The function values whose copies have a struct of C.
    copies: BTreeSet<usize>,
    /// The helpers whose code `one_line` writes now. A value that holds a
    /// value of its own type reaches its own helper again, which ends there.
    trying: Vec<Kind>,
    /// The helpers whose code is more than 1 line.
    apart: HashSet<Kind>,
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
        let known = match kind {
            // A table names the writer of an element, also one of 1 line.
            Kind::Write(_) => self.helpers.apart.contains(&kind),
            _ => self.helpers.named.contains_key(&kind),
        };
        if known || self.helpers.trying.contains(&kind) {
            return None;
        }
        self.helpers.trying.push(kind.clone());
        let mut scratch = Frame::new(self.names.clone(), usize::MAX);
        code(self, &mut scratch);
        self.helpers.trying.pop();
        let lines = scratch.done();
        let [Node::Line { text, .. }] = lines.as_slice() else {
            self.helpers.apart.insert(kind);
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

    pub(super) fn drop_callback(&mut self, ty: Type) -> String {
        let drop = self.drop_helper(ty);
        self.helper(Kind::DropAt(ty), &format!("{drop}_at"))
    }

    pub(super) fn same_helper(&mut self, ty: Type) -> String {
        if ty == Type::Text {
            return "Text_same_at".to_string();
        }
        let base = format!("same_{}", self.tag(ty));
        self.helper(Kind::Same(ty), &base)
    }

    pub(super) fn hash_helper(&mut self, ty: Type) -> String {
        if ty == Type::Text {
            return "Text_hash_at".to_string();
        }
        let base = format!("hash_{}", self.tag(ty));
        self.helper(Kind::Hash(ty), &base)
    }

    pub(super) fn less_helper(&mut self, ty: Type, at: usize) -> String {
        let base = format!("less_{}", self.tag(ty));
        self.helper(Kind::Less(ty, at), &base)
    }

    pub(super) fn operator_call(
        &mut self,
        ty: Type,
        pick: impl Fn(&typed::Struct) -> Option<usize>,
        place: &str,
        other: Option<&str>,
    ) -> Option<String> {
        let Type::Struct(index) = ty else {
            return None;
        };
        let function = pick(&self.program.structs[index])?;
        self.ask(function);
        let receiver = self.place_receiver(function, place);
        let name = &self.functions[function];
        Some(match other {
            Some(right) => format!("{name}({receiver}, {right})"),
            None => format!("{name}({receiver})"),
        })
    }

    fn place_receiver(&self, at: usize, place: &str) -> String {
        if self.function_at(at).struct_method {
            address_of(place)
        } else {
            given_value(place)
        }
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
        self.helpers.copies.insert(at);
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
            // A function value or a handle is written as its type.
            Kind::Write(ty) if !reads_to_write(*ty) => {
                format!("static void {name}(void *, const math_type *)")
            }
            Kind::Write(_) => format!("static void {name}(void *ptr, const math_type *)"),
            Kind::Fields(index) => {
                format!(
                    "static void {name}({})",
                    declare(&self.c_type(Type::Struct(*index)), "value")
                )
            }
            Kind::Drop(ty) => {
                let receiver = declare(&pointer(&self.c_type(*ty)), "self");
                format!("static void {name}({receiver})")
            }
            Kind::Clone(_) | Kind::DropAt(_) => {
                format!("static void {name}(void *ptr, const math_type *)")
            }
            Kind::CopiesDrop(_) | Kind::CopiesClone(_) => {
                format!("static void {name}(void *ptr)")
            }
            Kind::Hash(_) => format!("static uint64_t {name}(const void *ptr)"),
            Kind::Same(_) | Kind::Order(_) => {
                format!("static bool {name}(const void *first, const void *second)")
            }
            Kind::Less(..) => {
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
            "value", "ptr", "first", "second", "function", "copy", "copies", "one", "other",
            "hash", "same", "self",
        ] {
            f.names.keep(taken);
        }
        match kind {
            Kind::Clone(ty) => {
                let place = pointer(&self.c_type(*ty));
                f.line(format!("{} = ptr;", declare(&place, "value")));
                self.clone_code(*ty, "(*value)", &mut f);
            }
            Kind::Drop(ty) => self.drop_code(*ty, "(*self)", &mut f),
            Kind::DropAt(ty) => {
                let drop = self.drop_helper(*ty);
                f.call(format!("{drop}(ptr);"));
            }
            Kind::Hash(ty) => {
                let c_type = self.c_type(*ty);
                let place = pointer(&c_type);
                f.line(format!("{} = ({place})ptr;", declare(&place, "value")));
                if let Some(call) = self.operator_call(*ty, |item| item.hash, "(*value)", None) {
                    f.line(format!("return {call};"));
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
                if let Some(call) =
                    self.operator_call(*ty, |item| item.same, "(*one)", Some("*other"))
                {
                    f.line(format!("return {call};"));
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
            Kind::Less(ty, at) => {
                let c_type = self.c_type(*ty);
                let place = pointer(&c_type);
                let read = if *ty == Type::Text { ".view" } else { "" };
                let callback = self.c_type(Type::Function(*at));
                let block = format!("(*({callback} *)function)");
                let args = ["first", "second"].map(|arg| format!("(*({place}){arg}){read}"));
                let call = self.held_call(&block, *at, &args);
                f.line(format!("return {call};"));
            }
            Kind::Order(ty) => {
                let place = pointer(&self.c_type(*ty));
                let one = format!("(*({place})first)");
                let other = format!("(*({place})second)");
                let less = if *ty == Type::Text {
                    format!("Text_lt({one}.view, {other}.view)")
                } else if let Some(call) =
                    self.operator_call(*ty, |item| item.less, &one, Some(&other))
                {
                    call
                } else {
                    self.number_holds(Comparison::Less, (&one, *ty), (&other, *ty))
                };
                f.line(format!("return {less};"));
            }
            Kind::Write(ty) => {
                if reads_to_write(*ty) {
                    let place = pointer(&self.c_type(*ty));
                    f.line(format!("{} = ptr;", declare(&place, "value")));
                }
                self.write_code(*ty, "(*value)", &mut f);
            }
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
            let receiver = self.place_receiver(own, place);
            f.call(format!("{}({receiver});", self.functions[own]));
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
                format!("{set} = math_closure_clone({});", address_of(place))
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
    fn drop_code(&mut self, ty: Type, value: &str, f: &mut Frame) {
        let Type::Struct(index) = ty else {
            return;
        };
        let program = self.program;
        let item = &program.structs[index];
        if item.live
            && let Some(drop) = item.drop
        {
            self.ask(drop);
            let live = self.live_name(index).to_string();
            let given = self.place_receiver(drop, value);
            f.call(format!(
                "if ({}) {}({given});",
                member(value, &format!(".{live}")),
                self.functions[drop]
            ));
        }
        if item.cases.is_empty() {
            if let Some(parent) = item.parent {
                self.release(
                    Type::Struct(parent),
                    &member(value, &format!(".{PARENT}")),
                    f,
                );
            }
            for (at, field) in item.fields.iter().enumerate().skip(self.inherited(index)) {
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
        f.line(format!("{copies_type} *copies = ptr;"));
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

    pub(super) fn write_declarations(
        &mut self,
        out: &mut Out,
        declared: &HashSet<usize>,
    ) -> (Vec<(usize, usize)>, Vec<Region>) {
        out.gap();
        let linked: Vec<usize> = self.externs.borrow().iter().copied().collect();
        let across: Vec<usize> = self.called_across.borrow().iter().copied().collect();
        let mut heads = Vec::new();
        for at in linked.into_iter().chain(across) {
            if declared.contains(&at) || self.declared_elsewhere(at) {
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
            if declared.contains(at) || self.declared_elsewhere(*at) {
                continue;
            }
            prototypes.push((*at, out.at()));
            out.line(&format!("{};", self.prototype(*at)));
        }
        (prototypes, heads)
    }

    fn closure_tables(&self) -> Vec<(String, Out)> {
        let mut tables = Vec::new();
        for (at, lent, name) in self.helpers.closures.clone() {
            let mut out = Out::default();
            let copies = format!("sizeof({}_copies)", self.functions[at]);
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
            out.line(&format!("static const math_closure_type {name} = {{"));
            out.line(&format!(
                "    .code = (void (*)(void)){},",
                self.functions[at]
            ));
            out.line(&format!("    .drop = {drop},"));
            out.line(&format!("    .size = {copies},"));
            out.line(&format!("    .clone = {clone},"));
            out.line("};");
            tables.push((name, out));
        }
        tables
    }

    /// A header the C includes declares the function at `at`.
    fn declared_elsewhere(&self, at: usize) -> bool {
        let name = &self.functions[at];
        self.std.declares(name) || self.own.declares(name)
    }
}

/// A value at a place for a call that takes it, `*value` for `(*value)`.
fn given_value(place: &str) -> String {
    place
        .strip_prefix("(*")
        .and_then(|inner| inner.strip_suffix(')'))
        .map_or_else(|| place.to_string(), |inner| format!("*{inner}"))
}

/// The text `print` writes for a value of the type depends on the value.
fn reads_to_write(ty: Type) -> bool {
    !matches!(
        ty,
        Type::Function(_)
            | Type::Handle(_)
            | Type::Unit
            | Type::Unknown
            | Type::Open(_)
            | Type::Meta(_)
            | Type::Args(_)
    )
}

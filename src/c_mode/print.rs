//! `print`: a value as text, in the form the source has for it, like
//! `Point { x: 3 y: 4 }` or `Rect(3 4)`. A text alone is written as it is,
//! and a text inside another value in quotes. A value that is no number
//! and no text is written by a function of its type, which writes the
//! same bytes the machine code writes.

use super::{
    Writer,
    emit::{Frame, pointer},
    value::Way,
};
use crate::typed::Type;

impl Writer<'_> {
    /// Prints a value and ends the line.
    pub(super) fn print(&mut self, ty: Type, value: &str, f: &mut Frame) {
        if ty == Type::Real {
            f.call(format!("math_rt_print_real({value});"));
            return;
        }
        self.write_alone(ty, value, f);
        self.write_text("\n", f);
    }

    /// Writes a value that stands alone: a text as it is, any other value
    /// the way `print` writes it.
    pub(super) fn write_alone(&mut self, ty: Type, value: &str, f: &mut Frame) {
        if ty == Type::Text {
            f.call(format!("math_rt_write_string({value});"));
            return;
        }
        self.write_inside(ty, value, f);
    }

    /// Writes a value the way `print` writes it inside another value: a
    /// text in quotes.
    pub(super) fn write_inside(&mut self, ty: Type, value: &str, f: &mut Frame) {
        let program = self.program;
        match ty {
            Type::Unit | Type::Unknown | Type::Open(_) | Type::Meta(_) | Type::Args(_) => {}
            Type::Real => f.call(format!("math_rt_write_real({value});")),
            Type::Float32 => f.call(format!("math_rt_write_single((double){value});")),
            Type::Whole(whole) => {
                let (low, high) = if whole.wide() {
                    (
                        format!("(uint64_t){value}"),
                        format!("(uint64_t)({value} >> 64)"),
                    )
                } else if whole.signed && whole.bits == 64 {
                    // A number of fewer bits has its sign as its high half.
                    (
                        format!("(uint64_t){value}"),
                        format!("(uint64_t)((int64_t){value} >> 63)"),
                    )
                } else if whole.signed {
                    (
                        format!("(uint64_t)(int64_t){value}"),
                        format!("(uint64_t)((int64_t){value} >> 63)"),
                    )
                } else {
                    (format!("(uint64_t){value}"), "0".to_string())
                };
                f.call(format!(
                    "math_rt_write_whole({low}, {high}, {});",
                    i64::from(whole.signed)
                ));
            }
            Type::Bool => f.call(format!(
                "math_rt_write_text({value} != 0 ? \"true\" : \"false\");"
            )),
            Type::Text => f.call(format!("math_rt_write_quoted({value});")),
            // A function and a handle have no form a program could write
            // again, so the type stands for them.
            Type::Function(_) | Type::Handle(_) => {
                let written = program.written(ty);
                self.write_text(&written, f);
            }
            // A `Weak` is never followed, so 2 values that point to each
            // other are written once. It tells only if its value is there.
            Type::Weak(_) => {
                let written = program.written(ty);
                f.call(format!(
                    "math_rt_write_text(math_rt_weak_alive({value}) != 0 ? {} : {});",
                    super::places::c_string(&written),
                    super::places::c_string(&format!("{written} empty"))
                ));
            }
            Type::Struct(index) if program.structs[index].text.is_some() => {
                self.write_by_method(index, value, f);
            }
            Type::Array(_) | Type::Dict(_) | Type::Heap(_) | Type::Struct(_) => {
                let helper = self.write_helper(ty);
                f.call(format!("{helper}({value});"));
            }
        }
    }

    /// Writes a struct with its method `text`. The text is written as it
    /// is, also inside another value, and freed then. While the method
    /// runs, its writes go where they go outside a text that is made.
    fn write_by_method(&mut self, index: usize, value: &str, f: &mut Frame) {
        let Some(function) = self.program.structs[index].text else {
            return;
        };
        self.ask(function);
        f.call("math_rt_pause();");
        let made = f.temp(
            "math_rt_text *",
            "made",
            &format!("{}({value})", self.functions[function]),
            true,
        );
        f.call("math_rt_resume();");
        f.call(format!("math_rt_write_string({});", made.text));
        self.release(Type::Text, &made.text, f);
    }

    /// The body of the helper that writes a value of the type `ty`, named
    /// `value`.
    pub(super) fn write_code(&mut self, ty: Type, value: &str, f: &mut Frame) {
        let program = self.program;
        match ty {
            Type::Array(at) => {
                let element = program.arrays[at];
                self.write_text("[", f);
                let count = f
                    .temp(
                        "int64_t",
                        "count",
                        &format!("math_rt_count({value})"),
                        false,
                    )
                    .text;
                let index = f.names.local("index");
                let element_type = self.c_type(element);
                f.open();
                f.call(format!("if ({index} > 0) math_rt_write_text(\" \");"));
                let item = format!("(({}){value}->data)[{index}]", pointer(&element_type));
                self.write_inside(element, &item, f);
                let inside = f.close();
                f.nest(vec![(
                    format!("for (int64_t {index} = 0; {index} < {count}; {index}++)"),
                    inside,
                )]);
                self.write_text("]", f);
            }
            Type::Dict(at) => {
                let (key, held) = program.dicts[at];
                self.write_text("[", f);
                let table = self.table(ty);
                let keys = f
                    .temp(
                        "math_rt_list *",
                        "keys",
                        &format!("math_rt_dict_keys({value}, &{table})"),
                        true,
                    )
                    .text;
                let count = f
                    .temp("int64_t", "count", &format!("math_rt_count({keys})"), false)
                    .text;
                f.call(format!("if ({count} == 0) math_rt_write_text(\":\");"));
                let index = f.names.local("index");
                let key_type = pointer(&self.c_type(key));
                let value_type = pointer(&self.c_type(held));
                f.open();
                f.call(format!("if ({index} > 0) math_rt_write_text(\" \");"));
                let place = f
                    .temp(
                        &key_type,
                        "key",
                        &format!("&(({key_type}){keys}->data)[{index}]"),
                        false,
                    )
                    .text;
                self.write_inside(key, &format!("(*{place})"), f);
                self.write_text(": ", f);
                let found = f
                    .temp(
                        &value_type,
                        "found",
                        &format!("math_rt_dict_at({value}, {place}, &{table})"),
                        false,
                    )
                    .text;
                self.write_inside(held, &format!("(*{found})"), f);
                let inside = f.close();
                f.nest(vec![(
                    format!("for (int64_t {index} = 0; {index} < {count}; {index}++)"),
                    inside,
                )]);
                let keys_table = self.table_of(None, key);
                f.call(format!("math_rt_release({keys}, &{keys_table});"));
                self.write_text("]", f);
            }
            Type::Heap(at) => {
                let inner = program.heaps[at];
                let address = self.block_value(value, Way::Owner, false, inner, f);
                let label = program.written(ty);
                let read = format!("(*{address})");
                match inner {
                    Type::Struct(index)
                        if program.structs[index].text.is_none()
                            && program.structs[index].cases.is_empty() =>
                    {
                        self.write_text(&label, f);
                        let fields = self.fields_helper(index);
                        f.call(format!("{fields}({read});"));
                    }
                    _ => {
                        self.write_text(&format!("{label} {{ "), f);
                        self.write_inside(inner, &read, f);
                        self.write_text(" }", f);
                    }
                }
            }
            Type::Struct(index) if program.structs[index].cases.is_empty() => {
                let name = program.structs[index].name.clone();
                self.write_text(&name, f);
                self.fields_code(index, value, f);
            }
            Type::Struct(index) => self.case_code(index, value, f),
            _ => self.write_inside(ty, value, f),
        }
    }

    /// Writes the fields of a struct in braces, like ` { x: 3 y: 4 }`.
    pub(super) fn fields_code(&mut self, index: usize, value: &str, f: &mut Frame) {
        let program = self.program;
        let item = &program.structs[index];
        if item.fields.is_empty() {
            self.write_text(" {}", f);
            return;
        }
        for (at, field) in item.fields.iter().enumerate() {
            let before = if at == 0 { " { " } else { " " };
            self.write_text(&format!("{before}{}: ", field.name), f);
            let name = self.field_name(index, at).to_string();
            self.write_inside(field.ty, &format!("{value}.{name}"), f);
        }
        self.write_text(" }", f);
    }

    /// Writes the value of an enum: its case, and its values in `()`. The
    /// last case is the one left when no case before it was.
    fn case_code(&mut self, index: usize, value: &str, f: &mut Frame) {
        let ty = Type::Struct(index);
        let cases: Vec<(String, Vec<Type>)> = self.program.structs[index]
            .cases
            .iter()
            .map(|case| (case.name.clone(), case.data.clone()))
            .collect();
        let mut arms = Vec::new();
        for (at, (name, data_types)) in cases.iter().enumerate() {
            f.open();
            let mut piece = name.clone();
            if data_types.is_empty() {
                self.write_text(&piece, f);
            } else {
                piece.push('(');
                self.write_text(&piece, f);
                for (place, data) in data_types.iter().enumerate() {
                    if place > 0 {
                        self.write_text(" ", f);
                    }
                    let path = self.case_value(ty, at, place);
                    self.write_inside(*data, &format!("{value}{path}"), f);
                }
                self.write_text(")", f);
            }
            let inside = f.close();
            let head = if at + 1 == cases.len() {
                if at == 0 {
                    String::new()
                } else {
                    "else".to_string()
                }
            } else {
                let head = if at == 0 { "if" } else { "else if" };
                format!("{head} ({})", self.is_case(ty, value, at))
            };
            arms.push((head, inside));
        }
        if arms.len() == 1 {
            if let Some((_, lines)) = arms.pop() {
                f.extend(lines);
            }
            return;
        }
        f.nest(arms);
    }
}

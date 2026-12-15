//! `print`: a value as text, in the form the source has for it, like
//! `Point { x: 3 y: 4 }` or `Rect(3 4)`. A text alone is written as it is,
//! and a text inside another value in quotes. A value that is no number
//! and no text is written by a function of its type, which writes the
//! same bytes the machine code writes.

use std::mem::take;

use super::{
    Writer,
    emit::{Frame, member, pointer},
    helpers::Kind,
    places::c_string,
    texts::view_of,
    types::whole_type,
    value::{Way, wrapped},
};
use crate::{number::Whole, typed::Type};

/// Letters and values that 1 call of `math_printf` writes. Each value has
/// a code in the format, which says the C type the call reads for it.
#[derive(Default)]
pub(super) struct Line {
    format: String,
    values: Vec<(char, String)>,
}

impl Line {
    pub(super) fn letters(&mut self, letters: &str) {
        self.format.push_str(&letters.replace('%', "%%"));
    }

    fn value(&mut self, code: char, value: String) {
        self.format.push('%');
        self.format.push(code);
        self.values.push((code, value));
    }

    /// The call of the C function `function` with the format and the values.
    pub(super) fn call(&self, function: &str) -> String {
        let mut call = format!("{function}({}", c_string(&self.format));
        for (_, value) in &self.values {
            call.push_str(", ");
            call.push_str(value);
        }
        call.push(')');
        call
    }

    /// Writes what the line holds, and it starts again empty. A line of only
    /// letters, or of 1 value with no letters, needs no format.
    pub(super) fn flush(&mut self, f: &mut Frame) {
        let line = take(self);
        if line.format.is_empty() {
            return;
        }
        let alone = match line.values.as_slice() {
            [(code, value)] if line.format.len() == 2 => alone(*code).map(|name| (name, value)),
            _ => None,
        };
        let text = if line.values.is_empty() {
            let letters = line.format.replace("%%", "%");
            format!("math_print_c({});", c_string(&letters))
        } else if let Some((name, value)) = alone {
            format!("{name}({value});")
        } else {
            format!("{};", line.call("math_printf"))
        };
        f.call(text);
    }
}

/// Ends the block of a helper that writes. When it writes more than once,
/// `math_print_hold` keeps the bytes until `math_print_release`, which
/// gives them to the stream at once.
fn held(f: &mut Frame) {
    let lines = f.close();
    if lines.len() > 1 {
        f.call("math_print_hold();");
        f.extend(lines);
        f.call("math_print_release();");
    } else {
        f.extend(lines);
    }
}

/// The C function that writes 1 value of the code `code`.
fn alone(code: char) -> Option<&'static str> {
    Some(match code {
        't' => "math_print_text",
        'q' => "math_print_quoted",
        's' => "math_print_c",
        'd' => "math_print_int64",
        'u' => "math_print_uint64",
        'f' => "math_print_double",
        'F' => "math_print_float",
        'b' => "math_print_bool",
        _ => return None,
    })
}

/// A whole number of at most 64 bits as the `int64_t` or `uint64_t` that
/// `math_printf` reads. C computes a smaller number, and a written number,
/// as an `int`.
fn as_64(whole: Whole, value: &str) -> String {
    if whole.bits == 64 && !is_written(value) {
        return value.to_string();
    }
    let wide = Whole {
        bits: 64,
        signed: whole.signed,
    };
    let plain = value
        .bytes()
        .all(|byte| byte.is_ascii_alphanumeric() || byte == b'_' || byte == b'.');
    let value = if plain {
        value.to_string()
    } else {
        wrapped(value)
    };
    format!("({}){value}", whole_type(wide))
}

/// The C text is a whole number written out, like `5`, `(-5)` or `7u`.
fn is_written(value: &str) -> bool {
    let digits = value
        .trim_start_matches(['(', '-'])
        .trim_end_matches([')', 'u']);
    !digits.is_empty() && digits.bytes().all(|byte| byte.is_ascii_digit())
}

impl Writer<'_> {
    /// Prints a value and ends the line.
    pub(super) fn print(&mut self, ty: Type, value: &str, f: &mut Frame) {
        match ty {
            Type::Real => {
                f.call(format!("math_print_double_line({value});"));
                return;
            }
            Type::Whole(whole) if !whole.wide() => {
                let sign = if whole.signed { "int64" } else { "uint64" };
                f.call(format!("math_print_{sign}_line({value});"));
                return;
            }
            Type::Bool => {
                f.call(format!("math_print_bool_line({value});"));
                return;
            }
            _ => {}
        }
        let mut line = Line::default();
        self.write_alone(ty, value, &mut line, f);
        line.letters("\n");
        line.flush(f);
    }

    /// Writes a value that stands alone: a text as it is, any other value
    /// the way `print` writes it.
    pub(super) fn write_alone(&mut self, ty: Type, value: &str, line: &mut Line, f: &mut Frame) {
        if ty == Type::Text {
            line.value('t', view_of(value, f));
            return;
        }
        self.write_inside(ty, value, line, f);
    }

    /// Writes a value the way `print` writes it inside another value: a
    /// text in quotes.
    pub(super) fn write_inside(&mut self, ty: Type, value: &str, line: &mut Line, f: &mut Frame) {
        let program = self.program;
        match ty {
            Type::Unit | Type::Unknown | Type::Open(_) | Type::Meta(_) | Type::Args(_) => {}
            Type::Real => line.value('f', value.to_string()),
            Type::Float32 => line.value('F', value.to_string()),
            Type::Whole(whole) if whole.wide() => {
                line.value(if whole.signed { 'D' } else { 'U' }, value.to_string());
            }
            Type::Whole(whole) => {
                line.value(if whole.signed { 'd' } else { 'u' }, as_64(whole, value));
            }
            Type::Bool => line.value('b', value.to_string()),
            Type::Text => line.value('q', view_of(value, f)),
            // A function and a handle have no form a program could write
            // again, so the type stands for them.
            Type::Function(_) | Type::Handle(_) => line.letters(&program.written(ty)),
            // A `Weak` is never followed, so 2 values that point to each
            // other are written once. It tells only if its value is there.
            Type::Weak(_) => {
                let written = program.written(ty);
                line.value(
                    's',
                    format!(
                        "Weak_alive({value}) != 0 ? {} : {}",
                        c_string(&written),
                        c_string(&format!("{written} empty"))
                    ),
                );
            }
            Type::Struct(index) if program.structs[index].text.is_some() => {
                self.write_by_method(index, value, line, f);
            }
            Type::Array(_) | Type::Dict(_) | Type::Heap(_) | Type::Struct(_) => {
                line.flush(f);
                let write = |writer: &mut Self, f: &mut Frame| writer.write_code(ty, value, f);
                let call = match self.one_line(Kind::Write(ty), value, write) {
                    Some(written) => written,
                    None => format!("{}({value});", self.write_helper(ty)),
                };
                f.call(call);
            }
        }
    }

    /// A value of the type `ty` runs a method `text` when it is written,
    /// its own or one of a value inside it.
    pub(super) fn runs_text_method(&self, ty: Type) -> bool {
        self.reaches_text_method(ty, &mut Vec::new())
    }

    fn reaches_text_method(&self, ty: Type, seen: &mut Vec<Type>) -> bool {
        if seen.contains(&ty) {
            return false;
        }
        seen.push(ty);
        let program = self.program;
        match ty {
            Type::Array(at) => self.reaches_text_method(program.arrays[at], seen),
            Type::Dict(at) => {
                let (key, held) = program.dicts[at];
                self.reaches_text_method(key, seen) || self.reaches_text_method(held, seen)
            }
            Type::Heap(at) => self.reaches_text_method(program.heaps[at], seen),
            Type::Struct(index) => {
                let item = &program.structs[index];
                item.text.is_some()
                    || item
                        .fields
                        .iter()
                        .any(|field| self.reaches_text_method(field.ty, seen))
                    || item
                        .cases
                        .iter()
                        .flat_map(|case| &case.data)
                        .any(|data| self.reaches_text_method(*data, seen))
            }
            _ => false,
        }
    }

    /// Writes a struct with its method `text`. The text is written as it
    /// is, also inside another value, and freed then. While the method
    /// runs, its writes go where they go outside a text that is made.
    fn write_by_method(&mut self, index: usize, value: &str, line: &mut Line, f: &mut Frame) {
        let Some(function) = self.program.structs[index].text else {
            return;
        };
        self.ask(function);
        line.flush(f);
        f.call("math_print_pause();");
        let made = f.temp(
            "Text",
            "made",
            &format!("{}({value})", self.functions[function]),
            true,
        );
        f.call("math_print_resume();");
        line.value('t', format!("{}.view", made.text));
        line.flush(f);
        self.release(Type::Text, &made.text, f);
    }

    /// The body of the helper that writes a value of the type `ty`, named
    /// `value`.
    pub(super) fn write_code(&mut self, ty: Type, value: &str, f: &mut Frame) {
        f.open();
        let mut line = Line::default();
        self.write_body(ty, value, &mut line, f);
        line.flush(f);
        held(f);
    }

    fn write_body(&mut self, ty: Type, value: &str, line: &mut Line, f: &mut Frame) {
        let program = self.program;
        match ty {
            Type::Array(at) => {
                let element = program.arrays[at];
                line.letters("[");
                line.flush(f);
                let count = f
                    .temp("int64_t", "count", &member(value, ".count"), false)
                    .text;
                let index = f.names.local("index");
                let element_type = self.c_type(element);
                f.open();
                f.call(format!("if ({index} > 0) math_print_c(\" \");"));
                let item = format!("(({}){value}.data)[{index}]", pointer(&element_type));
                let mut inner = Line::default();
                self.write_inside(element, &item, &mut inner, f);
                inner.flush(f);
                let inside = f.close();
                f.nest(vec![(
                    format!("for (int64_t {index} = 0; {index} < {count}; {index}++)"),
                    inside,
                )]);
                line.letters("]");
            }
            Type::Dict(at) => {
                let (key, held) = program.dicts[at];
                line.letters("[");
                line.flush(f);
                let table = self.table(ty);
                let keys = f
                    .temp(
                        "Array",
                        "keys",
                        &format!("Dictionary_keys(&{value}, &{table})"),
                        true,
                    )
                    .text;
                let count = f
                    .temp("int64_t", "count", &member(&keys, ".count"), false)
                    .text;
                f.call(format!("if ({count} == 0) math_print_c(\":\");"));
                let index = f.names.local("index");
                let key_type = pointer(&self.c_type(key));
                let value_type = pointer(&self.c_type(held));
                f.open();
                f.call(format!("if ({index} > 0) math_print_c(\" \");"));
                let place = f
                    .temp(
                        &key_type,
                        "key",
                        &format!("&(({key_type}){keys}.data)[{index}]"),
                        false,
                    )
                    .text;
                let found = f
                    .temp(
                        &value_type,
                        "found",
                        &format!("Dictionary_index(&{value}, {place}, &{table})"),
                        false,
                    )
                    .text;
                let mut inner = Line::default();
                self.write_inside(key, &format!("(*{place})"), &mut inner, f);
                inner.letters(": ");
                self.write_inside(held, &format!("(*{found})"), &mut inner, f);
                inner.flush(f);
                let inside = f.close();
                f.nest(vec![(
                    format!("for (int64_t {index} = 0; {index} < {count}; {index}++)"),
                    inside,
                )]);
                let keys_table = self.table_of(None, key);
                f.call(format!("Array_drop({keys}, &{keys_table});"));
                line.letters("]");
            }
            Type::Heap(at) => {
                let inner = program.heaps[at];
                line.flush(f);
                let address = self.block_value(value, Way::Owner, false, inner, f);
                let label = program.written(ty);
                let read = format!("(*{address})");
                match inner {
                    Type::Struct(index)
                        if program.structs[index].text.is_none()
                            && program.structs[index].cases.is_empty() =>
                    {
                        line.letters(&label);
                        line.flush(f);
                        let fields =
                            |writer: &mut Self, f: &mut Frame| writer.fields_code(index, &read, f);
                        let call = match self.one_line(Kind::Fields(index), &read, fields) {
                            Some(written) => written,
                            None => format!("{}({read});", self.fields_helper(index)),
                        };
                        f.call(call);
                    }
                    _ => {
                        line.letters(&format!("{label} {{ "));
                        self.write_inside(inner, &read, line, f);
                        line.letters(" }");
                    }
                }
            }
            Type::Struct(index) if program.structs[index].cases.is_empty() => {
                line.letters(&program.structs[index].name);
                self.write_fields(index, value, line, f);
            }
            Type::Struct(index) => self.case_code(index, value, line, f),
            _ => self.write_inside(ty, value, line, f),
        }
    }

    /// The body of the helper that writes the fields of a struct, named
    /// `value`.
    pub(super) fn fields_code(&mut self, index: usize, value: &str, f: &mut Frame) {
        f.open();
        let mut line = Line::default();
        self.write_fields(index, value, &mut line, f);
        line.flush(f);
        held(f);
    }

    /// Writes the fields of a struct in braces, like ` { x: 3 y: 4 }`.
    fn write_fields(&mut self, index: usize, value: &str, line: &mut Line, f: &mut Frame) {
        let program = self.program;
        let item = &program.structs[index];
        if item.fields.is_empty() {
            line.letters(" {}");
            return;
        }
        for (at, field) in item.fields.iter().enumerate() {
            let before = if at == 0 { " { " } else { " " };
            line.letters(&format!("{before}{}: ", field.name));
            let name = self.field_name(index, at).to_string();
            self.write_inside(field.ty, &format!("{value}.{name}"), line, f);
        }
        line.letters(" }");
    }

    /// Writes the value of an enum: its case, and its values in `()`. The
    /// last case is the one left when no case before it was.
    fn case_code(&mut self, index: usize, value: &str, line: &mut Line, f: &mut Frame) {
        let count = self.program.structs[index].cases.len();
        if count == 1 {
            self.write_case(index, 0, value, line, f);
            return;
        }
        line.flush(f);
        let mut arms = Vec::new();
        for at in 0..count {
            f.open();
            let mut inner = Line::default();
            self.write_case(index, at, value, &mut inner, f);
            inner.flush(f);
            let inside = f.close();
            let head = if at + 1 == count {
                "else".to_string()
            } else {
                let head = if at == 0 { "if" } else { "else if" };
                format!("{head} ({})", self.is_case(Type::Struct(index), value, at))
            };
            arms.push((head, inside));
        }
        f.nest(arms);
    }

    /// Writes the case `at` of the enum `index` and the values it holds.
    fn write_case(&mut self, index: usize, at: usize, value: &str, line: &mut Line, f: &mut Frame) {
        let program = self.program;
        let case = &program.structs[index].cases[at];
        line.letters(&case.name);
        if case.data.is_empty() {
            return;
        }
        line.letters("(");
        for (place, data) in case.data.iter().enumerate() {
            if place > 0 {
                line.letters(" ");
            }
            let path = self.case_value(Type::Struct(index), at, place);
            self.write_inside(*data, &format!("{value}{path}"), line, f);
        }
        line.letters(")");
    }
}

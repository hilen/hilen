//! The types of the C. A number is a number of C with its bits. A text, a list,
//! a function value and a heap are the address of their block in the standard
//! library. A struct is a struct of C with its fields in their order. An enum
//! whose cases hold no values is an enum of C. Any other enum is its case,
//! of an enum of C of its own, then the values of its cases in a union. An
//! `Option` whose value has a spare value is that value alone, and `None`
//! is the spare value. C decides where the bytes of each lie.

use std::ops::Range;

use super::{
    Region, Writer,
    emit::{Out, member},
    names::capitals,
};
use crate::{
    cdecl::{defines_struct, std_enums, std_structs},
    layout::{Cases, case_parts, cases, count, live_part},
    number::{Whole, name_of},
    typed::{Struct, Type},
};

/// The name of the union of the values of the cases of an enum.
const CASES: &str = "as";
/// The name of the number of the case of an enum.
const TAG: &str = "tag";
/// The start of the name of a value of a case, with its place behind it.
const VALUE: &str = "value_";
/// The end of the name of the enum of C of the cases of an enum, like the
/// one of `Valued_Case`.
const CASE_ENUM: &str = "Case";
/// The case `Some` of the `Option` of `std/option.h`, which holds a value
/// by its address.
pub(super) const ADDRESS_SOME: &str = "OPTION_SOME";

impl Writer<'_> {
    /// The C name of each struct, and of its fields or cases.
    pub(super) fn name_structs(&mut self) {
        let program = self.program;
        for name in std_structs().chain(std_enums()) {
            self.names.keep(name);
        }
        let std = self.std;
        for name in std.struct_names() {
            self.names.keep(name);
        }
        for item in &program.structs {
            let mut base = item.name.clone();
            for of in &item.of {
                if matches!(of, Type::Unit | Type::Unknown) {
                    continue;
                }
                base.push('_');
                base.push_str(&self.tag(*of));
            }
            // A template, whose types are not known, is no struct of C.
            let whole = !item.of.contains(&Type::Unknown);
            let from_std = whole
                && (defines_struct(&base) || self.std.defines(&base) || self.own.defines(&base));
            let name = if from_std {
                base
            } else {
                self.names.fresh(&base)
            };
            let mut inside = self.names.apart();
            let fields: Vec<String> = if item.cases.is_empty() {
                item.fields
                    .iter()
                    .map(|field| inside.local(&field.name))
                    .collect()
            } else {
                item.cases
                    .iter()
                    .map(|case| inside.local(&case.name))
                    .collect()
            };
            let (case_type, cases) = self.name_cases(item, &name, from_std);
            self.structs.push(name);
            self.from_std.push(from_std);
            self.fields.push(fields);
            self.cases.push(cases);
            self.case_types.push(case_type);
            self.live.push(inside.fresh("alive"));
        }
    }

    /// The enum of C of the cases of the enum `item`, whose struct of C is
    /// `name`, and the constant of each case, like `Valued_Case` and
    /// `VALUED_SOME_TEXT`. Empty for a struct. The constants share 1 scope
    /// with every other name of the C, and capitals tell the C that reads
    /// one that it has no address. A header defines the names of a struct
    /// `from_std` as they are, with no number behind them.
    fn name_cases(&mut self, item: &Struct, name: &str, from_std: bool) -> (String, Vec<String>) {
        if item.cases.is_empty() {
            return (String::new(), Vec::new());
        }
        let names = &mut self.names;
        let mut named = |base: String| {
            if from_std {
                names.keep(&base);
                base
            } else {
                names.fresh(&base)
            }
        };
        let case_type = if plain(item) {
            name.to_string()
        } else {
            named(format!("{name}_{CASE_ENUM}"))
        };
        let prefix = capitals(name);
        let cases = item
            .cases
            .iter()
            .map(|case| named(format!("{prefix}_{}", capitals(&case.name))))
            .collect();
        (case_type, cases)
    }

    /// The name of a type as a part of a C name, like `Text_list`.
    pub(super) fn tag(&self, ty: Type) -> String {
        let program = self.program;
        match ty {
            Type::Real | Type::Float32 | Type::Whole(_) => name_of(ty).unwrap_or_default(),
            Type::Bool => "Bool".to_string(),
            Type::Text => "Text".to_string(),
            Type::Array(at) => format!("{}_list", self.tag(program.arrays[at])),
            Type::Dict(at) => {
                let (key, value) = program.dicts[at];
                format!("{}_{}_dict", self.tag(key), self.tag(value))
            }
            Type::Function(at) => {
                let (takes, gives) = &program.callables[at];
                let mut name = "fn".to_string();
                for taken in takes {
                    name.push('_');
                    name.push_str(&self.tag(*taken));
                }
                name.push_str("_to_");
                name.push_str(&self.tag(*gives));
                name
            }
            Type::Heap(at) => format!("{}_heap", self.tag(program.heaps[at])),
            Type::Weak(at) => format!("{}_weak", self.tag(program.heaps[at])),
            Type::Handle(at) => program.handles[at].name.clone(),
            Type::Struct(index) => self
                .structs
                .get(index)
                .cloned()
                .unwrap_or_else(|| program.structs[index].name.clone()),
            Type::Unit | Type::Unknown | Type::Open(_) | Type::Meta(_) | Type::Args(_) => {
                "Void".to_string()
            }
        }
    }

    /// The C type of a value of the type.
    pub(super) fn c_type(&self, ty: Type) -> String {
        match ty {
            Type::Real => "double".to_string(),
            Type::Float32 => "float".to_string(),
            Type::Bool => "bool".to_string(),
            Type::Whole(whole) => whole_type(whole).to_string(),
            Type::Text => "Text".to_string(),
            Type::Array(_) | Type::Dict(_) => list_class(ty).to_string(),
            Type::Function(_) => "math_function".to_string(),
            Type::Heap(_) | Type::Weak(_) => "Heap *".to_string(),
            Type::Handle(at) => self.handle_type(at),
            Type::Struct(index) => {
                if let Some(inner) = self.spared(index) {
                    return self.c_type(inner);
                }
                self.use_struct(index);
                self.structs[index].clone()
            }
            Type::Unit | Type::Unknown | Type::Open(_) | Type::Meta(_) | Type::Args(_) => {
                "void".to_string()
            }
        }
    }

    /// Notes that the C names the struct at `index`, and each struct its
    /// fields hold.
    pub(super) fn use_struct(&self, index: usize) {
        if !self.used.borrow_mut().insert(index) {
            return;
        }
        let item = &self.program.structs[index];
        let inner = item
            .fields
            .iter()
            .map(|field| field.ty)
            .chain(item.cases.iter().flat_map(|case| case.data.iter().copied()));
        for ty in inner {
            self.c_type(ty);
        }
    }

    /// The type of the value of an `Option` that has no tag, whose `None`
    /// is a spare value of its value. None for any other struct.
    pub(super) fn spared(&self, index: usize) -> Option<Type> {
        match cases(&self.program.structs, index) {
            Cases::Spare { .. } if !self.program.structs[index].cases.is_empty() => {
                self.program.structs[index].cases[0].data.first().copied()
            }
            _ => None,
        }
    }

    /// The struct at `index` is an enum of C.
    fn is_plain(&self, index: usize) -> bool {
        plain(&self.program.structs[index])
    }

    /// How many parts a value of the type has, see `layout`.
    pub(super) fn parts(&self, ty: Type) -> usize {
        count(&self.program.structs, ty)
    }

    /// The C path from a value of the type `ty` to the parts `reals` of
    /// it, like `.from.x`. `target` is the type of the value there, which
    /// tells a struct from its only field. With none the path goes as deep
    /// as the parts let it.
    pub(super) fn path(&self, ty: Type, reals: Range<usize>, target: Option<Type>) -> String {
        self.find(ty, reals, target).unwrap_or_default()
    }

    /// `path`, or None when the parts are no 1 value of C, like the fields
    /// of the parent at the start of a child struct.
    fn find(&self, ty: Type, reals: Range<usize>, target: Option<Type>) -> Option<String> {
        let whole = reals.start == 0 && reals.end == self.parts(ty);
        if whole && target.is_none_or(|target| target == ty) && !self.deeper(ty, target) {
            return Some(String::new());
        }
        let program = self.program;
        let Type::Struct(index) = ty else {
            return whole.then(String::new);
        };
        if let Some(inner) = self.spared(index) {
            return self.find(inner, reals, target);
        }
        let item = &program.structs[index];
        if item.cases.is_empty() {
            let mut at = 0;
            for (field, name) in item.fields.iter().zip(&self.fields[index]) {
                let size = self.parts(field.ty);
                if size > 0 && reals.start >= at && reals.end <= at + size {
                    let inner = reals.start - at..reals.end - at;
                    return Some(format!(".{name}{}", self.find(field.ty, inner, target)?));
                }
                // A field of no parts shares its place with the next one,
                // its type tells it.
                if size == 0 && reals == (at..at) && target == Some(field.ty) {
                    return Some(format!(".{name}"));
                }
                at += size;
            }
            if item.live && reals.start == live_part(&program.structs, index) {
                return Some(format!(".{}", self.live[index]));
            }
            return whole.then(String::new);
        }
        if plain(item) {
            return whole.then(String::new);
        }
        if reals == (0..1) {
            return Some(format!(".{TAG}"));
        }
        for (case_at, case) in item.cases.iter().enumerate() {
            let range = case_parts(&program.structs, index, case_at);
            if reals.start < range.start || reals.end > range.end {
                continue;
            }
            let mut at = range.start;
            for (data_at, data) in case.data.iter().enumerate() {
                let size = self.parts(*data);
                if size > 0 && reals.start >= at && reals.end <= at + size {
                    let inner = reals.start - at..reals.end - at;
                    return Some(format!(
                        ".{CASES}.{}.{VALUE}{data_at}{}",
                        self.fields[index][case_at],
                        self.find(*data, inner, target)?
                    ));
                }
                at += size;
            }
        }
        whole.then(String::new)
    }

    /// The fields of the struct `target` that the parts `reals` of a value
    /// of the type `ty` hold, each with its path there, when the parts are
    /// several fields of the value, like the fields of the parent at the
    /// start of a child struct. None when they are 1 value of C.
    pub(super) fn spread(
        &self,
        ty: Type,
        reals: Range<usize>,
        target: Type,
    ) -> Option<Vec<(String, String)>> {
        if self.find(ty, reals.clone(), Some(target)).is_some() {
            return None;
        }
        let Type::Struct(index) = target else {
            return None;
        };
        let item = &self.program.structs[index];
        if !item.cases.is_empty() {
            return None;
        }
        let mut at = reals.start;
        let mut fields = Vec::new();
        for (field, name) in item.fields.iter().zip(&self.fields[index]) {
            let size = self.parts(field.ty);
            if size == 0 {
                continue;
            }
            fields.push((name.clone(), self.path(ty, at..at + size, Some(field.ty))));
            at += size;
        }
        Some(fields)
    }

    /// The parts `reals` of the value `base` of the type `ty`, read as a
    /// value of the type `target`.
    pub(super) fn part_text(
        &self,
        ty: Type,
        base: &str,
        reals: Range<usize>,
        target: Type,
    ) -> String {
        match self.spread(ty, reals.clone(), target) {
            Some(fields) => {
                let values: Vec<String> = fields
                    .iter()
                    .map(|(field, path)| format!(".{field} = {}", member(base, path)))
                    .collect();
                format!("({}){{ {} }}", self.c_type(target), values.join(", "))
            }
            None => member(base, &self.path(ty, reals, Some(target))),
        }
    }

    /// With no target, a struct whose parts are all one field goes on into
    /// that field.
    fn deeper(&self, ty: Type, target: Option<Type>) -> bool {
        if target.is_some() {
            return false;
        }
        let Type::Struct(index) = ty else {
            return false;
        };
        let item = &self.program.structs[index];
        item.cases.is_empty() && item.fields.len() == 1 && !item.live
    }

    /// The path of the part of a value of the type `ty` that holds the
    /// spare value of an `Option` of it, and whether that part is an
    /// address.
    fn spare_part(&self, ty: Type) -> (String, bool) {
        match ty {
            Type::Struct(index) => match self.spared(index) {
                Some(inner) => self.spare_part(inner),
                None if self.is_plain(index) => (String::new(), false),
                None => (format!(".{TAG}"), false),
            },
            Type::Bool | Type::Whole(_) => (String::new(), false),
            _ => match spare_field(ty) {
                Some(field) => (format!(".{field}"), true),
                None => (String::new(), true),
            },
        }
    }

    /// The spare value that stands for `None` in an `Option` of the struct
    /// `index`, which has no tag, as C writes it.
    fn none_part(&self, index: usize) -> String {
        let Cases::Spare { value, .. } = cases(&self.program.structs, index) else {
            return "0".to_string();
        };
        let Some(inner) = self.spared(index) else {
            return value.to_string();
        };
        let (_, address) = self.spare_part(inner);
        if address {
            "nullptr".to_string()
        } else {
            value.to_string()
        }
    }

    /// A C condition that holds when the value `value` of the enum `ty` is
    /// its case `case`.
    pub(super) fn is_case(&self, ty: Type, value: &str, case: usize) -> String {
        let Type::Struct(index) = ty else {
            return "1".to_string();
        };
        match self.spared(index) {
            Some(inner) => {
                let (part, _) = self.spare_part(inner);
                let operator = if case == 0 { "!=" } else { "==" };
                format!("{value}{part} {operator} {}", self.none_part(index))
            }
            None if self.is_plain(index) => format!("{value} == {}", self.cases[index][case]),
            None => format!("{value}.{TAG} == {}", self.cases[index][case]),
        }
    }

    /// The number of the case of the value `value` of the enum `ty`.
    pub(super) fn case_of(&self, ty: Type, value: &str) -> String {
        let Type::Struct(index) = ty else {
            return "0".to_string();
        };
        match self.spared(index) {
            Some(_) => format!("(uint32_t)({})", self.is_case(ty, value, 1)),
            None if self.is_plain(index) => value.to_string(),
            None => format!("{value}.{TAG}"),
        }
    }

    /// The label of the case `case` in a `switch` on `case_of` of the enum
    /// `ty`: the constant of its enum of C.
    pub(super) fn case_label(&self, ty: Type, case: usize) -> String {
        match ty {
            Type::Struct(index) if !self.cases[index].is_empty() => self.cases[index][case].clone(),
            _ => case.to_string(),
        }
    }

    /// The value of the case `case` of the enum `ty`, which holds `data`,
    /// a value for each value of the case.
    pub(super) fn variant(&self, ty: Type, case: usize, data: &[String]) -> String {
        let Type::Struct(index) = ty else {
            return String::new();
        };
        if let Some(inner) = self.spared(index) {
            if case == 0 {
                return data.first().cloned().unwrap_or_default();
            }
            return self.with_spare(inner, &self.none_part(index));
        }
        let name = &self.structs[index];
        self.use_struct(index);
        let constant = &self.cases[index][case];
        if self.is_plain(index) {
            return constant.clone();
        }
        if data.is_empty() {
            return format!("({name}){{ .{TAG} = {constant} }}");
        }
        let case_name = &self.fields[index][case];
        format!(
            "({name}){{ .{TAG} = {constant}, .{CASES}.{case_name} = {{ {} }} }}",
            data.join(", ")
        )
    }

    /// A value of the type `ty` whose spare part holds `spare`.
    fn with_spare(&self, ty: Type, spare: &str) -> String {
        match ty {
            Type::Struct(index) => match self.spared(index) {
                Some(inner) => self.with_spare(inner, spare),
                None if self.is_plain(index) => {
                    self.use_struct(index);
                    format!("({}){spare}", self.structs[index])
                }
                None => {
                    self.use_struct(index);
                    format!("({}){{ .{TAG} = {spare} }}", self.structs[index])
                }
            },
            _ => match spare_field(ty) {
                Some(field) => format!("({}){{ .{field} = {spare} }}", self.c_type(ty)),
                None => spare.to_string(),
            },
        }
    }

    /// The path of the value at `data` of the case `case` of the enum `ty`.
    pub(super) fn case_value(&self, ty: Type, case: usize, data: usize) -> String {
        let Type::Struct(index) = ty else {
            return String::new();
        };
        if self.spared(index).is_some() {
            return String::new();
        }
        format!(".{CASES}.{}.{VALUE}{data}", self.fields[index][case])
    }

    /// The zero of a value of the type: a value that holds nothing.
    pub(super) fn zero(&self, ty: Type) -> String {
        match ty {
            Type::Real => "0.0".to_string(),
            Type::Float32 => "0.0f".to_string(),
            Type::Bool => "false".to_string(),
            Type::Whole(_) => "0".to_string(),
            Type::Text | Type::Array(_) | Type::Dict(_) | Type::Function(_) => {
                format!("({}){{}}", self.c_type(ty))
            }
            Type::Heap(_) | Type::Weak(_) | Type::Handle(_) => "nullptr".to_string(),
            Type::Struct(index) => match self.spared(index) {
                Some(inner) => self.zero(inner),
                None if self.is_plain(index) => {
                    self.use_struct(index);
                    self.cases[index][0].clone()
                }
                None => {
                    self.use_struct(index);
                    format!("({}){{}}", self.structs[index])
                }
            },
            Type::Unit | Type::Unknown | Type::Open(_) | Type::Meta(_) | Type::Args(_) => {
                String::new()
            }
        }
    }

    /// The zero of a value of the type in the declaration of a C local.
    pub(super) fn zero_init(&self, ty: Type) -> String {
        match ty {
            Type::Struct(index) if self.is_plain(index) => self.zero(ty),
            Type::Struct(index) if self.spared(index).is_none() => {
                self.use_struct(index);
                "{}".to_string()
            }
            Type::Struct(index) => self
                .spared(index)
                .map_or_else(String::new, |inner| self.zero_init(inner)),
            Type::Text | Type::Array(_) | Type::Dict(_) | Type::Function(_) => "{}".to_string(),
            _ => self.zero(ty),
        }
    }

    /// A struct value from the value of each field, each with the place of
    /// its first part, in any order.
    pub(super) fn literal(&self, ty: Type, fields: &[(usize, String)]) -> String {
        let Type::Struct(index) = ty else {
            return String::new();
        };
        let program = self.program;
        let item = &program.structs[index];
        let mut written = Vec::new();
        let mut at = 0;
        for (field, name) in item.fields.iter().zip(&self.fields[index]) {
            if let Some((_, value)) = fields.iter().find(|(start, _)| *start == at)
                && self.parts(field.ty) > 0
            {
                written.push(format!(".{name} = {value}"));
            }
            at += self.parts(field.ty);
        }
        if item.live
            && let Some((_, value)) = fields.iter().find(|(start, _)| *start == at)
        {
            written.push(format!(".{} = {value}", self.live[index]));
        }
        self.use_struct(index);
        if written.is_empty() {
            return format!("({}){}", self.structs[index], self.zero_init(ty));
        }
        format!("({}){{ {} }}", self.structs[index], written.join(", "))
    }

    /// The name of the live mark of the struct at `index`.
    pub(super) fn live_name(&self, index: usize) -> &str {
        &self.live[index]
    }

    /// The C name of the field `field` of the struct at `index`.
    pub(super) fn field_name(&self, index: usize, field: usize) -> &str {
        &self.fields[index][field]
    }

    /// The struct and enum definitions the C names, and those the Math file
    /// of the C writes, each behind the ones it holds by value. Gives where
    /// each struct of the Math file of the C is.
    pub(super) fn write_types(&self, out: &mut Out) -> Vec<Region> {
        // A header defines only the structs its prototypes name, which
        // decide the header that owns each struct.
        if !self.in_header {
            self.use_own_structs();
        }
        let used: Vec<usize> = self.used.borrow().iter().copied().collect();
        let mut done = Vec::new();
        let mut regions = Vec::new();
        for index in &used {
            self.define(*index, &mut done, out, &mut regions);
        }
        self.write_callables(out);
        regions
    }

    /// Notes each struct the Math file of the C writes, also one no code
    /// uses. A template and its copies are left out, and so is an `Option`
    /// with a spare value, which is no struct of C.
    fn use_own_structs(&self) {
        for (index, item) in self.program.structs.iter().enumerate() {
            let own = item
                .written
                .is_some_and(|(pos, _)| pos.origin == self.origin);
            if own && item.of.is_empty() && self.spared(index).is_none() {
                self.use_struct(index);
            }
        }
    }

    fn define(
        &self,
        index: usize,
        done: &mut Vec<usize>,
        out: &mut Out,
        regions: &mut Vec<Region>,
    ) {
        if done.contains(&index) {
            return;
        }
        done.push(index);
        let item = &self.program.structs[index];
        let inner = item
            .fields
            .iter()
            .map(|field| field.ty)
            .chain(item.cases.iter().flat_map(|case| case.data.iter().copied()));
        for ty in inner {
            if let Some(held) = self.by_value(ty) {
                self.define(held, done, out, regions);
            }
        }
        // A header of the standard library has the struct.
        if self.from_std[index] {
            return;
        }
        let name = &self.structs[index];
        out.gap();
        let first = out.at();
        if plain(item) {
            self.write_enum(index, out);
        } else if item.cases.is_empty() {
            out.line(&format!("typedef struct {name} {{"));
            // A field with no parts, like one of an empty struct, takes no
            // bytes in C either.
            for (field, field_name) in item.fields.iter().zip(&self.fields[index]) {
                if self.parts(field.ty) == 0 && !matches!(field.ty, Type::Struct(_)) {
                    continue;
                }
                out.line(&format!("    {};", self.member(field.ty, field_name)));
            }
            if item.live {
                out.line(&format!("    bool {};", self.live[index]));
            }
        } else {
            self.write_enum(index, out);
            out.line(&format!("}} {};", self.case_types[index]));
            out.gap();
            out.line(&format!("typedef struct {name} {{"));
            out.line(&format!("    {} {TAG};", self.case_types[index]));
            out.line("    union {");
            for (case, case_name) in item.cases.iter().zip(&self.fields[index]) {
                if case.data.is_empty() {
                    continue;
                }
                out.line("        struct {");
                for (at, data) in case.data.iter().enumerate() {
                    out.line(&format!(
                        "            {};",
                        self.member(*data, &format!("{VALUE}{at}"))
                    ));
                }
                out.line(&format!("        }} {case_name};"));
            }
            out.line(&format!("    }} {CASES};"));
        }
        out.line(&format!("}} {name};"));
        if let Some((pos, last)) = item.written
            && pos.origin == self.origin
        {
            regions.push(Region {
                first: pos.line,
                last,
                lines: first..out.at(),
            });
        }
    }

    /// The head and the constants of the enum of C of the cases of the
    /// enum at `index`, up to its `}`.
    fn write_enum(&self, index: usize, out: &mut Out) {
        let tag = tag_type(self.program.structs[index].cases.len());
        out.line(&format!(
            "typedef enum {} : {tag} {{",
            self.case_types[index]
        ));
        let constants = &self.cases[index];
        for (at, constant) in constants.iter().enumerate() {
            let comma = if at + 1 < constants.len() { "," } else { "" };
            out.line(&format!("    {constant}{comma}"));
        }
    }

    /// A member of a struct of C.
    fn member(&self, ty: Type, name: &str) -> String {
        super::emit::declare(&self.c_type(ty), name)
    }

    /// The struct a value of the type holds by value, which C defines in
    /// front of the struct that holds it.
    fn by_value(&self, ty: Type) -> Option<usize> {
        match ty {
            Type::Struct(index) => match self.spared(index) {
                Some(inner) => self.by_value(inner),
                None => Some(index),
            },
            _ => None,
        }
    }

    /// A value of the type holds a list, a text, a function value or a
    /// heap somewhere, which a copy and a drop of it reach.
    pub(super) fn counted(&self, ty: Type) -> bool {
        let program = self.program;
        match ty {
            Type::Array(_)
            | Type::Dict(_)
            | Type::Text
            | Type::Function(_)
            | Type::Heap(_)
            | Type::Weak(_) => true,
            Type::Struct(index) => {
                let item = &program.structs[index];
                if item.drop.is_some() || item.copy.is_some() {
                    return true;
                }
                let fields = item.fields.iter().map(|field| field.ty);
                let cases = item.cases.iter().flat_map(|case| case.data.iter().copied());
                fields.chain(cases).any(|inner| self.counted(inner))
            }
            _ => false,
        }
    }

    /// A value of the type holds a heap somewhere, so it is never copied.
    pub(super) fn holds_heap(&self, ty: Type) -> bool {
        self.holds_heap_in(ty, &mut Vec::new())
    }

    fn holds_heap_in(&self, ty: Type, seen: &mut Vec<usize>) -> bool {
        let program = self.program;
        match ty {
            Type::Heap(_) => true,
            Type::Struct(index) => {
                if seen.contains(&index) {
                    return false;
                }
                seen.push(index);
                let item = &program.structs[index];
                if item.drop.is_some() && item.copy.is_none() {
                    return true;
                }
                let fields = item.fields.iter().map(|field| field.ty);
                let cases = item.cases.iter().flat_map(|case| case.data.iter().copied());
                fields
                    .chain(cases)
                    .any(|inner| self.holds_heap_in(inner, seen))
            }
            Type::Array(at) => self.holds_heap_in(program.arrays[at], seen),
            Type::Dict(at) => {
                let (key, value) = program.dicts[at];
                self.holds_heap_in(key, seen) || self.holds_heap_in(value, seen)
            }
            _ => false,
        }
    }
}

/// An enum whose cases hold no values.
fn plain(item: &Struct) -> bool {
    !item.cases.is_empty() && item.cases.iter().all(|case| case.data.is_empty())
}

/// The C type of the number of the case of an enum of `cases` cases.
fn tag_type(cases: usize) -> &'static str {
    if cases <= 256 { "uint8_t" } else { "uint16_t" }
}

/// The C type of a whole number.
/// The class of the standard library that holds an array or a dictionary.
pub(super) fn list_class(ty: Type) -> &'static str {
    if matches!(ty, Type::Dict(_)) {
        "Dictionary"
    } else {
        "Array"
    }
}

pub(super) fn whole_type(whole: Whole) -> &'static str {
    match (whole.bits, whole.signed) {
        (8, true) => "int8_t",
        (8, false) => "uint8_t",
        (16, true) => "int16_t",
        (16, false) => "uint16_t",
        (32, true) => "int32_t",
        (32, false) => "uint32_t",
        (64, true) => "int64_t",
        (64, false) => "uint64_t",
        (_, true) => "__int128",
        (_, false) => "unsigned __int128",
    }
}

/// The address in a text, a list or a function value that is never 0, so 0
/// there is the `None` of an `Option` of it.
pub(super) fn spare_field(ty: Type) -> Option<&'static str> {
    match ty {
        Type::Text => Some("view.bytes"),
        Type::Array(_) | Type::Dict(_) => Some("data"),
        Type::Function(_) => Some("type"),
        _ => None,
    }
}

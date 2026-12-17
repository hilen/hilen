use super::{Pattern, Tables, Told, Type};
use crate::library::task_type;

include!(concat!(env!("OUT_DIR"), "/forms.rs"));

#[repr(C)]
struct Term {
    form: Form,
    identity: i64,
    key: i64,
    count: i64,
    end: i64,
}

unsafe extern "C" {
    fn hl_match_signature(terms: *const Term, count: usize, known: *mut i64, slots: usize, has_result: bool) -> i64;
}

struct Trees<'a> {
    types: Vec<Type>,
    cases: Vec<&'a str>,
    terms: Vec<Term>,
}

fn index<T: PartialEq>(values: &mut Vec<T>, value: T) -> i64 {
    if let Some(at) = values.iter().position(|item| *item == value) {
        return at as i64;
    }
    values.push(value);
    (values.len() - 1) as i64
}

impl<'a> Trees<'a> {
    fn begin(&mut self, ty: Option<Type>) -> usize {
        let at = self.terms.len();
        self.terms.push(Term {
            form: Form::Concrete,
            identity: ty.map_or(-1, |ty| index(&mut self.types, ty)),
            key: -1,
            count: 0,
            end: (at + 1) as i64,
        });
        at
    }

    fn finish(&mut self, at: usize, form: Form, count: usize) {
        self.terms[at].form = form;
        self.terms[at].count = count as i64;
        self.terms[at].end = self.terms.len() as i64;
    }

    fn pattern(&mut self, pattern: &'a Pattern) {
        let at = self.begin(None);
        let fixed = match pattern {
            Pattern::Number(ty) => Some(*ty),
            Pattern::Bool => Some(Type::Bool),
            Pattern::Text => Some(Type::Text),
            Pattern::Unit => Some(Type::Unit),
            Pattern::Struct(id) => Some(Type::Struct(*id)),
            Pattern::Handle(id) => Some(Type::Handle(*id)),
            Pattern::Meta(meta) => Some(Type::Meta(*meta)),
            _ => None,
        };
        if let Some(ty) = fixed {
            self.terms[at].identity = index(&mut self.types, ty);
            return;
        }
        let (form, count) = match pattern {
            Pattern::Param(id) => {
                self.terms[at].key = *id as i64;
                (Form::Parameter, 0)
            }
            Pattern::Of(template, args) => {
                self.terms[at].key = *template as i64;
                for child in args { self.pattern(child); }
                (Form::Instance, args.len())
            }
            Pattern::Array(child) | Pattern::Heap(child) | Pattern::Weak(child) => {
                self.pattern(child);
                let form = match pattern {
                    Pattern::Array(_) => Form::ArrayOf,
                    Pattern::Heap(_) => Form::HeapOf,
                    _ => Form::WeakOf,
                };
                (form, 1)
            }
            Pattern::Builder(child, name) => {
                self.terms[at].key = name.as_deref().map_or(-1, |name| index(&mut self.cases, name));
                self.pattern(child);
                (Form::BuilderOf, 1)
            }
            Pattern::Dict(key, value) => {
                self.pattern(key);
                self.pattern(value);
                (Form::DictionaryOf, 2)
            }
            Pattern::Function(params, result) => {
                for child in params { self.pattern(child); }
                self.pattern(result);
                (Form::FunctionOf, params.len() + 1)
            }
            _ => unreachable!(),
        };
        self.finish(at, form, count);
    }

    fn value(&mut self, tables: &'a Tables, ty: Type, pattern: usize) {
        let at = self.begin(Some(ty));
        if !tables.settled(ty) {
            self.terms[at].form = Form::Unresolved;
            return;
        }
        // A fixed type and a type parameter only need the identity of the whole value.
        if matches!(self.terms[pattern].form, Form::Concrete | Form::Parameter) {
            return;
        }
        let mut next = pattern + 1;
        let mut child = |trees: &mut Self, inner| {
            if next < trees.terms[pattern].end as usize {
                trees.value(tables, inner, next);
                next = trees.terms[next].end as usize;
            }
        };
        let (form, count) = match ty {
            Type::Struct(id) => {
                if let Some((template, of)) = tables.copied[id] {
                    self.terms[at].key = template as i64;
                    let names = tables.struct_templates[template].names();
                    let args = tables.told(&names, of).types();
                    for arg in &args { child(self, *arg); }
                    let form = if of == Type::Unit && task_type(&tables.structs[id].name) {
                        Form::EmptyTask
                    } else {
                        Form::Instance
                    };
                    (form, args.len())
                } else if let Some(made) = tables.built.get(&id) {
                    if let Some(case) = made.case {
                        let name = &tables.structs[made.owner].cases[case].name;
                        self.terms[at].key = index(&mut self.cases, name);
                    }
                    child(self, Type::Struct(made.owner));
                    (Form::BuilderOf, 1)
                } else {
                    return;
                }
            }
            Type::Array(id) => {
                child(self, tables.element(id));
                (Form::ArrayOf, 1)
            }
            Type::Heap(id) => {
                child(self, tables.heap_value(id));
                (Form::HeapOf, 1)
            }
            Type::Weak(id) => {
                child(self, tables.heap_value(id));
                (Form::WeakOf, 1)
            }
            Type::Dict(id) => {
                let (key, value) = tables.entry(id);
                child(self, key);
                child(self, value);
                (Form::DictionaryOf, 2)
            }
            Type::Function(id) => {
                let (args, result) = tables.callable(id);
                for arg in &args { child(self, *arg); }
                child(self, result);
                (Form::FunctionOf, args.len() + 1)
            }
            _ => return,
        };
        self.finish(at, form, count);
    }
}

pub(super) fn matches(tables: &Tables, pattern: &Pattern, ty: Type, told: &mut Told) -> bool {
    signature(tables, &[(pattern, ty)], None, told).is_none()
}

pub(super) fn signature(
    tables: &Tables,
    pairs: &[(&Pattern, Type)],
    result: Option<(&Pattern, Type)>,
    told: &mut Told,
) -> Option<usize> {
    // Index zero is reserved for Void. An unbound parameter has index -1.
    let mut trees = Trees { types: vec![Type::Unit], cases: Vec::new(), terms: Vec::new() };
    for (pattern, ty) in pairs.iter().copied().chain(result) {
        let start = trees.terms.len();
        trees.pattern(pattern);
        trees.value(tables, ty, start);
    }
    let mut known: Vec<_> = (0..told.count()).map(|at| {
        told.get(at).map_or(-1, |ty| index(&mut trees.types, ty))
    }).collect();
    // Hilen borrows both slices for this call and copies inferred indices back to known.
    let failed = unsafe {
        hl_match_signature(
            trees.terms.as_ptr(), trees.terms.len(), known.as_mut_ptr(), known.len(), result.is_some(),
        )
    };
    for (at, id) in known.into_iter().enumerate() {
        if id >= 0 { told.set(at, trees.types[id as usize]); }
    }
    usize::try_from(failed).ok()
}

#[cfg(test)]
mod tests {
    use super::{Pattern, Tables, Told, Type};
    use crate::check::World;

    #[test]
    fn signatures_share_bindings_and_use_result_context_last() {
        let tables = Tables::new(&World::PROGRAM);
        let first = Pattern::Param(0);
        let second = Pattern::Param(1);
        let list = Pattern::Array(Box::new(first.clone()));
        let result = Pattern::Dict(Box::new(first.clone()), Box::new(second.clone()));
        let names = [Some("T"), Some("U")];
        let mut told = Told::new(&names);
        let inputs = [(&first, Type::Bool), (&list, tables.array_of(Type::Text))];
        let expected = Some((&result, tables.dict_of(Type::Bool, Type::Real)));
        assert_eq!(tables.fit_signature(&inputs, expected, &mut told), Some(1));
        assert!(told.get(0) == Some(Type::Bool));
        assert!(told.get(1).is_none());
        assert_eq!(tables.fit_signature(&inputs[..1], expected, &mut told), None);
        assert!(told.get(1) == Some(Type::Real));
        assert_eq!(tables.fit_signature(&[], Some((&second, Type::Text)), &mut told), None);
        assert!(told.get(1) == Some(Type::Real));
        let mut inferred = Told::new(&names);
        assert_eq!(tables.fit_signature(&[], expected, &mut inferred), None);
        assert!(inferred.get(0) == Some(Type::Bool));
        assert!(inferred.get(1) == Some(Type::Real));
    }

    #[test]
    fn nested_patterns_share_parameters_and_keep_earlier_bindings() {
        let tables = Tables::new(&World::PROGRAM);
        let key = Pattern::Param(0);
        let seq = Pattern::Array(Box::new(key.clone()));
        let dict = Pattern::Dict(Box::new(key.clone()), Box::new(seq.clone()));
        let call = Pattern::Function(vec![dict], Box::new(Pattern::Weak(Box::new(key.clone()))));
        for first in [Type::Real, Type::Text, Type::Bool] {
            for other in [first, Type::Text, Type::Real, Type::Unknown] {
                let pair = tables.dict_of(first, tables.array_of(other));
                let actual = tables.function_of(vec![pair], tables.weak_of(first));
                let mut told = Told::new(&[Some("T")]);
                assert_eq!(tables.fits(&call, actual, &mut told), other == first || other == Type::Unknown);
                assert!(told.get(0) == (other != Type::Unknown).then_some(first));
                assert!(!tables.fits(&key, Type::Unit, &mut told));
                assert!(!tables.fits(&seq, tables.heap_of(first), &mut told));
            }
        }
    }
}

#[repr(C)]
struct Candidate {
    index: i64,
    slots: i64,
    start: i64,
    binary: bool,
}

#[repr(C)]
struct Choice {
    function: i64,
    template: i64,
    ambiguous: bool,
}

unsafe extern "C" {
    fn hl_choose_operator(
        function: i64, probe: bool, binary: bool, candidates: *const Candidate,
        count: usize, terms: *const Term, length: usize,
    ) -> Choice;
}

use super::super::Dispatch;

pub(in crate::check::template) fn operator(
    tables: &Tables, exact: Option<usize>, name: &str, left: Type, right: Option<Type>, probe: bool,
) -> Dispatch {
    let mut trees = Trees { types: Vec::new(), cases: Vec::new(), terms: Vec::new() };
    let mut candidates = Vec::new();
    if exact.is_none() {
        for &at in &tables.operator_templates {
            let found = &tables.templates[at];
            if found.source.name != name { continue; }
            let Some(owner) = &found.owner else { continue };
            if trees.types.is_empty() { trees.types.push(Type::Unit); }
            let start = trees.terms.len();
            candidates.push(Candidate {
                index: at as i64,
                slots: found.generics.names.len() as i64,
                start: start as i64,
                binary: !found.params.is_empty(),
            });
            trees.pattern(owner);
            trees.value(tables, left, start);
            if let (Some(param), Some(ty)) = (found.params.first(), right) {
                let next = trees.terms.len();
                trees.pattern(param);
                trees.value(tables, ty, next);
            }
        }
    }
    let choice = unsafe {
        hl_choose_operator(
            exact.map_or(-1, |id| id as i64), probe, right.is_some(),
            candidates.as_ptr(), candidates.len(), trees.terms.as_ptr(), trees.terms.len(),
        )
    };
    if choice.ambiguous {
        Dispatch::Ambiguous
    } else if let Ok(id) = usize::try_from(choice.function) {
        Dispatch::Function(id)
    } else if let Ok(id) = usize::try_from(choice.template) {
        Dispatch::Template(id)
    } else {
        Dispatch::Missing
    }
}

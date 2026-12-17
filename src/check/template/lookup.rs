//! How a call finds what it calls: a function by its name, a method by
//! its type and its name, and the templates of an operator.

use super::{
    super::{Operator, Tables, names::Seen},
    Callee, Owner,
};
use crate::{ast::Overload, error::Unit, typed::Type};

#[cfg(any(test, bootstrap))]
use {super::Told, crate::ast::OWN_ONLY};

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(in crate::check) enum Dispatch {
    Missing,
    Function(usize),
    Template(usize),
    Ambiguous,
}

#[cfg(not(bootstrap))]
#[repr(C)]
struct MethodChoice {
    function: i64,
    template: i64,
    parent: i64,
}

#[cfg(not(bootstrap))]
unsafe extern "C" {
    fn hilen_fn_compiler_implicit_receiver(
        explicit_types: bool, generic: bool, needed: i64, given: i64, has_function: bool,
    ) -> bool;
    fn hl_choose_method(
        name: *const u8, length: usize, function: i64, direct: i64, copied: i64,
        is_copy: bool, parent: i64,
    ) -> MethodChoice;
}

impl<'a> Tables<'a> {
    /// What the bare name of a function that is no method means for the
    /// code of `viewer`.
    pub(in crate::check) fn function(&self, viewer: Unit, name: &str) -> Seen<Callee> {
        self.functions.seen(self.world, viewer, name)
    }

    pub(in crate::check) fn implicit_method(
        &self, owner: Option<Type>, name: &str, viewer: Unit, given: usize, explicit: bool,
    ) -> Option<Callee> {
        let Type::Struct(at) = owner? else { return None };
        let method = self.method(at, name)?;
        let generic = matches!(method, Callee::Template(_));
        let needed = self.takes(method);
        let has_function = !explicit && needed != given && !matches!(self.function(viewer, name), Seen::None);
        #[cfg(any(bootstrap, test))]
        let reference = if explicit { generic } else { needed == given || !has_function };
        #[cfg(bootstrap)]
        return reference.then_some(method);
        #[cfg(not(bootstrap))]
        {
            let selected = unsafe {
                hilen_fn_compiler_implicit_receiver(explicit, generic, needed as i64, given as i64, has_function)
            };
            #[cfg(test)]
            assert_eq!(selected, reference);
            selected.then_some(method)
        }
    }

    /// The method with this name of the struct at `owner` of the list,
    /// its own or one it takes from a parent.
    pub(in crate::check) fn method(&self, owner: usize, name: &str) -> Option<Callee> {
        self.method_of(owner, name).map(|(found, _)| found)
    }

    pub(in crate::check) fn method_of(&self, owner: usize, name: &str) -> Option<(Callee, usize)> {
        #[cfg(bootstrap)]
        return self.reference_method(owner, name);
        #[cfg(not(bootstrap))]
        {
            let mut at = owner;
            let found = loop {
                let key = Owner::Struct(at);
                let copy = self.copied[at];
                let copied = copy.and_then(|(id, _)| self.method_templates.get(&(Owner::Template(id), name)));
                let choice = unsafe {
                    hl_choose_method(
                        name.as_ptr(), name.len(),
                        self.methods.get(&(key, name)).map_or(-1, |id| *id as i64),
                        self.method_templates.get(&(key, name)).map_or(-1, |id| *id as i64),
                        copied.map_or(-1, |id| *id as i64), copy.is_some(),
                        self.structs[at].parent.map_or(-1, |id| id as i64),
                    )
                };
                if let Ok(id) = usize::try_from(choice.function) {
                    break Some((Callee::Function(id), at));
                }
                if let Ok(id) = usize::try_from(choice.template) {
                    break Some((Callee::Template(id), at));
                }
                let Ok(parent) = usize::try_from(choice.parent) else { break None };
                at = parent;
            };
            #[cfg(test)]
            assert_eq!(found, self.reference_method(owner, name));
            found
        }
    }

    #[cfg(any(test, bootstrap))]
    fn reference_method(&self, owner: usize, name: &str) -> Option<(Callee, usize)> {
        let mut at = owner;
        loop {
            if let Some(found) = self.own_method(at, name) {
                return Some((found, at));
            }
            match self.structs[at].parent {
                Some(parent) if !OWN_ONLY.contains(&name) => at = parent,
                _ => return None,
            }
        }
    }

    #[cfg(any(test, bootstrap))]
    fn own_method(&self, owner: usize, name: &str) -> Option<Callee> {
        if let Some(&function) = self.methods.get(&(Owner::Struct(owner), name)) {
            return Some(Callee::Function(function));
        }
        let key = match self.copied[owner] {
            Some((template, _)) => Owner::Template(template),
            None => Owner::Struct(owner),
        };
        self.method_templates
            .get(&(key, name))
            .map(|template| Callee::Template(*template))
    }

    /// The method with this name of `std/text.hl`.
    pub(in crate::check) fn text_method(&self, name: &str) -> Option<Callee> {
        self.methods
            .get(&(Owner::Type(Type::Text), name))
            .map(|function| Callee::Function(*function))
    }

    /// How many values a call gives it.
    pub(in crate::check) fn takes(&self, callee: Callee) -> usize {
        match callee {
            Callee::Function(function) => self.signatures[function].params.len(),
            Callee::Template(template) => self.templates[template].params.len(),
        }
    }

    pub(in crate::check) fn name_of(&self, callee: Callee) -> &'a str {
        match callee {
            Callee::Function(function) => self.signatures[function].name,
            Callee::Template(template) => &self.templates[template].source.name,
        }
    }

    pub(in crate::check) fn has_overload(&self, op: Overload, left: Type) -> bool {
        let own = self.operators.iter().find_map(|((owner, operator), &id)| {
            (*owner == left && matches!(operator, Operator::Overload(known, _) if *known == op))
                .then_some(id)
        });
        self.choose_operator(own, op.written(), left, None, true) != Dispatch::Missing
    }

    pub(in crate::check) fn dispatch(&self, left: Type, operator: Operator) -> Dispatch {
        let (name, right) = match operator {
            Operator::Negate => (crate::ast::BinaryOp::Subtract.written(), None),
            Operator::Binary(op, ty) => (op.written(), Some(ty)),
            Operator::Overload(op, ty) => (op.written(), Some(ty)),
        };
        let exact = self.operators.get(&(left, operator)).copied();
        self.choose_operator(exact, name, left, right, false)
    }

    fn choose_operator(
        &self, exact: Option<usize>, name: &str, left: Type, right: Option<Type>, probe: bool,
    ) -> Dispatch {
        #[cfg(any(bootstrap, test))]
        let reference = || {
            if let Some(id) = exact { return Dispatch::Function(id); }
            let mut matches = self.operator_templates.iter().copied().filter(|&at| {
                let found = &self.templates[at];
                let mut told = Told::new(&found.generics.names);
                found.source.name == name
                    && (probe || !found.params.is_empty() == right.is_some())
                    && found.owner.as_ref().is_some_and(|owner| self.fits(owner, left, &mut told))
                    && found.params.iter().zip(right).all(|(p, ty)| self.fits(p, ty, &mut told))
            });
            match matches.next() {
                None => Dispatch::Missing,
                Some(_) if !probe && matches.next().is_some() => Dispatch::Ambiguous,
                Some(id) => Dispatch::Template(id),
            }
        };
        #[cfg(bootstrap)]
        return reference();
        #[cfg(not(bootstrap))]
        {
            let found = super::fits::native::operator(self, exact, name, left, right, probe);
            #[cfg(test)]
            assert_eq!(found, reference());
            found
        }
    }
}

#[cfg(all(test, not(bootstrap)))]
mod tests {
    use super::{Callee, Dispatch, Operator, Tables, Type};
    use crate::{
        ast::{BinaryOp, Program},
        check::World,
        error::{Origin, Unit},
        lexer::lex,
        parser::parse,
    };

    #[test]
    fn method_and_operator_indices_match_the_reference() {
        let source = r#"Base { x: I64 }
Base {
    read = x
    text = "base"
    json = "base"
    + Bool = x
    + T = x
    + [T] = x
}
Child: Base { y: I64 }
Leaf: Child { z: I64 }
Pair { item: T }
Pair {
    get = item
    * T = item
    - = item
}
"#;
        let mut program = Program::default();
        parse(source, lex(source, Origin::Program).unwrap(), &mut program).unwrap();
        let mut tables = Tables::new(&World::PROGRAM);
        tables.read_structs(&program).unwrap();
        for block in &program.impls {
            let (owner, generics) = tables.owner(&block.target).unwrap();
            for method in &block.methods {
                tables.add_method(&owner, &generics, &block.target, method).unwrap();
            }
        }
        assert_eq!(tables.method_of(2, "read"), Some((Callee::Function(0), 0)));
        for name in ["text", "json", "missing"] {
            assert_eq!(tables.method_of(2, name), None);
        }
        let add = |ty| Operator::Binary(BinaryOp::Add, ty);
        let base = Type::Struct(0);
        assert_eq!(tables.dispatch(base, add(Type::Bool)), Dispatch::Function(3));
        assert_eq!(tables.dispatch(base, add(Type::Text)), Dispatch::Template(0));
        assert_eq!(tables.dispatch(base, add(tables.array_of(Type::Text))), Dispatch::Ambiguous);
        assert_eq!(tables.dispatch(Type::Struct(2), add(Type::Bool)), Dispatch::Missing);
        let id = tables.struct_copy(0, Type::Bool, program.structs[3].pos).unwrap();
        assert_eq!(tables.method(id, "get"), Some(Callee::Template(2)));
        let pair = Type::Struct(id);
        assert_eq!(tables.implicit_method(Some(pair), "get", Unit::Own, 0, true), Some(Callee::Template(2)));
        assert_eq!(tables.implicit_method(Some(base), "read", Unit::Own, 0, true), None);
        assert_eq!(tables.implicit_method(Some(base), "read", Unit::Own, 1, false), Some(Callee::Function(0)));
        let times = |ty| tables.dispatch(pair, Operator::Binary(BinaryOp::Multiply, ty));
        assert_eq!(times(Type::Bool), Dispatch::Template(3));
        assert_eq!(times(Type::Unknown), Dispatch::Template(3));
        assert_eq!(times(Type::Text), Dispatch::Missing);
        assert_eq!(tables.dispatch(pair, Operator::Negate), Dispatch::Template(4));
        assert_eq!(tables.dispatch(pair, Operator::Binary(BinaryOp::Subtract, pair)), Dispatch::Missing);
    }
}

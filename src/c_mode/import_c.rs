//! A function whose body is `{ import C }` is a C function of the
//! standard library, which gets each value in the form its declaration
//! takes. A call of it calls that C function where it stands. Only a use
//! as a function value needs a C function of its own, which calls it.

use std::slice::from_ref;

use super::{
    Writer,
    emit::{CExpr, Effect, Frame, Node, address_of, declare, member, pointer},
    helpers::Kind,
    texts::VIEW,
    types::ADDRESS_SOME,
    value::{Way, refused},
};
use crate::{
    ast::{ARRAY, DICTIONARY, HEAP, TEXT},
    cdecl::{CDecl, CParam, declaration},
    error::Error,
    library::shared_method,
    typed::Type,
};

/// The types of C whose value owns a block of the heap. C takes one by
/// value when it takes it over, and by address when it reads or changes it.
const OWNERS: [&str; 4] = [TEXT, ARRAY, DICTIONARY, "hilen_closure"];

#[derive(Clone, Copy, PartialEq, Eq)]
pub(super) enum Access {
    Read,
    Copy,
    Take,
}

impl Writer<'_> {
    pub(super) fn import_c(&mut self, at: usize, symbol: &str) -> Result<Vec<Node>, Error> {
        let function = self.function_at(at);
        let mut names = self.names.clone();
        let mut locals = Vec::with_capacity(function.params);
        let mut params = Vec::new();
        for local in 0..function.params {
            let ty = function.locals[local];
            let base = function
                .names
                .get(local)
                .map_or_else(|| format!("local{local}"), Clone::clone);
            let name = names.local(&base);
            if ty != Type::Unit {
                params.push(declare(&self.param_type(at, local), &name));
            }
            let name = if local == 0 && (function.struct_method || function.changing) {
                format!("(*{name})")
            } else {
                name
            };
            locals.push((name, ty));
        }
        let params = params.join(", ");
        let linkage = if self.linked(at) { "" } else { "static " };
        let head = format!(
            "{linkage}{}",
            declare(
                &self.gives_type(at),
                &format!("{}({params})", self.functions[at])
            )
        );
        if shared_method(symbol) {
            return self.shared_function(at, symbol, head, &locals);
        }
        let decl = declaration(symbol).ok_or_else(refused)?;
        let views: Vec<bool> = (0..locals.len())
            .map(|local| self.is_view(at, local))
            .collect();
        let changing = function.changing;
        let result = function.result;
        let mut f = Frame::new(names, usize::MAX);
        let places = vec![true; locals.len()];
        let args = self.c_args(decl, &locals, (&views, &places), &mut f)?;
        let call = format!("{symbol}({})", args.join(", "));
        let given = if symbol == "Heap_take" {
            self.take_heap(&locals, &mut f)?.text
        } else if decl.result.is_void() {
            f.line(format!("{call};"));
            String::new()
        } else if address_option(decl) {
            // An element comes as its address. A method that only reads
            // the list gives a copy of it, one that changes the list takes
            // it over.
            let address = f.temp("Option", "address", &call, false).text;
            let access = if changing { Access::Read } else { Access::Copy };
            self.addressed(&address, result, access, &mut f)?.text
        } else {
            call
        };
        if result != Type::Unit {
            f.line(format!("return {given};"));
        }
        let lines = f.done();
        Ok(vec![Node::Nest {
            arms: vec![(head, lines)],
            effect: Effect::default(),
            mark: (function.pos.origin == self.origin).then_some(function.pos.line),
            end: None,
        }])
    }

    /// The call of the C function `symbol` for a call of a function whose
    /// body is `import C` of it. `values` are the C of what the call gives
    /// it with their types, first the struct a changing method changes,
    /// `views` says which of them are views, and `places` which of them
    /// are places whose address C gets as it is.
    pub(super) fn c_call(
        &mut self,
        symbol: &str,
        values: &[(String, Type)],
        (views, places): (&[bool], &[bool]),
        f: &mut Frame,
    ) -> Result<String, Error> {
        if let Some((list, _)) = values.first()
            && let Some(read) = field_read(symbol, list)
        {
            return Ok(read);
        }
        let decl = declaration(symbol).ok_or_else(refused)?;
        let args = self.c_args(decl, values, (views, places), f)?;
        Ok(format!("{symbol}({})", args.join(", ")))
    }

    pub(super) fn take_heap(
        &mut self,
        values: &[(String, Type)],
        f: &mut Frame,
    ) -> Result<CExpr, Error> {
        let [(heap, Type::Heap(at))] = values else {
            return Err(refused());
        };
        let ty = self.program.heaps[*at];
        let block = f.temp("Heap *", "heap", heap, false);
        let address = self.block_value(&block.text, Way::Owner, true, ty, f);
        let value = f.slot(&self.c_type(ty), "taken", &format!("*({address})"));
        f.call(format!("Heap_take({});", block.text));
        Ok(CExpr::fixed(value))
    }

    pub(super) fn addressed(
        &mut self,
        address: &str,
        ty: Type,
        access: Access,
        f: &mut Frame,
    ) -> Result<CExpr, Error> {
        let Type::Struct(option) = ty else {
            return Err(refused());
        };
        let value = self.program.structs[option]
            .cases
            .first()
            .and_then(|case| case.data.first())
            .copied()
            .ok_or_else(refused)?;
        let result = f.slot(&self.c_type(ty), "option", &self.zero_init(ty));
        f.open();
        let read = CExpr {
            text: format!("(*({}){address}.value)", pointer(&self.c_type(value))),
            reads: Vec::new(),
            memory: true,
        };
        let read = if access == Access::Copy {
            self.cloned(value, read, f)
        } else {
            read
        };
        let some = self.variant(ty, 0, from_ref(&read.text));
        f.line(format!("{result} = {some};"));
        if access == Access::Take && self.counted(value) {
            f.call(format!("{} = {};", read.text, self.zero(value)));
        }
        let there = f.close();
        f.open();
        let none = self.variant(ty, 1, &[]);
        f.line(format!("{result} = {none};"));
        let missing = f.close();
        f.nest(vec![
            (format!("if ({address}.tag == {ADDRESS_SOME})"), there),
            ("else".to_string(), missing),
        ]);
        Ok(CExpr::fixed(result))
    }

    /// The values of the call of `decl`, from the parameters of the
    /// function and what the compiler adds: the table of a list or a heap,
    /// the `==` or the `<` of 2 elements, and the function that gives 2
    /// elements to a function value.
    fn c_args(
        &mut self,
        decl: &CDecl,
        locals: &[(String, Type)],
        (views, places): (&[bool], &[bool]),
        f: &mut Frame,
    ) -> Result<Vec<String>, Error> {
        let element = match locals.first().map(|(_, ty)| *ty) {
            Some(Type::Array(at)) => Some(self.program.arrays[at]),
            _ => None,
        };
        let mut written = locals.iter().zip(
            views
                .iter()
                .zip(places)
                .map(|(view, place)| (*view, *place)),
        );
        let mut args = Vec::with_capacity(decl.params.len());
        let mut params = decl.params.iter();
        while let Some(CParam { ty, .. }) = params.next() {
            match ty.name.as_str() {
                "hilen_type" => {
                    let table = self.c_table(decl, locals)?;
                    args.push(format!("&{table}"));
                    continue;
                }
                "hilen_key_same" => {
                    args.push(self.callback(Kind::Same(element.ok_or_else(refused)?)));
                    continue;
                }
                "hilen_key_less" => {
                    args.push(self.callback(Kind::Order(element.ok_or_else(refused)?)));
                    continue;
                }
                callback @ ("hilen_less" | "hilen_predicate") => {
                    let ((name, ty), (_, place)) = written.next().ok_or_else(refused)?;
                    let Type::Function(at) = *ty else {
                        return Err(refused());
                    };
                    let element = element.ok_or_else(refused)?;
                    let kind = if callback == "hilen_predicate" {
                        Kind::Predicate(element, at)
                    } else {
                        Kind::Less(element, at)
                    };
                    args.push(self.callback(kind));
                    params.next();
                    args.push(self.address_in(name, *ty, place, f));
                    continue;
                }
                _ => {}
            }
            let ((name, value_type), (view, place)) = written.next().ok_or_else(refused)?;
            // A text C only reads goes as its view. A value C reads or
            // changes gets the address of its place, and an element of any
            // type the address of its bytes, which for a view is a text
            // with no block.
            if ty.name == VIEW && ty.pointers == 0 {
                args.push(if view {
                    name.clone()
                } else {
                    member(name, ".view")
                });
            } else if ty.name == "void" && view {
                args.push(format!("&(Text){{{name}, 0}}"));
            } else if (ty.pointers == 1 && OWNERS.contains(&ty.name.as_str())) || ty.name == "void"
            {
                args.push(self.address_in(name, *value_type, place, f));
            } else {
                args.push(name.clone());
            }
        }
        Ok(args)
    }

    pub(super) fn receiver(&self, at: usize, value: &str, f: &mut Frame) -> String {
        let function = self.function_at(at);
        if function.struct_method {
            self.address_in(value, function.locals[0], false, f)
        } else {
            value.to_string()
        }
    }

    /// The address of a value C reads or changes where it is: of its
    /// place, of a value of C written in the call, or of a C local it goes
    /// into first. `place` says the value is a place, also one read through
    /// a pointer.
    fn address_in(&self, value: &str, ty: Type, place: bool, f: &mut Frame) -> String {
        let address = address_of(value);
        let c_type = self.c_type(ty);
        if let Type::Function(at) = ty
            && !self.signatures[at].captured
        {
            return format!("&({c_type}){{{value}}}");
        }
        if place
            || !address.starts_with('&')
            || CExpr::fixed(value).is_place()
            || value.starts_with(&format!("({c_type}){{"))
        {
            return address;
        }
        // A struct of C takes a list of its fields in braces, not a value
        // of its own type, so it goes into a local.
        let fields = matches!(
            ty,
            Type::Struct(_) | Type::Text | Type::Array(_) | Type::Dict(_) | Type::Function(_)
        );
        if fields {
            return format!("&{}", f.temp(&c_type, "read", value, false).text);
        }
        format!("&({c_type}){{{value}}}")
    }

    /// The table a `hilen_type` of the call of `decl` reads: the one of
    /// what a list or a heap holds when C gets one first, else the one of
    /// the value C gets as `void *`.
    fn c_table(&mut self, decl: &CDecl, locals: &[(String, Type)]) -> Result<String, Error> {
        let values = decl
            .params
            .iter()
            .filter(|param| param.ty.name != "hilen_type");
        let mut element = None;
        for (at, CParam { ty, .. }) in values.enumerate() {
            let local = locals.get(at).map(|(_, local)| *local);
            match ty.name.as_str() {
                ARRAY | DICTIONARY if at == 0 => {
                    return local.map(|list| self.table(list)).ok_or_else(refused);
                }
                HEAP if at == 0 => match local {
                    Some(Type::Heap(heap) | Type::Weak(heap)) => {
                        return Ok(self.table_of(None, self.program.heaps[heap]));
                    }
                    _ => return Err(refused()),
                },
                "void" if element.is_none() => element = local,
                _ => {}
            }
        }
        element
            .map(|value| self.table_of(None, value))
            .ok_or_else(refused)
    }
}

/// The C function `symbol` gives an element as an `Option` that holds its
/// address.
pub(super) fn gives_address(symbol: &str) -> bool {
    declaration(symbol).is_some_and(address_option)
}

fn address_option(decl: &CDecl) -> bool {
    decl.result.name == "Option" && decl.result.pointers == 0
}

/// The C of a C function of the standard library that only reads a field
/// of the list `list`, as that read.
fn field_read(symbol: &str, list: &str) -> Option<String> {
    let count = member(list, ".count");
    match symbol {
        "Array_count" | "Dictionary_count" => Some(count),
        "Array_is_empty" | "Dictionary_is_empty" => Some(format!("({count} == 0)")),
        _ => None,
    }
}

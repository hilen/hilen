//! The C of a function whose body is `{ import C }`: a call of the C
//! function of the standard library, which gets each value in the form its
//! declaration takes.

use super::{
    Writer,
    emit::{CExpr, Effect, Frame, Node, declare, pointer},
    texts::VIEW,
    value::refused,
};
use crate::{
    ast::{ARRAY, DICTIONARY, HEAP, TEXT},
    cdecl::{CDecl, CParam, declaration},
    error::Error,
    typed::Type,
};

/// The types of C whose value owns a block of the heap. C takes one by
/// value when it takes it over, and by address when it reads or changes it.
const OWNERS: [&str; 4] = [TEXT, ARRAY, DICTIONARY, "math_function"];

impl Writer<'_> {
    pub(super) fn import_c(&mut self, at: usize, symbol: &str) -> Result<Vec<Node>, Error> {
        let function = self.function_at(at);
        let decl = declaration(symbol).ok_or_else(refused)?;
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
        let views: Vec<bool> = (0..locals.len())
            .map(|local| self.is_view(at, local))
            .collect();
        let args = self.c_args(decl, &locals, &views)?;
        let call = format!("{symbol}({})", args.join(", "));
        let changing = function.changing;
        let result = function.result;
        let mut f = Frame::new(names, usize::MAX);
        let given = if decl.result.is_void() {
            f.line(format!("{call};"));
            String::new()
        } else if decl.result.name == "Option" && decl.result.pointers == 0 {
            // An element comes as its address. A method that only reads
            // the list gives a copy of it, one that changes the list takes
            // it over.
            let address = f.temp("Option", "address", &call, false).text;
            self.addressed(&address, result, !changing, &mut f)?.text
        } else if changing && result != Type::Unit {
            f.temp(&self.c_type(result), "given", &call, false).text
        } else {
            call
        };
        if changing {
            let me = &locals[0].0;
            if result == Type::Unit {
                f.line(format!("return {me};"));
            } else {
                let pair = self.pair(at);
                f.line(format!("return ({pair}){{ {me}, {given} }};"));
            }
        } else if result != Type::Unit {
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

    /// The `Option` of the type `ty` from the `Option` of C at `address`,
    /// which holds the address of the value: a copy of the value with
    /// `copy`, else the value itself.
    fn addressed(
        &mut self,
        address: &str,
        ty: Type,
        copy: bool,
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
        let read = if copy {
            self.cloned(value, read, f)
        } else {
            read
        };
        let some = self.variant(ty, 0, &[read.text]);
        f.line(format!("{result} = {some};"));
        let there = f.close();
        f.open();
        let none = self.variant(ty, 1, &[]);
        f.line(format!("{result} = {none};"));
        let missing = f.close();
        f.nest(vec![
            (format!("if ({address}.tag == 0)"), there),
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
        views: &[bool],
    ) -> Result<Vec<String>, Error> {
        let element = match locals.first().map(|(_, ty)| *ty) {
            Some(Type::Array(at)) => Some(self.program.arrays[at]),
            _ => None,
        };
        let mut written = locals.iter().zip(views);
        let mut args = Vec::with_capacity(decl.params.len());
        let mut params = decl.params.iter();
        while let Some(CParam { ty, .. }) = params.next() {
            match ty.name.as_str() {
                "math_type" => {
                    let table = self.c_table(decl, locals)?;
                    args.push(format!("&{table}"));
                    continue;
                }
                "math_key_same" => {
                    args.push(self.same_helper(element.ok_or_else(refused)?));
                    continue;
                }
                "math_key_less" => {
                    args.push(self.order_helper(element.ok_or_else(refused)?));
                    continue;
                }
                // The function value goes as the closure behind it.
                "math_less" => {
                    let ((name, _), _) = written.next().ok_or_else(refused)?;
                    args.push(self.less_helper(element.ok_or_else(refused)?));
                    params.next();
                    args.push(format!("&{name}"));
                    continue;
                }
                _ => {}
            }
            let ((name, _), view) = written.next().ok_or_else(refused)?;
            // A text C only reads goes as its view. A value C reads or
            // changes gets the address of its place, and an element of any
            // type the address of its bytes, which for a view is a text
            // with no block.
            if ty.name == VIEW && ty.pointers == 0 {
                args.push(if *view {
                    name.clone()
                } else {
                    format!("{name}.view")
                });
            } else if ty.name == "void" && *view {
                args.push(format!("&(Text){{{name}, 0}}"));
            } else if (ty.pointers == 1 && OWNERS.contains(&ty.name.as_str())) || ty.name == "void"
            {
                args.push(format!("&{name}"));
            } else {
                args.push(name.clone());
            }
        }
        Ok(args)
    }

    /// The table a `math_type` of the call of `decl` reads: the one of
    /// what a list or a heap holds when C gets one first, else the one of
    /// the value C gets as `void *`.
    fn c_table(&mut self, decl: &CDecl, locals: &[(String, Type)]) -> Result<String, Error> {
        let values = decl
            .params
            .iter()
            .filter(|param| param.ty.name != "math_type");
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

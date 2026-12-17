use super::{Kind, MISSING, Node, Read, Tree};
use crate::{
    ast::{
        Body, CHandle, Case, Constant, Foreign, Function, Impl, Import, Named, Program, Struct,
        binding::{Binding, FieldDetails},
    },
    lexer::TokenKind,
    parser::heads::element_written,
};

impl Tree<'_> {
    fn field(&self, n: &Node, owner: &str) -> Read<Binding> {
        let name = self.word(n.token);
        let mut ty = self.ty(n.parts[0])?;
        let mut details = FieldDetails::default();
        let start = self.tokens[n.token].range.start;
        let mut lines = self.text[..start].rsplit('\n');
        if lines.next().is_some_and(|tail| tail.trim().is_empty()) {
            let mut docs: Vec<_> = lines.map_while(|line| line.trim().strip_prefix("//").map(str::trim)).collect();
            docs.reverse();
            details.description = docs.join(" ");
        }
        if ty.library.is_none() && ty.name == "Named" && !ty.args.is_empty() {
            if ty.args.len() != 1 { return Err(()); }
            details.named = true;
            ty = ty.args.remove(0);
        } else if ty.library.is_none() && ty.name == "Flag" && ty.args.is_empty() {
            details.named = true;
            details.flag = true;
            ty.name = "Bool".to_string();
        }
        if n.parts[1] != MISSING {
            let value = self.expr(n.parts[1])?;
            let whole = self.span(n.parts[2], n.end);
            details.spelling = self.text[whole.clone()].to_owned();
            details.default = Some(Constant {
                name: format!("{owner}.{name}"), pos: value.pos, ty: Some(ty.clone()), value, whole,
                last_line: self.tokens[n.end - 1].pos.line,
            });
        }
        let keep = details.named || details.default.is_some() || !details.description.is_empty();
        Ok(Binding {
            name, pos: self.pos(n.token), ty, mutable: false, lent: false, unnamed: false,
            details: keep.then(|| Box::new(details)),
        })
    }

    fn structure(&self, node: &Node) -> Read<Struct> {
        let name = self.word(node.token);
        let mut fields = Vec::new();
        let mut cases = Vec::new();
        for &id in &node.parts[2..] {
            let child = &self.nodes[id];
            if child.kind == Kind::Variant {
                cases.push(Case {
                    name: self.word(child.token), pos: self.pos(child.token), data: self.type_args(id)?,
                });
            } else {
                fields.push(self.field(child, &name)?);
            }
        }
        Ok(Struct {
            name, fields, cases, pos: self.pos(node.token), types: self.generics(node.parts[0])?,
            parent: self.optional_type(node.parts[1])?, whole: self.span(node.token, node.end),
            last_line: self.tokens[node.end - 1].pos.line,
        })
    }

    fn body(&self, id: usize) -> Read<Body> {
        let n = &self.nodes[id];
        match n.kind {
            Kind::ImportedBody => Ok(Body::ImportC),
            Kind::HiddenBody => {
                let mut takes = Vec::new();
                let mut mutates = Vec::new();
                let mut at = n.parts[0] + 1;
                while at < n.end - 1 {
                    if self.tokens[at].kind == TokenKind::Mut {
                        at += 1;
                        mutates.push(self.word(at));
                    } else {
                        takes.push(self.word(at));
                    }
                    at += 1;
                }
                Ok(Body::Hidden { changes: n.parts[0] != n.token + 1, takes, mutates })
            }
            _ => Ok(Body::Code(self.block(id)?)),
        }
    }

    fn function(&self, node: &Node) -> Read<Function> {
        let p = &node.parts;
        let (params, receiver) = self.params(p[2])?;
        let name = self.text[self.span(node.token, p[6])].to_owned();
        let function = Function {
            name, pos: self.pos(node.token), types: self.generics(p[1])?, params, receiver,
            result: self.optional_type(p[3])?, head: self.span(node.token, p[4]),
            whole: self.span(node.token, node.end), asynchronous: p[0] != MISSING,
            body: self.body(p[5])?, on_type: None,
        };
        Ok(if matches!(function.body, Body::Code(_)) { element_written(function) } else { function })
    }

    fn methods(&self, node: &Node) -> Read<Impl> {
        let target = self.named(node.token, node.parts[0], self.type_args(node.parts[1])?);
        let mut methods = Vec::new();
        let mut statics = Vec::new();
        for &index in &node.parts[2..] {
            let item = &self.nodes[index];
            let mut function = self.function(item)?;
            if item.kind == Kind::StaticMethod {
                function.on_type = Some(target.name.clone());
                statics.push(function);
            } else {
                methods.push(function);
            }
        }
        Ok(Impl { target, methods, statics })
    }

    fn foreign(&self, node: &Node, block: usize) -> Read<Function> {
        let constant = node.kind == Kind::ForeignConstant;
        let mut outs = Vec::new();
        let (start, params, result) = if constant {
            (node.token, Vec::new(), Some(self.ty(node.parts[0])?))
        } else {
            for &id in &self.nodes[node.parts[1]].parts {
                let param = &self.nodes[id];
                outs.push(param.kind != Kind::Anonymous && self.tokens[param.token + 1].kind == TokenKind::Arrow);
            }
            (node.parts[0], self.params(node.parts[1])?.0, self.optional_type(node.parts[2])?)
        };
        let head = self.span(start, node.end);
        Ok(Function {
            name: self.word(node.token), pos: self.pos(node.token), types: vec![], params, result,
            head: head.clone(), whole: head, asynchronous: false, receiver: None, on_type: None,
            body: Body::Foreign(Foreign { block, outs, constant }),
        })
    }

    fn imports(&self, node: &Node, program: &mut Program, base: usize) -> Read<()> {
        let library = self.library(node.parts[0]);
        let valid = |name: &str, extra: &str| !name.is_empty() && name.chars().all(|c| c.is_ascii_alphanumeric() || extra.contains(c));
        if library.as_ref().is_some_and(|name| !valid(name, "_-+.")) {
            return Err(());
        }
        let mut headers = Vec::new();
        let mut handles = Vec::new();
        let mut frees = None;
        for &id in &node.parts[1..] {
            let entry = &self.nodes[id];
            let at = entry.token;
            let pos = self.pos(at);
            match entry.kind {
                Kind::Header => {
                    let name = &self.text[self.tokens[at].range.end..self.tokens[entry.end - 1].range.start];
                    if !valid(name, "_-+./") { return Err(()); }
                    headers.push(name.to_owned());
                }
                Kind::Handle => {
                    let written = &self.text[self.span(at + 2, entry.end)];
                    let c_type = written.split_whitespace().collect::<Vec<_>>().join(" ");
                    if !valid(&c_type, " _*") { return Err(()); }
                    handles.push(CHandle { name: self.word(at), pos, c_type });
                }
                Kind::Frees => frees = Some(Named { name: self.word(at), pos, default: None }),
                Kind::Foreign | Kind::ForeignConstant => {
                    program.functions.push(self.foreign(entry, base + program.imports.len())?);
                }
                _ => return Err(()),
            }
        }
        program.imports.push(Import {
            library, headers, handles, frees, pos: self.pos(node.token), whole: self.span(node.token, node.end),
        });
        Ok(())
    }

    pub(super) fn item(&self, id: usize, program: &mut Program, base: usize) -> Read<()> {
        let node = &self.nodes[id];
        let at = node.token;
        let p = &node.parts;
        match node.kind {
            Kind::Structure | Kind::Enumeration => program.structs.push(self.structure(node)?),
            Kind::Function => program.functions.push(self.function(node)?),
            Kind::Methods => program.impls.push(self.methods(node)?),
            Kind::Constant => program.constants.push(Constant {
                name: self.word(at), pos: self.pos(at), ty: self.optional_type(p[0])?,
                value: self.expr(p[1])?, whole: self.span(at, node.end), last_line: self.tokens[node.end - 1].pos.line,
            }),
            Kind::Test => program.tests.push(Function {
                name: self.word(at), pos: self.pos(at), types: vec![], params: vec![],
                result: self.optional_type(p[1])?, head: self.span(p[0], p[2]), whole: self.span(p[0], node.end),
                asynchronous: false, on_type: None, receiver: None, body: self.body(p[3])?,
            }),
            Kind::ImportBlock => self.imports(node, program, base)?,
            _ => return Err(()),
        }
        Ok(())
    }
}

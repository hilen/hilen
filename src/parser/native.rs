mod expressions;
mod items;

use std::{ffi::c_void, ops::Range, slice::from_raw_parts};

use super::{Notes, types::{function_type, list_type, long_list_type}};
use crate::{
    ast::{ARRAY, DICTIONARY, List, Named, OPTION, PARAM, Program, Receiver, TypeName, binding::Binding},
    error::Pos,
    lexer::{Token, TokenKind},
};

include!(concat!(env!("OUT_DIR"), "/syntax.rs"));

type Read<T> = Result<T, ()>;
const MISSING: usize = usize::MAX;

#[repr(C)]
struct Input {
    word: *const u8,
    length: usize,
    start: usize,
    end: usize,
    line: usize,
    last_line: usize,
    kind: u8,
}

struct Node {
    kind: Kind,
    token: usize,
    end: usize,
    parts: Vec<usize>,
}

struct Tree<'a> {
    text: &'a str,
    tokens: &'a [Token],
    nodes: Vec<Node>,
}

unsafe extern "C" {
    fn hl_parse(
        tokens: *const Input,
        count: usize,
        context: *mut c_void,
        receive: unsafe extern "C" fn(*mut c_void, u8, i64, i64, *const i64, usize),
    ) -> bool;
}

unsafe extern "C" fn receive(
    context: *mut c_void,
    kind: u8,
    token: i64,
    end: i64,
    parts: *const i64,
    count: usize,
) {
    // Hilen owns the children until the callback returns.
    let nodes = unsafe { &mut *context.cast::<Vec<Node>>() };
    let children = if count == 0 { &[] } else { unsafe { from_raw_parts(parts, count) } };
    nodes.push(Node {
        kind: TAGS[usize::from(kind)],
        token: token as usize,
        end: end as usize,
        parts: children.iter().map(|&index| index as usize).collect(),
    });
}

fn input(token: &Token) -> Input {
    let kind = &token.kind;
    let word = match kind {
        TokenKind::Ident(word) => word.as_str(),
        _ => "",
    };
    Input {
        word: word.as_ptr(),
        length: word.len(),
        start: token.range.start,
        end: token.range.end,
        line: token.pos.line,
        last_line: token.last_line,
        kind: include!(concat!(env!("OUT_DIR"), "/token_ids.rs")),
    }
}

pub(super) fn parse(text: &str, tokens: &[Token], program: &mut Program) -> Option<Notes> {
    let input: Vec<_> = tokens.iter().map(input).collect();
    let mut nodes: Vec<Node> = Vec::new();
    // Both the token text and the destination live through this synchronous call.
    if !unsafe { hl_parse(input.as_ptr(), input.len(), (&raw mut nodes).cast(), receive) } {
        return None;
    }
    let tree = Tree { text, tokens, nodes };
    let mut next = Program::default();
    let mut notes = Notes::default();
    for node in &tree.nodes {
        let index = node.token;
        match node.kind {
            Kind::FunctionHead => notes.function_heads.push(index),
            Kind::OperatorName => notes.operator_names.push(index),
            Kind::TypeBracket => notes.type_brackets.push(index),
            Kind::ArmParen => notes.arm_parens.push(index),
            Kind::IndexBracket => notes.index_brackets.push(index),
            Kind::LambdaHead => notes.lambda_heads.push(index),
            Kind::HeaderToken => notes.header_tokens.push(index),
            Kind::Negation => notes.negations.push(index),
            Kind::Borrow => { next.lent.insert(tree.pos(index)); }
            _ => {}
        }
    }
    for &item in &tree.nodes.last()?.parts {
        tree.item(item, &mut next, program.imports.len()).ok()?;
    }
    program.structs.extend(next.structs);
    program.impls.extend(next.impls);
    program.functions.extend(next.functions);
    program.tests.extend(next.tests);
    program.constants.extend(next.constants);
    program.imports.extend(next.imports);
    program.lent.extend(next.lent);
    Some(notes)
}

impl Tree<'_> {
    fn pos(&self, index: usize) -> Pos {
        let mut pos = self.tokens[index].pos;
        if self.tokens[index].kind == TokenKind::GreaterEqual
            && self.nodes.iter().any(|node| node.kind == Kind::SplitEquals && node.token == index)
        {
            pos.column += 1;
        }
        pos
    }

    fn span(&self, start: usize, end: usize) -> Range<usize> {
        self.tokens[start].range.start..self.tokens[end - 1].range.end
    }

    fn word(&self, index: usize) -> String {
        match &self.tokens[index].kind {
            TokenKind::Ident(name) | TokenKind::Text(name) | TokenKind::TextStart(name)
            | TokenKind::TextMiddle(name) | TokenKind::TextEnd(name) => name.clone(),
            _ => self.text[self.tokens[index].range.clone()].to_owned(),
        }
    }

    fn library(&self, index: usize) -> Option<String> {
        (index != MISSING).then(|| self.word(index))
    }

    fn named(&self, id: usize, library: usize, args: Vec<TypeName>) -> TypeName {
        TypeName { name: self.word(id), library: self.library(library), args, pos: self.pos(id), list: None }
    }

    fn type_args(&self, group: usize) -> Read<Vec<TypeName>> {
        self.nodes[group].parts.iter().map(|&index| self.ty(index)).collect()
    }

    fn optional_type(&self, index: usize) -> Read<Option<TypeName>> {
        (index != MISSING).then(|| self.ty(index)).transpose()
    }

    fn ty(&self, index: usize) -> Read<TypeName> {
        let node = &self.nodes[index];
        let pos = self.pos(node.token);
        let p = &node.parts;
        Ok(match node.kind {
            Kind::TypeName | Kind::TypeOf => {
                let args = self.type_args(*p.last().ok_or(())?)?;
                let mut ty = self.named(node.token, p[0], args);
                if p.len() == 3 && p[1] != MISSING {
                    ty.name.push('.');
                    ty.name.push_str(&self.word(p[1]));
                }
                if ty.library.is_none() && matches!(ty.name.as_str(), ARRAY | DICTIONARY)
                    && (node.kind == Kind::TypeName || !ty.args.is_empty())
                {
                    return long_list_type(&ty.name, ty.args, pos).map_err(|_| ());
                }
                ty
            }
            Kind::TypeParameter => self.named(node.token, MISSING, Vec::new()),
            Kind::OptionalType => TypeName {
                library: None, name: OPTION.to_owned(), pos, args: vec![self.ty(p[0])?], list: None,
            },
            Kind::ArrayType => list_type(List::Array(Box::new(self.ty(p[0])?)), pos),
            Kind::DictionaryType => list_type(List::Dict(Box::new(self.ty(p[0])?), Box::new(self.ty(p[1])?)), pos),
            Kind::FunctionType => {
                let mut args = self.type_args(index)?;
                let result = args.pop().ok_or(())?;
                function_type(args, result, pos)
            }
            _ => return Err(()),
        })
    }

    fn generics(&self, group: usize) -> Read<Vec<Named>> {
        self.nodes[group].parts.iter().map(|&id| {
            let item = &self.nodes[id];
            Ok(Named {
                name: self.word(item.token),
                pos: self.pos(item.token),
                default: self.optional_type(item.parts[0])?,
            })
        }).collect()
    }

    fn params(&self, group: usize) -> Read<(Vec<Binding>, Option<Receiver>)> {
        let mut params = Vec::new();
        let mut receiver = None;
        for &id in &self.nodes[group].parts {
            let node = &self.nodes[id];
            let ty = self.ty(node.parts[0])?;
            let unnamed = node.kind == Kind::Anonymous;
            let mutable = !unnamed && node.parts[1] != node.token;
            let pos = if unnamed { ty.pos } else { self.pos(node.token) };
            if node.kind == Kind::Receiver {
                receiver = Some(Receiver { pos, ty, mutable });
            } else {
                params.push(Binding {
                    name: if unnamed { PARAM.to_string() } else { self.word(node.token) },
                    pos, ty, mutable, unnamed, details: None,
                    lent: !unnamed && self.tokens[node.parts[2] - 1].kind == TokenKind::Ampersand,
                });
            }
        }
        Ok((params, receiver))
    }
}

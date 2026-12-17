use std::collections::HashMap;

use crate::ast::{Block, Expr, ExprKind, PARAM, Piece, SECOND, Statement};

#[derive(Clone, Copy)]
enum Source<'a> {
    Value(&'a Expr),
    Step(&'a Statement),
    Body(&'a Block),
}

#[repr(C)]
struct Node {
    name: i64,
    first: i64,
    end: i64,
    parameters: i64,
    limit: i64,
}

unsafe extern "C" {
    fn hl_expression_reads(
        nodes: *const Node, count: usize, bindings: *const i64, length: usize,
        unique: bool, output: *mut i64,
    ) -> usize;
}

#[derive(Default)]
struct Tree<'a> {
    sources: Vec<Source<'a>>,
    bindings: Vec<i64>,
    names: Vec<&'a str>,
    indices: HashMap<&'a str, i64>,
}

impl<'a> Tree<'a> {
    fn id(&mut self, name: &'a str) -> i64 {
        *self.indices.entry(name).or_insert_with(|| {
            self.names.push(name);
            (self.names.len() - 1) as i64
        })
    }

    fn children(&mut self, source: Source<'a>) -> i64 {
        use Source::{Body, Step, Value};
        let nodes = &mut self.sources;
        match source {
            Body(block) => {
                nodes.extend(block.statements.iter().map(Step));
                nodes.extend(block.tail.as_deref().map(Value));
            }
            Step(statement) => match statement {
                Statement::Declare { value, .. } | Statement::Expr(value)
                | Statement::Drop { value, .. } => nodes.push(Value(value)),
                Statement::Assign { target, value, .. } | Statement::Update { target, value, .. } =>
                    nodes.extend([Value(target), Value(value)]),
                Statement::Guard { target, value, otherwise, .. } =>
                    nodes.extend([Value(target), Value(value), Body(otherwise)]),
                Statement::While { condition, body } => nodes.extend([Value(condition), Body(body)]),
                Statement::For { from, to, body, .. } => nodes.extend([Value(from), Value(to), Body(body)]),
                Statement::Each { list, body, .. } => nodes.extend([Value(list), Body(body)]),
                Statement::Return { value, .. } => nodes.extend(value.as_ref().map(Value)),
                Statement::Break(_) | Statement::Continue(_) => {}
            },
            Value(expr) => match &expr.kind {
                ExprKind::Variable(name) => return self.id(name),
                ExprKind::Call { name, args, .. } => {
                    nodes.extend(args.iter().map(Value));
                    return self.id(name);
                }
                ExprKind::Lambda(lambda) => {
                    nodes.push(Body(&lambda.body));
                    for param in &lambda.params {
                        let id = self.id(&param.name);
                        self.bindings.push(id);
                    }
                }
                ExprKind::Format(pieces) => {
                    for piece in pieces {
                        if let Piece::Value(value) = piece { nodes.push(Value(value)); }
                    }
                }
                ExprKind::Schedule { call: inner, .. } | ExprKind::Negate(inner)
                | ExprKind::Not(inner) | ExprKind::Try(inner) | ExprKind::Unwrap(inner)
                | ExprKind::Field { base: inner, .. } | ExprKind::Expect { condition: inner, .. } =>
                    nodes.push(Value(inner)),
                ExprKind::Binary { left, right, .. } | ExprKind::Logic { left, right, .. }
                | ExprKind::Shift { value: left, by: right, .. }
                | ExprKind::Index { base: left, index: right } => nodes.extend([Value(left), Value(right)]),
                ExprKind::Compare { first, links } => {
                    nodes.push(Value(first));
                    nodes.extend(links.iter().map(|link| Value(&link.right)));
                }
                ExprKind::Array(elements) => nodes.extend(elements.iter().map(Value)),
                ExprKind::Dict(entries) => {
                    for (key, value) in entries { nodes.extend([Value(key), Value(value)]); }
                }
                ExprKind::MethodCall { base, args, .. } => {
                    nodes.push(Value(base));
                    nodes.extend(args.iter().map(Value));
                }
                ExprKind::Literal { fields, .. } => nodes.extend(fields.iter().map(|field| Value(&field.value))),
                ExprKind::If { condition, then, otherwise } => {
                    nodes.extend([Value(condition), Body(then)]);
                    nodes.extend(otherwise.as_ref().map(Body));
                }
                ExprKind::Case { args, .. } => nodes.extend(args.iter().flatten().map(Value)),
                ExprKind::Match { value, arms, .. } => {
                    nodes.push(Value(value));
                    nodes.extend(arms.iter().map(|arm| Body(&arm.body)));
                }
                ExprKind::Number(_) | ExprKind::Whole(_) | ExprKind::Imaginary(_) | ExprKind::Byte(_)
                | ExprKind::Text(_) | ExprKind::Bool(_) | ExprKind::SelfValue | ExprKind::TypeOf(_)
                | ExprKind::Fresh { .. } => {}
            },
        }
        -1
    }
}

fn reads(source: Source<'_>, unique: bool) -> Vec<&str> {
    let mut tree = Tree::default();
    tree.sources.push(source);
    let mut nodes = Vec::new();
    while nodes.len() < tree.sources.len() {
        let first = tree.sources.len() as i64;
        let parameters = tree.bindings.len() as i64;
        let name = tree.children(tree.sources[nodes.len()]);
        nodes.push(Node {
            name, first, end: tree.sources.len() as i64, parameters, limit: tree.bindings.len() as i64,
        });
    }
    if tree.names.is_empty() { return Vec::new(); }
    let mut ids = vec![0; nodes.len()];
    let count = unsafe {
        hl_expression_reads(nodes.as_ptr(), nodes.len(), tree.bindings.as_ptr(),
            tree.bindings.len(), unique, ids.as_mut_ptr())
    };
    ids[..count].iter().map(|&id| tree.names[id as usize]).collect()
}

pub(in crate::check) fn names(expr: &Expr, second: bool) -> bool {
    let found = any_name(expr, &mut |name| name == PARAM || (second && name == SECOND));
    #[cfg(test)]
    assert_eq!(found, super::reference::names(expr, second));
    found
}

pub(in crate::check) fn read_names(expr: &Expr) -> Vec<String> {
    let found: Vec<_> = reads(Source::Value(expr), true).into_iter().map(str::to_owned).collect();
    #[cfg(test)]
    assert_eq!(found, super::reference::read_names(expr));
    found
}

pub(in crate::check) fn any_name(expr: &Expr, seen: &mut dyn FnMut(&str) -> bool) -> bool {
    reads(Source::Value(expr), false).into_iter().any(seen)
}

pub(in crate::check) fn statement_names(step: &Statement, seen: &mut dyn FnMut(&str) -> bool) -> bool {
    reads(Source::Step(step), false).into_iter().any(seen)
}

#[cfg(test)]
mod tests {
    use super::{Source, names, read_names, reads};
    use crate::{ast::Program, check::captures::reference, error::Origin, lexer::lex, parser::parse};

    #[test]
    fn expression_reads_keep_order_across_nested_parameters() {
        let source = r#"main {
    f = fn(a: I64) -> I64 {
        inner = fn(a: I64, b: I64) -> I64 { return a + b + outside }
        return inner(a, b) + outside
    }
    print([x: y x: z], obj.method(a, b))
    if ready { return f(a) } else { return other(b) }
}
"#;
        let mut program = Program::default();
        parse(source, lex(source, Origin::Program).unwrap(), &mut program).unwrap();
        let body = program.functions[0].body.code().unwrap();
        for step in &body.statements {
            let mut expected = Vec::new();
            reference::statement_names(step, &mut |name| {
                expected.push(name.to_owned());
                false
            });
            assert_eq!(reads(Source::Step(step), false), expected);
        }
        let crate::ast::Statement::Assign { value, .. } = &body.statements[0] else { panic!() };
        assert_eq!(read_names(value), ["inner", "outside", "b"]);
        assert!(!names(value, false));
        assert!(names(value, true));
        let tail = body.tail.as_ref().unwrap();
        assert_eq!(read_names(tail), ["ready", "f", "a", "other", "b"]);
    }
}

use crate::ast::{self, ExprKind as Source, PARAM, SECOND};

pub(in crate::check) fn names(expr: &ast::Expr, second: bool) -> bool {
    any_name(expr, &mut |name| {
        name == PARAM || (second && name == SECOND)
    })
}

pub(in crate::check) fn read_names(expr: &ast::Expr) -> Vec<String> {
    let mut found: Vec<String> = Vec::new();
    any_name(expr, &mut |name| {
        if !found.iter().any(|known| known == name) {
            found.push(name.to_string());
        }
        false
    });
    found
}

pub(in crate::check) fn any_name(expr: &ast::Expr, seen: &mut dyn FnMut(&str) -> bool) -> bool {
    let any = |values: &[ast::Expr], seen: &mut dyn FnMut(&str) -> bool| {
        values.iter().any(|value| any_name(value, seen))
    };
    match &expr.kind {
        Source::Number(_)
        | Source::Whole(_)
        | Source::Imaginary(_)
        | Source::Byte(_)
        | Source::Text(_)
        | Source::Bool(_)
        | Source::SelfValue
        | Source::TypeOf(_)
        | Source::Fresh { .. } => false,
        Source::Format(pieces) => pieces
            .iter()
            .any(|piece| matches!(piece, ast::Piece::Value(value) if any_name(value, seen))),
        Source::Variable(name) => seen(name),
        Source::Schedule { call: inner, .. }
        | Source::Negate(inner)
        | Source::Not(inner)
        | Source::Try(inner)
        | Source::Unwrap(inner)
        | Source::Expect {
            condition: inner, ..
        } => any_name(inner, seen),
        Source::Binary { left, right, .. } | Source::Logic { left, right, .. } => {
            any_name(left, seen) || any_name(right, seen)
        }
        Source::Shift { value, by, .. } => any_name(value, seen) || any_name(by, seen),
        Source::Compare { first, links } => {
            any_name(first, seen) || links.iter().any(|link| any_name(&link.right, seen))
        }
        Source::Call { name, args, .. } => seen(name) || any(args, seen),
        Source::Array(elements) => any(elements, seen),
        Source::Dict(entries) => entries
            .iter()
            .any(|(key, value)| any_name(key, seen) || any_name(value, seen)),
        Source::Index { base, index } => any_name(base, seen) || any_name(index, seen),
        Source::Field { base, .. } => any_name(base, seen),
        Source::MethodCall { base, args, .. } => any_name(base, seen) || any(args, seen),
        Source::Literal { fields, .. } => fields.iter().any(|field| any_name(&field.value, seen)),
        Source::If {
            condition,
            then,
            otherwise,
        } => {
            any_name(condition, seen)
                || block_names(then, seen)
                || otherwise
                    .as_ref()
                    .is_some_and(|block| block_names(block, seen))
        }
        Source::Case { args, .. } => args.as_ref().is_some_and(|args| any(args, seen)),
        Source::Match { value, arms, .. } => {
            any_name(value, seen) || arms.iter().any(|arm| block_names(&arm.body, seen))
        }
        Source::Lambda(lambda) => {
            let own = |name: &str| lambda.params.iter().any(|param| param.name == name);
            block_names(&lambda.body, &mut |name| !own(name) && seen(name))
        }
    }
}

fn block_names(block: &ast::Block, seen: &mut dyn FnMut(&str) -> bool) -> bool {
    let tail = block.tail.as_ref();
    block
        .statements
        .iter()
        .any(|statement| statement_names(statement, seen))
        || tail.is_some_and(|tail| any_name(tail, seen))
}

pub(in crate::check) fn statement_names(
    statement: &ast::Statement,
    seen: &mut dyn FnMut(&str) -> bool,
) -> bool {
    match statement {
        ast::Statement::Declare { value, .. }
        | ast::Statement::Expr(value)
        | ast::Statement::Drop { value, .. } => any_name(value, seen),
        ast::Statement::Assign { target, value, .. }
        | ast::Statement::Update { target, value, .. } => {
            any_name(target, seen) || any_name(value, seen)
        }
        ast::Statement::Guard {
            target,
            value,
            otherwise,
            ..
        } => any_name(target, seen) || any_name(value, seen) || block_names(otherwise, seen),
        ast::Statement::While { condition, body } => {
            any_name(condition, seen) || block_names(body, seen)
        }
        ast::Statement::For { from, to, body, .. } => {
            any_name(from, seen) || any_name(to, seen) || block_names(body, seen)
        }
        ast::Statement::Each { list, body, .. } => any_name(list, seen) || block_names(body, seen),
        ast::Statement::Return { value, .. } => {
            value.as_ref().is_some_and(|value| any_name(value, seen))
        }
        ast::Statement::Break(_) | ast::Statement::Continue(_) => false,
    }
}

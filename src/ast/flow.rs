use super::{Block, ExprKind, Statement};

impl Block {
    pub fn leaves(&self) -> bool {
        #[cfg(bootstrap)]
        return self.reference_leaves();
        #[cfg(not(bootstrap))]
        {
            let leaves = native::leaves(self);
            #[cfg(test)]
            assert_eq!(leaves, self.reference_leaves());
            leaves
        }
    }

    #[cfg(any(test, bootstrap))]
    fn reference_leaves(&self) -> bool {
        let value = match (&self.tail, self.statements.last()) {
            (Some(tail), _) => tail.as_ref(),
            (None, Some(Statement::Return { .. } | Statement::Break(_) | Statement::Continue(_))) => return true,
            (None, Some(Statement::Expr(value) | Statement::Drop { value, .. })) => value,
            _ => return false,
        };
        match &value.kind {
            ExprKind::Call { name, args, .. } => name == "exit" && args.len() == 1,
            ExprKind::If { then, otherwise: Some(other), .. } => then.reference_leaves() && other.reference_leaves(),
            ExprKind::Match { arms, .. } => !arms.is_empty() && arms.iter().all(|arm| arm.body.reference_leaves()),
            _ => false,
        }
    }
}

#[cfg(not(bootstrap))]
mod native {
    use super::{Block, ExprKind, Statement};

    #[repr(C)]
    #[derive(Default)]
    struct End {
        transfer: bool,
        exit_call: bool,
        arguments: i64,
        conditional: bool,
        branches: i64,
    }

    unsafe extern "C" {
        fn hl_all_paths_leave(ends: *const End, count: usize) -> bool;
    }

    fn describe<'a>(block: &'a Block, pending: &mut Vec<&'a Block>) -> End {
        let mut end = End::default();
        let value = match (&block.tail, block.statements.last()) {
            (Some(tail), _) => tail.as_ref(),
            (None, Some(Statement::Return { .. } | Statement::Break(_) | Statement::Continue(_))) => {
                end.transfer = true;
                return end;
            }
            (None, Some(Statement::Expr(value) | Statement::Drop { value, .. })) => value,
            _ => return end,
        };
        let before = pending.len();
        match &value.kind {
            ExprKind::Call { name, args, .. } => {
                end.exit_call = name == "exit";
                end.arguments = args.len() as i64;
            }
            ExprKind::If { then, otherwise, .. } => {
                end.conditional = true;
                pending.push(then);
                pending.extend(otherwise);
            }
            ExprKind::Match { arms, .. } => pending.extend(arms.iter().map(|arm| &arm.body)),
            _ => {}
        }
        end.branches = (pending.len() - before) as i64;
        end
    }

    pub(super) fn leaves(block: &Block) -> bool {
        let mut pending = Vec::new();
        let root = describe(block, &mut pending);
        if pending.is_empty() {
            return unsafe { hl_all_paths_leave(&root, 1) };
        }
        let mut ends = vec![root];
        while let Some(next) = pending.pop() {
            ends.push(describe(next, &mut pending));
        }
        unsafe { hl_all_paths_leave(ends.as_ptr(), ends.len()) }
    }
}

#[cfg(all(test, not(bootstrap)))]
#[test]
fn every_branch_must_leave() {
    use crate::{ast::Program, error::Origin, lexer::lex, parser::parse};
    for (body, expected) in [
        ("return", true),
        ("exit(1)", true),
        ("exit()", false),
        ("exit(1, 2)", false),
        ("if flag { return }", false),
        ("if flag { return } else { exit(0) }", true),
        ("if flag { return } else { print(1) }", false),
        ("x { Some(a) { return a } None { exit(1) } }", true),
        ("x { Some(a) { return a } None 0 }", false),
    ] {
        let source = format!("main {{ {body} }}");
        let mut program = Program::default();
        parse(&source, lex(&source, Origin::Program).unwrap(), &mut program).unwrap();
        assert_eq!(program.functions[0].body.code().unwrap().leaves(), expected, "{body}");
    }
}

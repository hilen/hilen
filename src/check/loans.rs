use std::collections::HashMap;

use super::{
    body::{Kind, Scope},
    branch::BranchRead,
    captures::{any_name, statement_names},
    ownership::take_element,
    places::meet,
};
use crate::{
    ast::{self, Block, ExprKind as Source, Statement},
    error::{Error, Pos},
    library::element_lookup,
    typed::{Expr, ExprKind, Place, Statement as Step, Type},
};

struct Loan {
    local: usize,
    root: usize,
    origin: Pos,
    depth: usize,
}

#[derive(Default)]
pub(super) struct Loans<'a> {
    pub(super) blocks: Vec<(&'a Block, usize)>,
    pub(super) branches: HashMap<Pos, BranchRead>,
    pub(super) branch_roots: Vec<(Pos, usize)>,
    pub(super) owned: Vec<Pos>,
    pub(super) retry: Option<Pos>,
    pub(super) initializer: Option<Pos>,
    pub(super) slices: HashMap<usize, Place>,
    active: Vec<Loan>,
    pub(super) arguments: Vec<usize>,
    pub(super) moved_elements: Vec<usize>,
}

impl Loans<'_> {
    pub(super) fn add(&mut self, local: usize, root: usize, origin: Pos) {
        self.active.push(Loan {
            local,
            root,
            origin,
            depth: self.blocks.len().saturating_sub(1),
        });
    }

    pub(super) fn bind(&mut self, local: usize, root: usize, origin: Pos) {
        self.active.push(Loan {
            local,
            root,
            origin,
            depth: self.blocks.len(),
        });
    }

    pub(super) fn source(&self, local: usize) -> Option<(usize, Pos)> {
        self.active
            .iter()
            .find(|loan| loan.local == local)
            .map(|loan| (loan.root, loan.origin))
    }

    pub(super) fn leave_closure(&mut self, floor: usize) {
        self.slices.retain(|local, _| *local < floor);
        self.active.retain(|loan| loan.local < floor);
        self.moved_elements.retain(|local| *local < floor);
    }

    pub(super) fn require_owner(&mut self, local: usize) {
        if !self.slices.contains_key(&local)
            && let Some((_, pos)) = self.source(local)
        {
            self.retry = Some(pos);
        }
    }
}

impl<'a> Scope<'a> {
    pub(super) fn initial(&mut self, value: &'a ast::Expr) -> Result<Expr, Error> {
        let outer = self.loans.initializer.replace(value.pos);
        let result = self.value(value);
        self.loans.initializer = outer;
        result
    }

    pub(super) fn stored_element(&mut self, value: Expr, pos: Pos) -> Result<Expr, Error> {
        let (element, moved) = match value.kind {
            ExprKind::Local(local) => (
                matches!(self.locals[local].kind, Kind::Element(_)),
                self.loans.moved_elements.contains(&local),
            ),
            _ => (false, false),
        };
        if take_element(
            self.is_slice(&value),
            self.tables.not_cloned(self.now(value.ty)).is_none(),
            element,
            self.loan_source(&value, pos).is_some(),
            moved,
        ) {
            return self.taken(value, pos);
        }
        Ok(value)
    }

    pub(super) fn lookup(&self, function: usize) -> bool {
        self.tables.signatures[function]
            .import_c
            .as_deref()
            .is_some_and(element_lookup)
    }

    pub(super) fn loan_source(&self, value: &Expr, pos: Pos) -> Option<usize> {
        if self.tables.moves(self.now(value.ty))
            && let Some(place) = self.slice_source(value)
        {
            return Some(place.local);
        }
        if self.loans.owned.contains(&pos)
            || !self.tables.moves(self.now(value.ty))
            || matches!(value.ty, Type::Heap(_))
        {
            return None;
        }
        let mut current = value;
        let mut access = false;
        loop {
            match &current.kind {
                ExprKind::Part { base, .. } | ExprKind::Unwrap { value: base, .. } => {
                    current = base
                }
                ExprKind::Element { base, .. } | ExprKind::Value { base, .. } => {
                    access = true;
                    current = base;
                }
                ExprKind::Call {
                    function,
                    args,
                    changed: None,
                } if self.lookup(*function) => {
                    access = true;
                    current = args.first()?;
                }
                ExprKind::Block(block) => {
                    let Step::Set { place, .. } = block.steps.first()? else {
                        return None;
                    };
                    let (root, origin) = self.loans.source(place.local)?;
                    return (origin == pos).then_some(root);
                }
                ExprKind::Local(local) => {
                    if self.waits(*local) {
                        return None;
                    }
                    if let Some((root, _)) = self.loans.source(*local) {
                        return Some(root);
                    }
                    return access.then_some(*local);
                }
                _ => return None,
            }
        }
    }

    pub(super) fn hold_argument(&mut self, value: &Expr, pos: Pos) {
        if let ExprKind::Borrowed(_, origin) = value.kind {
            for &(branch, local) in &self.loans.branch_roots {
                if branch == origin {
                    self.loans.arguments.push(local);
                }
            }
        }
        if let Some(root) = self.loan_source(value, pos) {
            self.loans.arguments.push(root);
        } else if let ExprKind::Local(local) = value.kind
            && self.tables.moves(self.now(value.ty))
        {
            self.loans.arguments.push(local);
        }
    }

    pub(super) fn borrow_conflict(&self, root: usize) -> Option<String> {
        self.conflict(root, None)
    }

    pub(super) fn conflict(&self, root: usize, target: Option<&Place>) -> Option<String> {
        if let Some((_, name)) = self.walked.iter().find(|(place, _)| place.local == root) {
            return Some(format!(
                "`{name}` is an array that a `for` loop walks and cannot move"
            ));
        }
        if self.loans.arguments.contains(&root) {
            return Some(format!(
                "`{}` is borrowed by an earlier argument",
                self.locals[root].name
            ));
        }
        for loan in &self.loans.active {
            if loan.root != root || !self.visible.contains(&loan.local) {
                continue;
            }
            if let Some(target) = target
                && let Some(source) = self.loans.slices.get(&loan.local)
                && !meet(source, target)
            {
                continue;
            }
            let name = self.locals[loan.local].name;
            let mut reads = |other: &str| other == name;
            let blocks = &self.loans.blocks;
            let needed = blocks
                .iter()
                .enumerate()
                .skip(loan.depth)
                .any(|(depth, (block, at))| {
                    let nested = depth + 1 < blocks.len();
                    let mut rest = &block.statements[*at..];
                    // An enclosing loop still needs reads from its next iteration.
                    if nested
                        && let Some(Statement::Expr(expr)) = rest.first()
                        && matches!(expr.kind, Source::If { .. } | Source::Match { .. })
                    {
                        rest = &rest[1..];
                    }
                    let tail = block.tail.as_ref().is_some_and(|tail| {
                        let inside = nested
                            && *at == block.statements.len()
                            && matches!(tail.kind, Source::If { .. } | Source::Match { .. });
                        !inside && any_name(tail, &mut reads)
                    });
                    tail || rest.iter().any(|line| statement_names(line, &mut reads))
                });
            if needed {
                let owner = self.locals[root].name;
                return Some(format!(
                    "`{owner}` is borrowed by `{name}` on line {}",
                    loan.origin.line
                ));
            }
        }
        None
    }
}

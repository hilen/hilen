use super::{ExpressionRule as Rule, TreeRule, Type};
use crate::{
    ast::{BinaryOp, Comparison, Logic},
    check::numbers::changed,
    typed::{BitOp, Expr, ExprKind},
};

#[derive(PartialEq)]
pub(in crate::check) struct Tree {
    pub root: TreeRule,
    pub ty: Type,
    convert_left: bool,
    convert_right: bool,
}

impl Tree {
    pub(in crate::check) fn unary(self, inner: Expr) -> Expr {
        let value = Box::new(inner);
        let kind = match self.root {
            TreeRule::Negative => ExprKind::Negate(value),
            TreeRule::Flip => ExprKind::Flip(value),
            TreeRule::Complement => ExprKind::Not(value),
            _ => unreachable!("invalid unary tree"),
        };
        Expr { kind, ty: self.ty }
    }

    pub(in crate::check) fn pair(self, left: Expr, right: Expr, arithmetic: Option<BinaryOp>) -> Expr {
        use TreeRule::*;
        let ty = self.ty;
        let left = Box::new(if self.convert_left { changed(left, ty) } else { left });
        let right = if self.convert_right { changed(right, ty) } else { right };
        let kind = match self.root {
            Binary => ExprKind::Binary { op: arithmetic.unwrap(), left, right: Box::new(right) },
            NotEqual => ExprKind::Compare {
                first: left, links: vec![(Comparison::NotEqual, right)], calls: Vec::new(),
            },
            Conjunction | Disjunction => ExprKind::Logic {
                op: if self.root == Conjunction { Logic::And } else { Logic::Or },
                left, right: Box::new(right),
            },
            other => {
                let op = match other {
                    BitAnd => BitOp::And,
                    BitOr => BitOp::Or,
                    BitXor => BitOp::Xor,
                    ShiftLeft => BitOp::ShiftLeft,
                    ShiftRight => BitOp::ShiftRight,
                    _ => unreachable!("invalid binary tree"),
                };
                ExprKind::Bits { op, left, right: Box::new(right) }
            }
        };
        Expr { kind, ty }
    }
}

pub(in crate::check) fn operator_tree(
    op: TreeRule, rule: Rule, left: (Type, Type), right: (Type, Type),
) -> Tree {
    #[cfg(any(test, bootstrap))]
    let expected = reference(op, rule, left, right);
    #[cfg(bootstrap)]
    return expected;
    #[cfg(not(bootstrap))]
    {
        let tree = native::build(op, rule, left, right);
        #[cfg(test)]
        assert!(tree == expected, "different tree for {op:?}, {rule:?}");
        tree
    }
}

#[cfg(any(test, bootstrap))]
fn reference(op: TreeRule, rule: Rule, left: (Type, Type), right: (Type, Type)) -> Tree {
    use TreeRule::*;
    let (a, b) = (left.1, right.1);
    let mut root = op;
    let ty = match op {
        Negative | ShiftLeft | ShiftRight => a,
        Complement if rule == Rule::Bitwise => { root = Flip; a }
        Binary => match rule {
            Rule::Infer if matches!(a, Type::Open(_)) => b,
            Rule::UseRight => b,
            Rule::NumbersDiffer => { root = Incompatible; a }
            _ => a,
        },
        _ if rule == Rule::Logical => {
            if op == Exclusive { root = NotEqual; }
            Type::Bool
        }
        _ => {
            root = match op {
                Conjunction => BitAnd,
                Disjunction => BitOr,
                Exclusive => BitXor,
                _ => unreachable!(),
            };
            match (a, b) {
                (Type::Open(_), other) => other,
                (first, Type::Open(_)) => first,
                _ => crate::number::common(a, b).unwrap_or_else(|| {
                    root = Incompatible;
                    a
                }),
            }
        }
    };
    let convert = |source: Type| matches!(root, Binary | BitAnd | BitOr | BitXor)
        && ty.is_number() && source.is_number() && source != ty;
    Tree { root, ty, convert_left: convert(left.0), convert_right: convert(right.0) }
}

#[cfg(not(bootstrap))]
mod native {
    use super::{Rule, Tree, TreeRule, Type, super::Operand};

    #[repr(C)]
    struct OperatorTree {
        root: u8,
        result: i64,
        convert_left: bool,
        convert_right: bool,
    }

    unsafe extern "C" {
        fn hilen_fn_compiler_operator_tree(
            op: TreeRule, rule: Rule, left: Operand, right: Operand,
            same: bool, left_number: bool, right_number: bool,
        ) -> OperatorTree;
    }

    pub(super) fn build(op: TreeRule, rule: Rule, left: (Type, Type), right: (Type, Type)) -> Tree {
        let (a, b) = (left.1, right.1);
        let node = unsafe {
            hilen_fn_compiler_operator_tree(
                op, rule, Operand::new(a, a.is_number()), Operand::new(b, b.is_number()),
                a == b, left.0.is_number(), right.0.is_number(),
            )
        };
        Tree {
            root: TreeRule::decode(node.root),
            ty: [a, b, Type::Bool][node.result as usize],
            convert_left: node.convert_left,
            convert_right: node.convert_right,
        }
    }
}

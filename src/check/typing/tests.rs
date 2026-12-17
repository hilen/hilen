use super::{ArgumentKind, CallForm, Operation, Type, argument, call, effects, expression, reference, template};
use crate::{meta::Meta, number::all};

#[test]
fn operator_and_conversion_rules_match() {
    use Operation::*;
    let mut types: Vec<_> = all().into_iter().map(|ty| (ty, true)).collect();
    types.extend([
        (Type::Open(0), false),
        (Type::Unknown, false),
        (Type::Bool, true),
        (Type::Text, true),
        (Type::Unit, true),
        (Type::Meta(Meta::Type), true),
        (Type::Array(0), true),
        (Type::Function(0), true),
        (Type::Struct(0), false),
        (Type::Struct(1), true),
        (Type::Struct(2), true),
        (Type::Heap(0), true),
    ]);
    for op in [Arithmetic, RangeEnds, Negate, Logic, Complement, Shift, Equality, Ordering, Convert, Optional, Assign, JoinBranches, WithoutElse] {
        for (i, &(left, a)) in types.iter().enumerate() {
            for (j, &(right, b)) in types.iter().enumerate() {
                for ordered in [false, true] {
                    assert_eq!(
                        expression(op, left, right, a, b, ordered),
                        reference::expression(op, left, right, a, b, ordered),
                        "{op:?} with operands {i}, {j}, ordered {ordered}"
                    );
                }
            }
        }
    }
}

#[test]
fn call_and_argument_rules_match() {
    for form in [CallForm::Explicit, CallForm::Bare, CallForm::Await, CallForm::TypeArguments] {
        for needed in 0..4 {
            for given in 0..4 {
                for void in [true, false] {
                    assert_eq!(call(form, needed, given, void), reference::call(form, needed, given, void));
                }
            }
        }
    }
    for mask in 0..64 {
        let [a, b, c, d, e, f] = [1, 2, 4, 8, 16, 32].map(|flag| mask & flag != 0);
        assert_eq!(effects(a, b, c, d, e, f), reference::effects(a, b, c, d, e, f));
        let (ty, kind) = if f {
            (Type::Function(0), ArgumentKind::FunctionValue)
        } else {
            (Type::Text, ArgumentKind::Ordinary)
        };
        assert_eq!(argument(ty, a, b, c, d, e), reference::argument(kind, a, b, c, d, e));
    }
    for kind in [ArgumentKind::Ordinary, ArgumentKind::OwnedHeap, ArgumentKind::WeakReference, ArgumentKind::GenericFunction] {
        for heap in [false, true] {
            for lent in [false, true] {
                assert_eq!(template(kind, heap, lent), reference::template(kind, heap, lent));
            }
        }
    }
}

#[test]
fn body_and_specialization_rules_match() {
    for bits in 0_u16..256 {
        let [a, b, c, d, e, f, g, h] = std::array::from_fn(|i| bits & (1 << i) != 0);
        super::BodyResult {
            lambda: a, written: b, returned: c, exits: d, tail: e, same: f, widens: g, empty: h,
        }.decide();
        super::ReturnSite {
            constant: a, lambda: b, head: c, written: d, empty: e, value: f,
        }.decide();
        super::Specialization {
            complete: a, from_values: b, trying: c, pending: d, written: e, own: f, given: g,
        }.decide();
        super::ValueUse { expected: a, fits: b, empty: c, lending: d, literal: e }.decide();
        super::FieldContext { filled: a, callable: b, unknown: c }.decide();
        super::ListContext { empty: a, expected: b, known: c, unknown: d }.decide();
    }
}

#[test]
fn branch_results_match_for_exits_and_unsettled_values() {
    let tables = super::Tables::new(&crate::check::World::PROGRAM);
    let values = [Type::Unit, Type::Bool, Type::Text, Type::Unknown, Type::Open(0), Type::Real];
    for first in values {
        for second in values {
            for bits in 0..8 {
                tables.branch_rule(first, second, bits & 1 != 0, bits & 2 != 0, bits & 4 != 0);
            }
        }
    }
}

#[test]
fn operator_trees_match_for_numeric_conversions_and_open_literals() {
    use super::{ExpressionRule as Rule, TreeRule, operator_tree};
    let mut types: Vec<_> = all().into_iter().collect();
    types.extend([Type::Open(0), Type::Open(1), Type::Bool, Type::Unknown]);
    for &a in &types {
        for &b in &types {
            let rule = |op| reference::expression(op, a, b, a.is_number(), b.is_number(), false);
            let (left, right) = ((a, a), (b, b));
            let arithmetic = rule(Operation::Arithmetic);
            if matches!(arithmetic, Rule::UseLeft | Rule::UseRight | Rule::NumbersDiffer | Rule::Infer) {
                operator_tree(TreeRule::Binary, arithmetic, left, right);
            }
            for op in [TreeRule::Conjunction, TreeRule::Disjunction, TreeRule::Exclusive] {
                operator_tree(op, rule(Operation::Logic), left, right);
            }
            if rule(Operation::Shift) == Rule::Accept {
                for op in [TreeRule::ShiftLeft, TreeRule::ShiftRight] {
                    operator_tree(op, Rule::Accept, left, right);
                }
            }
        }
        let input = (a, a);
        operator_tree(TreeRule::Negative, Rule::Accept, input, input);
        let rule = reference::expression(Operation::Complement, a, a, true, true, false);
        operator_tree(TreeRule::Complement, rule, input, input);
        if a.is_number() {
            operator_tree(TreeRule::Binary, Rule::Infer, (Type::Open(0), a), input);
            operator_tree(TreeRule::Binary, Rule::Infer, input, (Type::Open(1), a));
        }
    }
}

#[test]
fn comparison_overloads_match_for_missing_and_delayed_calls() {
    for bits in 0..32 {
        super::ComparisonUse {
            equality: bits & 1 != 0,
            pending: bits & 2 != 0,
            missing: bits & 4 != 0,
            holds_list: bits & 8 != 0,
            wrong_result: bits & 16 != 0,
        }.decide();
    }
}

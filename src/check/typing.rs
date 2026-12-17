use super::{Tables, template::Pattern};
use crate::{ast::Overload, typed::Type};

include!(concat!(env!("OUT_DIR"), "/typing.rs"));

#[cfg(any(test, bootstrap))]
mod reference;
#[cfg(all(test, not(bootstrap)))]
mod tests;

#[cfg(not(bootstrap))]
#[repr(C)]
struct Operand {
    kind: OperandKind,
    known: bool,
    bits: i64,
}

#[cfg(not(bootstrap))]
impl Operand {
    fn new(ty: Type, known: bool) -> Self {
        use OperandKind::*;
        let (kind, bits) = match ty {
            Type::Open(_) => (OpenNumber, 0),
            Type::Whole(whole) => (if whole.signed { Signed } else { Unsigned }, i64::from(whole.bits)),
            Type::Real => (Floating, 64),
            Type::Float32 => (Floating, 32),
            Type::Bool => (Boolean, 0),
            Type::Text => (StringValue, 0),
            Type::Struct(_) => (Structure, 0),
            Type::Meta(_) => (Reflection, 0),
            Type::Unit => (VoidValue, 0),
            Type::Unknown => (UnknownValue, 0),
            _ => (Other, 0),
        };
        Self { kind, known, bits }
    }
}

#[cfg(not(bootstrap))]
unsafe extern "C" {
    fn hilen_fn_compiler_expression_rule(
        op: Operation, left: Operand, right: Operand, same: bool, ordered: bool,
    ) -> u8;
    fn hilen_fn_compiler_call_rule(form: CallForm, needed: i64, given: i64, no_result: bool) -> u8;
    fn hilen_fn_compiler_call_effects(
        deferred: bool, mutates: bool, changes: bool, reflection: bool, known: bool, trying: bool,
    ) -> u8;
    fn hilen_fn_compiler_template_argument(kind: ArgumentKind, heap: bool, lent: bool) -> u8;
    fn hilen_fn_compiler_argument_rule(
        kind: ArgumentKind, takes: bool, mutates: bool, lent: bool, moves: bool, named: bool,
    ) -> u8;
}

impl Tables<'_> {
    pub(super) fn expression_rule(&self, op: Operation, left: Type, right: Type) -> ExpressionRule {
        let ordered = op == Operation::Ordering && matches!(left, Type::Struct(_))
            && self.has_overload(Overload::Less, left);
        expression(op, left, right, self.settled(left), self.settled(right), ordered)
    }
}

fn expression(
    op: Operation, left: Type, right: Type, left_known: bool, right_known: bool, ordered: bool,
) -> ExpressionRule {
    #[cfg(bootstrap)]
    return reference::expression(op, left, right, left_known, right_known, ordered);
    #[cfg(not(bootstrap))]
    ExpressionRule::decode(unsafe {
        hilen_fn_compiler_expression_rule(
            op, Operand::new(left, left_known), Operand::new(right, right_known), left == right, ordered,
        )
    })
}

pub(super) fn call(form: CallForm, needed: usize, given: usize, no_result: bool) -> CallRule {
    #[cfg(bootstrap)]
    return reference::call(form, needed, given, no_result);
    #[cfg(not(bootstrap))]
    CallRule::decode(unsafe { hilen_fn_compiler_call_rule(form, needed as i64, given as i64, no_result) })
}

pub(super) fn effects(
    deferred: bool, mutates: bool, changes: bool, reflection: bool, known: bool, trying: bool,
) -> CallRule {
    #[cfg(bootstrap)]
    return reference::effects(deferred, mutates, changes, reflection, known, trying);
    #[cfg(not(bootstrap))]
    CallRule::decode(unsafe { hilen_fn_compiler_call_effects(deferred, mutates, changes, reflection, known, trying) })
}

pub(super) fn template_argument(pattern: &Pattern, heap: bool, lent: bool) -> ArgumentRule {
    let kind = match pattern {
        Pattern::Function(..) if pattern.any() => ArgumentKind::GenericFunction,
        Pattern::Heap(_) => ArgumentKind::OwnedHeap,
        Pattern::Weak(_) => ArgumentKind::WeakReference,
        _ => ArgumentKind::Ordinary,
    };
    template(kind, heap, lent)
}

fn template(kind: ArgumentKind, heap: bool, lent: bool) -> ArgumentRule {
    #[cfg(bootstrap)]
    return reference::template(kind, heap, lent);
    #[cfg(not(bootstrap))]
    ArgumentRule::decode(unsafe { hilen_fn_compiler_template_argument(kind, heap, lent) })
}

pub(super) fn argument(
    ty: Type, takes: bool, mutates: bool, lent: bool, moves: bool, named: bool,
) -> ArgumentRule {
    let kind = if matches!(ty, Type::Function(_)) { ArgumentKind::FunctionValue } else { ArgumentKind::Ordinary };
    #[cfg(bootstrap)]
    return reference::argument(kind, takes, mutates, lent, moves, named);
    #[cfg(not(bootstrap))]
    ArgumentRule::decode(unsafe { hilen_fn_compiler_argument_rule(kind, takes, mutates, lent, moves, named) })
}

macro_rules! decision {
    ($input:ident, $output:ident, $native:ident, [$($field:ident),+], $reference:expr) => {
        pub(super) struct $input {
            $(pub(super) $field: bool,)+
        }

        impl $input {
            pub(super) fn decide(self) -> $output {
                let Self { $($field),+ } = self;
                #[cfg(any(test, bootstrap))]
                let expected = $reference;
                #[cfg(bootstrap)]
                return expected;
                #[cfg(not(bootstrap))]
                {
                    unsafe extern "C" {
                        fn $native($($field: bool),+) -> u8;
                    }
                    let actual = $output::decode(unsafe { $native($($field),+) });
                    #[cfg(test)]
                    assert_eq!(actual, expected, "{}", stringify!($input));
                    actual
                }
            }
        }
    };
}

decision!(BodyResult, BodyRule, hilen_fn_compiler_body_result,
    [lambda, written, returned, exits, tail, same, widens, empty],
    match (written, returned) {
        (true, _) if lambda || exits || same => BodyRule::Written,
        (true, _) if widens => BodyRule::Widen,
        (true, _) if !tail => BodyRule::MissingTail,
        (true, _) if empty => BodyRule::VoidTail,
        (true, _) => BodyRule::WrongTail,
        (false, false) => BodyRule::Tail,
        (false, true) if lambda && tail => BodyRule::Tail,
        (false, true) if lambda || exits || same => BodyRule::Returned,
        _ => BodyRule::Conflict,
    }
);

decision!(ReturnSite, ReturnRule, hilen_fn_compiler_return_rule,
    [constant, lambda, head, written, empty, value],
    match (value, written) {
        _ if constant => ReturnRule::Outside,
        _ if lambda && !head => ReturnRule::Headless,
        (false, true) if !empty => ReturnRule::Required,
        (false, _) => ReturnRule::Bare,
        (true, true) => ReturnRule::Typed,
        (true, false) => ReturnRule::Infer,
    }
);

decision!(Specialization, CopyRule, hilen_fn_compiler_copy_rule,
    [complete, from_values, trying, pending, written, own, given],
    match complete {
        false if trying || from_values || pending => CopyRule::Wait,
        false => CopyRule::Missing,
        true if !written && own && given => CopyRule::Infer,
        true => CopyRule::Specialize,
    }
);

decision!(ListContext, ListRule, hilen_fn_compiler_list_rule,
    [empty, expected, known, unknown],
    match (empty, expected) {
        (true, true) => ListRule::Context,
        (true, false) if unknown => ListRule::Wait,
        (true, false) => ListRule::Missing,
        (false, true) if known => ListRule::Context,
        _ => ListRule::First,
    }
);

decision!(ValueUse, ValueRule, hilen_fn_compiler_value_rule,
    [expected, fits, empty, lending, literal],
    match (expected, fits) {
        (true, true) if !lending || literal => ValueRule::Take,
        (true, true) => ValueRule::Read,
        _ if empty => ValueRule::VoidCall,
        (true, false) => ValueRule::WrongType,
        _ => ValueRule::Read,
    }
);

mod messages;
#[cfg(not(bootstrap))]
pub(super) use messages::case_problem;

impl Tables<'_> {
    pub(super) fn branch_rule(
        &self, first: Type, second: Type, first_leaves: bool, second_leaves: bool, trying: bool,
    ) -> ExpressionRule {
        let joined = self.expression_rule(Operation::JoinBranches, first, second);
        #[cfg(any(test, bootstrap))]
        let expected = match joined {
            _ if first_leaves => ExpressionRule::UseRight,
            _ if second_leaves => ExpressionRule::UseLeft,
            ExpressionRule::TypesDiffer if trying => ExpressionRule::Wait,
            rule => rule,
        };
        #[cfg(bootstrap)]
        return expected;
        #[cfg(not(bootstrap))]
        {
            unsafe extern "C" {
                fn hilen_fn_compiler_branch_rule(
                    joined: ExpressionRule, first_leaves: bool, second_leaves: bool, trying: bool,
                ) -> u8;
            }
            let rule = ExpressionRule::decode(unsafe {
                hilen_fn_compiler_branch_rule(joined, first_leaves, second_leaves, trying)
            });
            #[cfg(test)]
            assert_eq!(rule, expected);
            rule
        }
    }
}

decision!(FieldContext, FieldRule, hilen_fn_compiler_field_rule,
    [filled, callable, unknown],
    match (filled, callable, unknown) {
        (true, _, _) => FieldRule::Written,
        (false, true, _) => FieldRule::Delay,
        (false, false, true) => FieldRule::Unknown,
        _ => FieldRule::Infer,
    }
);

decision!(ComparisonUse, ComparisonRule, hilen_fn_compiler_comparison_rule,
    [equality, pending, missing, holds_list, wrong_result],
    match (pending, missing, equality) {
        (true, _, _) => ComparisonRule::Wait,
        (_, true, false) => ComparisonRule::NoOrder,
        (_, true, true) if holds_list => ComparisonRule::ListField,
        (_, true, true) => ComparisonRule::BuiltIn,
        _ if wrong_result => ComparisonRule::WrongResult,
        _ => ComparisonRule::Call,
    }
);

mod tree;
pub(super) use tree::operator_tree;

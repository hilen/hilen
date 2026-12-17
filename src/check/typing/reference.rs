use super::{ArgumentKind, ArgumentRule, CallForm, CallRule, ExpressionRule, Operation, Type};
use crate::number::fits;

pub(super) fn expression(
    op: Operation, left: Type, right: Type, left_known: bool, right_known: bool, ordered: bool,
) -> ExpressionRule {
    use ExpressionRule::*;
    let open = |ty| matches!(ty, Type::Open(_));
    let bits = |ty| matches!(ty, Type::Whole(_) | Type::Open(_));
    let number = |ty: Type| ty.is_number() || open(ty);
    let same = left == right || !left_known || !right_known;
    match op {
        Operation::RangeEnds => {
            if left_known && !number(left) { return InvalidLeft; }
            if right_known && !number(right) { return InvalidRight; }
            if left == Type::Unknown || right == Type::Unknown { return Wait; }
            if open(left) || open(right) { return Infer; }
            match crate::number::common(left, right) {
                Some(ty) if ty == left => UseLeft,
                Some(_) => UseRight,
                None => NumbersDiffer,
            }
        }
        Operation::Negate => match left {
            Type::Whole(n) if !n.signed => Reject,
            _ if number(left) => Accept,
            _ if !left_known => Wait,
            _ => Overload,
        },
        Operation::Complement if bits(left) => Bitwise,
        Operation::Logic if bits(left) && bits(right) => Bitwise,
        Operation::Complement | Operation::Logic => Logical,
        Operation::Shift if left_known && !bits(left) => InvalidLeft,
        Operation::Shift if right_known && !bits(right) => InvalidRight,
        Operation::Shift => Accept,
        Operation::Convert if !left_known || left == right => Accept,
        Operation::Convert if left.is_number() => Widen,
        Operation::Convert => Reject,
        Operation::Optional if !right_known => Reject,
        Operation::Optional if open(left) && right.is_number() => Infer,
        Operation::Optional if !left_known => Reject,
        Operation::WithoutElse if matches!(left, Type::Unit | Type::Unknown) => Accept,
        Operation::WithoutElse => Reject,
        Operation::JoinBranches if open(left) || open(right) => Infer,
        Operation::JoinBranches if !same => TypesDiffer,
        Operation::JoinBranches if left == Type::Unknown => UseRight,
        Operation::JoinBranches => UseLeft,
        Operation::Assign if open(left) || open(right) => Infer,
        Operation::Assign | Operation::Optional if same => Accept,
        Operation::Assign | Operation::Optional => {
            if left.is_number() && right.is_number() && fits(left, right) { Widen } else { Reject }
        }
        _ if number(left) && number(right) => {
            if open(left) || open(right) { Infer }
            else if fits(left, right) { UseRight }
            else if fits(right, left) { UseLeft }
            else { NumbersDiffer }
        }
        Operation::Arithmetic if !left_known || !right_known => Wait,
        Operation::Arithmetic => Overload,
        Operation::Ordering if matches!(left, Type::Struct(_)) && !ordered => NoOrder,
        Operation::Ordering if matches!(left, Type::Text | Type::Struct(_)) => {
            if same { Accept } else { TypesDiffer }
        }
        Operation::Ordering if right == Type::Text && !left_known => Accept,
        Operation::Ordering if left_known && !left.is_number() => InvalidLeft,
        Operation::Ordering if right_known && !right.is_number() => InvalidRight,
        Operation::Ordering => Accept,
        Operation::Equality if left_known && !left.is_number()
            && !matches!(left, Type::Bool | Type::Text | Type::Meta(_) | Type::Struct(_)) => NoEquality,
        Operation::Equality if !same => TypesDiffer,
        Operation::Equality => Accept,
    }
}

pub(super) fn call(form: CallForm, needed: usize, given: usize, no_result: bool) -> CallRule {
    match form {
        CallForm::TypeArguments if needed == 0 => CallRule::NoTypeParameters,
        _ if needed != given => CallRule::WrongCount,
        CallForm::Bare if no_result => CallRule::NeedsParentheses,
        _ => CallRule::Accept,
    }
}

pub(super) fn effects(
    deferred: bool, mutates: bool, changes: bool, reflection: bool, known: bool, trying: bool,
) -> CallRule {
    if reflection && !trying {
        return if known { CallRule::UnknownBody } else { CallRule::UnknownArguments };
    }
    if deferred && mutates { return CallRule::MutableDeferred; }
    if deferred && changes { return CallRule::ChangedReceiver; }
    CallRule::Accept
}

pub(super) fn template(kind: ArgumentKind, heap: bool, lent: bool) -> ArgumentRule {
    match kind {
        ArgumentKind::GenericFunction => ArgumentRule::Delay,
        ArgumentKind::OwnedHeap if !lent => ArgumentRule::Take,
        ArgumentKind::WeakReference if heap => ArgumentRule::Weaken,
        _ => ArgumentRule::Read,
    }
}

pub(super) fn argument(
    kind: ArgumentKind, takes: bool, mutates: bool, lent: bool, moves: bool, named: bool,
) -> ArgumentRule {
    if takes && lent { return ArgumentRule::RefuseLoan; }
    if !mutates && !takes && moves && kind != ArgumentKind::FunctionValue && named {
        return ArgumentRule::NoteLoan;
    }
    ArgumentRule::Read
}

use super::{LocalRole, Move, MoveRule};

pub(super) fn move_rule(
    role: LocalRole,
    local: usize,
    floor: Option<usize>,
    changes: bool,
    heap: bool,
    array: bool,
    dropping: bool,
) -> MoveRule {
    if dropping {
        return match role {
            LocalRole::Owned => MoveRule::Allow,
            LocalRole::Parameter if floor.is_none() => MoveRule::TakeParameter,
            _ => MoveRule::Borrowed,
        };
    }
    if matches!(role, LocalRole::ParameterPart | LocalRole::ReceiverPart)
        && floor.is_none()
        && !heap
    {
        return if role == LocalRole::ReceiverPart && changes {
            MoveRule::ChangedPart
        } else {
            MoveRule::TakeParameter
        };
    }
    if floor.is_some_and(|floor| local < floor) {
        return MoveRule::Captured;
    }
    match role {
        LocalRole::Owned => MoveRule::Allow,
        LocalRole::Receiver if changes => MoveRule::ChangedSelf,
        LocalRole::Parameter | LocalRole::Receiver if floor.is_none() && (!heap || array) => {
            MoveRule::TakeParameter
        }
        _ => MoveRule::Borrowed,
    }
}

pub(super) fn joined(before: &[Move], ends: &[Vec<Move>]) -> Vec<Move> {
    if ends.is_empty() {
        return before.to_vec();
    }
    let mut joined = Vec::new();
    for &(local, pos) in ends.iter().flatten() {
        if !joined.iter().any(|&(known, _)| known == local) {
            joined.push((local, pos));
        }
    }
    joined
}

pub(super) fn moved_elsewhere(
    before: &[Move], declared: usize, ends: &[Vec<Move>], end: &[Move],
) -> Vec<usize> {
    let has = |moves: &[Move], local| moves.iter().any(|&(known, _)| known == local);
    let mut found = Vec::new();
    for &(local, _) in ends.iter().flatten() {
        if local < declared && !has(before, local) && !has(end, local) && !found.contains(&local) {
            found.push(local);
        }
    }
    found
}

use super::{
    body::{Kind, Scope},
    typing::{LocalRole, MoveRule},
};
use crate::{error::Pos, typed::Type};

#[cfg(not(bootstrap))]
mod native;
#[cfg(any(test, bootstrap))]
mod reference;
#[cfg(all(test, not(bootstrap)))]
mod tests;

impl Scope<'_> {
    pub(super) fn move_rule(&self, local: usize, ty: Type, dropping: bool) -> MoveRule {
        let (role, owner) = match self.locals[local].kind {
            Kind::Variable | Kind::Taken => (LocalRole::Owned, None),
            Kind::Parameter => (LocalRole::Parameter, Some(ty)),
            Kind::SelfValue => (LocalRole::Receiver, Some(ty)),
            Kind::Lent(Some(base)) => {
                let source = &self.locals[base];
                match source.kind {
                    Kind::Parameter => (LocalRole::ParameterPart, Some(self.now(source.ty))),
                    Kind::SelfValue => (LocalRole::ReceiverPart, Some(self.now(source.ty))),
                    _ => (LocalRole::Borrowed, None),
                }
            }
            _ => (LocalRole::Borrowed, None),
        };
        let heap = !dropping && self.floor.is_none() && owner.is_some_and(|ty| self.tables.holds_heap(ty));
        move_rule(
            role,
            local,
            self.floor,
            self.changes.is_some(),
            heap,
            matches!(ty, Type::Array(_)),
            dropping,
        )
    }
}

fn move_rule(
    role: LocalRole,
    local: usize,
    floor: Option<usize>,
    changes: bool,
    heap: bool,
    array: bool,
    dropping: bool,
) -> MoveRule {
    #[cfg(any(test, bootstrap))]
    let expected = reference::move_rule(role, local, floor, changes, heap, array, dropping);
    #[cfg(bootstrap)]
    return expected;
    #[cfg(not(bootstrap))]
    {
        unsafe extern "C" {
            fn hilen_fn_compiler_move_rule(
                role: LocalRole, local: i64, floor: i64, changes: bool, heap: bool, array: bool, dropping: bool,
            ) -> u8;
        }
        let rule = MoveRule::decode(unsafe {
            hilen_fn_compiler_move_rule(
                role, local as i64, floor.map_or(-1, |at| at as i64), changes, heap, array, dropping,
            )
        });
        #[cfg(test)]
        assert_eq!(rule, expected, "{role:?} {local} {floor:?} {changes} {heap} {array} {dropping}");
        rule
    }
}

pub(super) fn take_element(
    slice: bool, copyable: bool, element: bool, borrowed: bool, moved: bool,
) -> bool {
    #[cfg(any(test, bootstrap))]
    let expected = slice || !copyable || element || borrowed || moved;
    #[cfg(bootstrap)]
    return expected;
    #[cfg(not(bootstrap))]
    {
        unsafe extern "C" {
            fn hilen_fn_compiler_take_element(
                slice: bool, copyable: bool, element: bool, borrowed: bool, moved: bool,
            ) -> bool;
        }
        let take = unsafe { hilen_fn_compiler_take_element(slice, copyable, element, borrowed, moved) };
        #[cfg(test)]
        assert_eq!(take, expected);
        take
    }
}

type Move = (usize, Pos);

pub(super) fn joined(before: &[Move], ends: Vec<Vec<Move>>) -> Vec<Move> {
    #[cfg(any(test, bootstrap))]
    let expected = reference::joined(before, &ends);
    #[cfg(bootstrap)]
    return expected;
    #[cfg(not(bootstrap))]
    {
        let joined = if ends.is_empty() {
            before.to_vec()
        } else {
            native::selected(&ends, &[], &[], None, |item| item)
        };
        #[cfg(test)]
        assert_eq!(joined, expected);
        joined
    }
}

pub(super) fn moved_elsewhere(
    before: &[Move], declared: usize, ends: &[Vec<Move>], end: &[Move],
) -> Vec<usize> {
    #[cfg(any(test, bootstrap))]
    let expected = reference::moved_elsewhere(before, declared, ends, end);
    #[cfg(bootstrap)]
    return expected;
    #[cfg(not(bootstrap))]
    {
        let missing = native::selected(ends, before, end, Some(declared), |(local, _)| local);
        #[cfg(test)]
        assert_eq!(missing, expected);
        missing
    }
}

pub(super) fn loop_move(outer: usize, before: &[Move], after: &[Move], leaves: bool) -> Option<Move> {
    #[cfg(any(test, bootstrap))]
    let expected = after.iter().copied().find(|(local, _)| {
        !leaves && *local < outer && !before.iter().any(|(known, _)| known == local)
    });
    #[cfg(bootstrap)]
    return expected;
    #[cfg(not(bootstrap))]
    {
        let found = native::loop_move(outer, before, after, leaves);
        #[cfg(test)]
        assert_eq!(found, expected);
        found
    }
}

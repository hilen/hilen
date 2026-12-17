use super::Type;
use crate::number::Whole;

#[derive(Clone, Copy)]
enum Slot {
    /// No use settled the number. One with a `.` is no whole number.
    Free {
        dotted: bool,
    },
    /// It is one number with the open number of this number.
    Same(u32),
    Is(Type),
}

#[derive(Default)]
pub(super) struct Slots {
    slots: Vec<Slot>,
}

pub(super) fn alone(dotted: bool) -> Type {
    if dotted {
        Type::Real
    } else {
        Type::Whole(Whole::I64)
    }
}

impl Slots {
    /// A new open number that stands for no written one.
    pub(super) fn free(&mut self, dotted: bool) -> u32 {
        let number = u32::try_from(self.slots.len()).unwrap_or(u32::MAX);
        self.slots.push(Slot::Free { dotted });
        number
    }

    fn root(&self, mut number: u32) -> u32 {
        while let Some(Slot::Same(next)) = self.slots.get(number as usize) {
            number = *next;
        }
        number
    }

    fn slot(&self, number: u32) -> Slot {
        let root = self.root(number) as usize;
        self.slots
            .get(root)
            .copied()
            .unwrap_or(Slot::Free { dotted: false })
    }

    /// Gives the number its type, when no use did so far. A number with
    /// a `.` takes no whole type, the second read tells that mistake.
    pub(super) fn settle(&mut self, number: u32, ty: Type) {
        let root = self.root(number) as usize;
        let Some(Slot::Free { dotted }) = self.slots.get(root).copied() else {
            return;
        };
        if !(dotted && matches!(ty, Type::Whole(_))) {
            self.slots[root] = Slot::Is(ty);
        }
    }

    /// Makes 2 open numbers one.
    pub(super) fn join(&mut self, one: u32, other: u32) {
        let (one, other) = (self.root(one), self.root(other));
        if one == other {
            return;
        }
        match (self.slot(one), self.slot(other)) {
            (Slot::Free { dotted: first }, Slot::Free { dotted: second }) => {
                self.slots[other as usize] = Slot::Free {
                    dotted: first || second,
                };
                self.slots[one as usize] = Slot::Same(other);
            }
            (Slot::Free { .. }, Slot::Is(ty)) => self.settle(one, ty),
            (Slot::Is(ty), Slot::Free { .. }) => self.settle(other, ty),
            _ => {}
        }
    }

    pub(super) fn resolve(&self, number: u32) -> (Type, bool) {
        match self.slot(number) {
            Slot::Is(ty) => (ty, false),
            Slot::Free { dotted } => (Type::Open(self.root(number)), dotted),
            Slot::Same(_) => unreachable!(),
        }
    }

    pub(super) fn pin(&mut self, number: u32) -> Type {
        let (ty, dotted) = self.resolve(number);
        if matches!(ty, Type::Open(_)) {
            let pinned = alone(dotted);
            self.settle(number, pinned);
            return pinned;
        }
        ty
    }
}

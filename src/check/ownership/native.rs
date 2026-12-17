use super::Move;
use crate::check::slots::Slots;

unsafe extern "C" {
    fn hilen_fn_compiler_moved_locals(
        moves: Slots, before: Slots, branch: Slots, declared: i64,
    ) -> Slots;
    fn hl_moved_locals_drop(moves: Slots);
    fn hilen_fn_compiler_loop_move(outer: i64, before: Slots, after: Slots, leaves: bool) -> i64;
}

fn locals(moves: &[Move]) -> Vec<i64> {
    moves.iter().map(|&(local, _)| local as i64).collect()
}

pub(super) fn selected<T>(
    ends: &[Vec<Move>],
    before: &[Move],
    branch: &[Move],
    declared: Option<usize>,
    select: impl Fn(Move) -> T,
) -> Vec<T> {
    let moves: Vec<_> = ends.iter().flatten().map(|&(local, _)| local as i64).collect();
    let before = locals(before);
    let branch = locals(branch);
    let result = unsafe {
        hilen_fn_compiler_moved_locals(
            Slots::view(&moves),
            Slots::view(&before),
            Slots::view(&branch),
            declared.map_or(-1, |count| count as i64),
        )
    };
    let indices = result.indices();
    unsafe { hl_moved_locals_drop(result) }
    let mut selected = Vec::with_capacity(indices.len());
    let mut moves = ends.iter().flatten().copied().enumerate();
    for index in indices {
        let (_, item) = moves.find(|&(at, _)| at == index).expect("moves in branch order");
        selected.push(select(item));
    }
    selected
}

pub(super) fn loop_move(outer: usize, before: &[Move], after: &[Move], leaves: bool) -> Option<Move> {
    let before = locals(before);
    let moves = locals(after);
    let index = unsafe {
        hilen_fn_compiler_loop_move(outer as i64, Slots::view(&before), Slots::view(&moves), leaves)
    };
    usize::try_from(index).ok().map(|at| after[at])
}

use super::{LocalRole, Move, joined, loop_move, move_rule, moved_elsewhere, take_element};
use crate::error::{Origin, Pos};

#[test]
fn local_moves_and_drops_match_around_closure_boundaries() {
    use LocalRole::*;
    for role in [Owned, Parameter, Receiver, ParameterPart, ReceiverPart, Borrowed] {
        for floor in [None, Some(0), Some(1), Some(2)] {
            for mask in 0..16 {
                let [changes, heap, array, dropping] = [1, 2, 4, 8].map(|bit| mask & bit != 0);
                move_rule(role, 1, floor, changes, heap, array, dropping);
            }
        }
    }
}

#[test]
fn storing_borrowed_and_moved_elements_matches() {
    for mask in 0..32 {
        let [slice, copyable, element, borrowed, moved] = [1, 2, 4, 8, 16].map(|bit| mask & bit != 0);
        take_element(slice, copyable, element, borrowed, moved);
    }
}

fn moved(local: usize, line: usize) -> Move {
    (local, Pos { origin: Origin::Program, line, column: 1 })
}

#[test]
fn branch_joins_keep_the_first_move_and_drop_only_live_outer_locals() {
    let before = [moved(2, 1)];
    let first = vec![moved(3, 2), moved(0, 3), moved(2, 1)];
    let next = vec![moved(1, 4), moved(0, 5), moved(4, 6)];
    let ends = vec![first, next, vec![]];
    assert_eq!(moved_elsewhere(&before, 4, &ends, &ends[0]), [1]);
    assert_eq!(moved_elsewhere(&before, 4, &ends, &ends[1]), [3]);
    assert_eq!(moved_elsewhere(&before, 4, &ends, &ends[2]), [3, 0, 1]);
    assert_eq!(
        joined(&before, ends),
        [moved(3, 2), moved(0, 3), moved(2, 1), moved(1, 4), moved(4, 6)]
    );
    assert_eq!(joined(&before, vec![]), before);
    assert!(joined(&before, vec![vec![]]).is_empty());
}

#[test]
fn loop_moves_report_the_first_unfilled_outer_local_on_a_repeat() {
    let before = [moved(0, 2)];
    let after = [moved(2, 5), moved(0, 2), moved(1, 7), moved(1, 8)];
    assert_eq!(loop_move(2, &before, &after, false), Some(moved(1, 7)));
    assert_eq!(loop_move(2, &before, &after, true), None);
    assert_eq!(loop_move(1, &before, &after, false), None);
    assert_eq!(loop_move(2, &before, &[], false), None);
}

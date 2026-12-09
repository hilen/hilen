//! A drag moves a tab along its row. The held tab leaves its slot empty,
//! its picture follows the pointer only inside the row, and it swaps with
//! a neighbor once its middle passes the middle of that neighbor. The
//! pointer may leave the row, the tab drops where its picture is and the
//! row tells the move. Escape puts the tab back. A press on a `×` or on a
//! closed tab lifts nothing.

use anyhow::{Context, Result, ensure};

use super::test_points::{mark_point, title_point};
use crate::{
    self as hilen,
    deps::{hreads::from_main, refs::Weak},
    gm::flat::Point,
    ui::{
        NamedKey, Setup, ViewData, ViewFrame, ViewTest, view,
        views::complex::tab_row::{RowTab, TabRow},
    },
    ui_test::{checkpoint, inject_mouse_touches, inject_named_key},
};

#[view]
struct TabRowDrag {
    moves: Vec<(usize, usize)>,

    #[init]
    row: TabRow,
}

impl Setup for TabRowDrag {
    fn setup(mut self: Weak<Self>) {
        self.row.place().t(20).lr(20).h(40);
        self.row.set_tabs(vec![
            RowTab::open("one"),
            RowTab::closed("closed"),
            RowTab::open("two"),
            RowTab::open("three"),
        ]);
        self.row.set_selected(0);
        self.row.moved.val(move |moved| self.moves.push(moved));
    }
}

fn titles(row: Weak<TabRow>) -> Vec<String> {
    from_main(move || row.tabs.iter().map(|tab| tab.title.clone()).collect())
}

fn lifted(row: Weak<TabRow>) -> bool {
    from_main(move || row.dragging.is_some())
}

fn at(point: Point, kind: char) -> String {
    format!("{:.0} {:.0} {kind}", point.x, point.y)
}

impl ViewTest for TabRowDrag {
    fn perform_test(view: Weak<Self>) -> Result<()> {
        let row = view.row;
        crate::ui_test::system_input::wait_until("the tabs laid out", move || {
            row.cells.len() == 4 && row.cells[3].width() > 0.0
        })?;

        let start = title_point(row, 0);
        let two = from_main(move || *row.cells[2].absolute_frame());
        inject_mouse_touches(format!(
            "{}\n{}",
            at(start, 'b'),
            at(start + Point::new(15.0, 0.0), 'm')
        ));
        ensure!(lifted(row), "a press on one and a move of 15 points lift it");
        let hidden = from_main(move || row.cells[0].is_hidden());
        ensure!(hidden, "the slot of one is empty while it is held");
        checkpoint("one lifted, its slot empty, its picture under the pointer")?;

        // Past the middle of two, the next open tab, the closed one counts
        // for nothing.
        let past = Point::new(two.origin.x + two.size.width * 0.75, start.y);
        inject_mouse_touches(at(past, 'm'));
        let order = titles(row);
        ensure!(
            order == ["closed", "two", "one", "three"],
            "the order while held is {order:?}"
        );
        checkpoint("one passed the middle of two, two moved left")?;

        let below = past + Point::new(0.0, 300.0);
        inject_mouse_touches(at(below, 'm'));
        let (picture, bounds) = from_main(move || {
            let picture = row.dragging.map(|dragging| *dragging.picture.absolute_frame());
            (picture, *row.absolute_frame())
        });
        let picture = picture.context("no picture while held")?;
        ensure!(
            picture.origin.y >= bounds.origin.y && picture.max_y() <= bounds.max_y() + 0.5,
            "the picture {picture:?} left the row {bounds:?}"
        );
        let order = titles(row);
        ensure!(
            order == ["closed", "two", "one", "three"],
            "the pointer below the row moved {order:?}"
        );
        checkpoint("the pointer far below the row, the picture and the order stay")?;

        inject_mouse_touches(at(below, 'e'));
        let moves = from_main(move || view.moves.clone());
        ensure!(moves == [(0, 2)], "the drop told {moves:?}");
        let picked = from_main(move || row.selected_index());
        ensure!(
            picked == Some(2),
            "the picked one is at {picked:?} after the drop"
        );
        ensure!(!lifted(row), "the drop ended the drag");
        checkpoint("one dropped after two by a release below the row, the row told the move 0 to 2")?;

        // Escape puts a held tab back.
        let start = title_point(row, 1);
        let two = from_main(move || *row.cells[2].absolute_frame());
        let past = Point::new(two.origin.x + two.size.width * 0.75, start.y);
        inject_mouse_touches(format!(
            "{}\n{}\n{}",
            at(start, 'b'),
            at(start + Point::new(15.0, 0.0), 'm'),
            at(past, 'm')
        ));
        let order = titles(row);
        ensure!(
            order == ["closed", "one", "two", "three"],
            "two held past one gives {order:?}"
        );
        inject_named_key(NamedKey::Escape);
        inject_mouse_touches(at(past, 'e'));
        let order = titles(row);
        ensure!(
            order == ["closed", "two", "one", "three"],
            "Escape left {order:?}"
        );
        let moves = from_main(move || view.moves.len());
        ensure!(moves == 1, "Escape told a move");
        ensure!(!lifted(row), "Escape ended the drag");
        checkpoint("two held past one, Escape put it back")?;

        let mark = mark_point(row, 1);
        inject_mouse_touches(format!(
            "{}\n{}",
            at(mark, 'b'),
            at(mark + Point::new(15.0, 0.0), 'm')
        ));
        ensure!(!lifted(row), "a press on the x lifted the tab");
        inject_mouse_touches(at(mark + Point::new(15.0, 0.0), 'e'));

        let closed = title_point(row, 0);
        inject_mouse_touches(format!(
            "{}\n{}",
            at(closed, 'b'),
            at(closed - Point::new(15.0, 0.0), 'm')
        ));
        ensure!(!lifted(row), "a press on a closed tab lifted it");
        inject_mouse_touches(at(closed - Point::new(15.0, 0.0), 'e'));
        checkpoint("a press on an x or on a closed tab lifts nothing")
    }
}

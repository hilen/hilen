//! Where the UI tests of the row press, in the points of the window.

use crate::{
    deps::{hreads::from_main, refs::Weak},
    gm::flat::Point,
    ui::{ViewFrame, views::complex::tab_row::TabRow},
};

/// The middle of the title of the tab at `index`.
pub(super) fn title_point(row: Weak<TabRow>, index: usize) -> Point {
    from_main(move || {
        let cell = row.cells[index];
        let frame = *cell.absolute_frame();
        Point::new(
            frame.origin.x + (frame.size.width - cell.mark) / 2.0,
            frame.origin.y + frame.size.height / 2.0,
        )
    })
}

/// The middle of the `×` of the tab at `index`, the `↺` of a closed one.
pub(super) fn mark_point(row: Weak<TabRow>, index: usize) -> Point {
    from_main(move || {
        let cell = row.cells[index];
        let frame = *cell.absolute_frame();
        Point::new(
            frame.origin.x + frame.size.width - cell.mark / 2.0,
            frame.origin.y + frame.size.height / 2.0,
        )
    })
}

/// The middle of the `+`.
pub(super) fn add_point(row: Weak<TabRow>) -> Point {
    from_main(move || {
        let frame = *row.add.absolute_frame();
        Point::new(
            frame.origin.x + frame.size.width / 2.0,
            frame.origin.y + frame.size.height / 2.0,
        )
    })
}

/// A press and a release at `point`.
pub(super) fn click(point: Point) -> String {
    format!("{0:.0} {1:.0} b\n{0:.0} {1:.0} e", point.x, point.y)
}

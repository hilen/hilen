//! A row too narrow for its tabs. The widest tabs shrink first and to the
//! same width, their titles end in an ellipsis, a short tab keeps its
//! width, and the `+` and the closed tab still fit.

use anyhow::{Result, ensure};

use crate::{
    self as hilen,
    deps::{hreads::from_main, refs::Weak},
    ui::{
        Setup, ViewData, ViewFrame, ViewTest, view,
        views::complex::tab_row::{CLOSED_SHRUNK, CLOSED_TAB, MIN_TAB, RowTab, TabRow},
    },
    ui_test::{check_colors, checkpoint, system_input::wait_until},
};

/// sh at its width, the 2 long tabs shrunk to 1 width with an ellipsis, the +
/// and the narrow htop at the end.
const FULL: &str = r"
 240   20 - #dedede
 376   20 - #dedede
 436   20 - #dedede
  28   24 - #f5f5f5
  92   24 - #f5f5f5
 412   28 - #d38080
 428   32 - #d38080
  60   36 - #202020
 144   36 - #636363
 144   40 - #636363
 164   40 - #d2d2d2
 176   40 - #d2d2d2
 192   40 - #7c7c7c
 204   40 - #d2d2d2
 284   40 - #d2d2d2
 316   40 - #d2d2d2
 332   40 - #d2d2d2
 420   44 - #d38080
 256   48 - #d2d2d2
 436   48 - #d38080
  20   56 - #f5f5f5
  76   56 - #f5f5f5
 104   56 - #f5f5f5
 228   56 - #d2d2d2
 368   56 - #d2d2d2
 412   56 - #d38080
 592  296 - #597c95
  40  324 - #597c95
 300  392 - #597c95
   4  592 - #597c95
 220  592 - #597c95
 592  592 - #597c95
";

#[view]
struct TabRowFull {
    #[init]
    row: TabRow,
}

impl Setup for TabRowFull {
    fn setup(self: Weak<Self>) {
        self.row.place().t(20).l(20).w(420).h(40);
        self.row.set_tabs(vec![
            RowTab::open("sh"),
            RowTab::open("a long title of a tab that does not fit"),
            RowTab::open("another long title that is long too"),
            RowTab::closed("htop"),
        ]);
        self.row.set_selected(0);
    }
}

impl ViewTest for TabRowFull {
    fn perform_test(view: Weak<Self>) -> Result<()> {
        let row = view.row;
        wait_until("the tabs laid out", move || {
            row.cells.len() == 4 && row.cells[3].width() > 0.0
        })?;
        let (cell, widths, cut, add, closed, width) = from_main(move || {
            let widths: Vec<f32> = row.cells.iter().map(|cell| cell.width()).collect();
            let cut: Vec<bool> = row.cells[1..3]
                .iter()
                .map(|cell| cell.name.display_text(cell.name.width()).ends_with('\u{2026}'))
                .collect();
            let closed = *row.cells[3].frame();
            (
                row.cell_width(),
                widths,
                cut,
                *row.add.frame(),
                closed,
                row.width(),
            )
        });
        ensure!(
            (widths[0] - MIN_TAB * cell).abs() < 0.5,
            "the short tab is {} wide, not {}",
            widths[0],
            MIN_TAB * cell
        );
        ensure!(
            (widths[1] - widths[2]).abs() < 0.5,
            "the long tabs are {widths:?}"
        );
        ensure!(cut == [true, true], "the long titles end in an ellipsis: {cut:?}");
        ensure!(
            add.max_x() <= closed.origin.x,
            "the + {add:?} runs into the closed tab {closed:?}"
        );
        ensure!(
            closed.max_x() <= width + 0.5
                && (CLOSED_SHRUNK * cell..=CLOSED_TAB * cell).contains(&closed.size.width),
            "the closed tab {closed:?} in a row {width} wide"
        );
        check_colors(FULL)?;
        checkpoint("the 2 long tabs shrank to the same width, sh kept its width, + and htop fit")
    }
}

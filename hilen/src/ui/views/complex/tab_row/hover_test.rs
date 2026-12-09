//! The pointer over a tab makes it lighter, over its `×` also turns the
//! `×` red, and over a closed tab makes the red stronger. The picked tab
//! keeps its look under the pointer.

use anyhow::{Result, ensure};

use super::test_points::{mark_point, title_point};
use crate::{
    self as hilen,
    deps::{hreads::from_main, refs::Weak},
    gm::flat::Point,
    ui::{
        Setup, ViewData, ViewFrame, ViewTest, ViewTouch, view,
        views::complex::tab_row::{RowTab, TabRow},
    },
    ui_test::{check_colors, checkpoint, inject_touches, system_input::wait_until},
};

/// cargo build lighter under the pointer.
const TAB_LIT: &str = r"
 220   20 - #dedede
 340   20 - #dedede
 576   20 - #dedede
 112   24 - #f5f5f5
 508   24 - #d38080
 548   24 - #d38080
  20   28 - #f5f5f5
  88   32 - #f5f5f5
  64   36 - #383838
 560   36 - #d38080
 136   40 - #eaeaea
 160   40 - #eaeaea
 172   40 - #eaeaea
 520   40 - #f6f6f6
 528   40 - #f6f6f6
 540   40 - #f6f6f6
  52   44 - #3f3f3f
 420   48 - #dedede
  24   56 - #f5f5f5
  72   56 - #f5f5f5
  96   56 - #f5f5f5
 260   56 - #dedede
 372   56 - #dedede
 504   56 - #d38080
 552   56 - #d38080
 576   56 - #d38080
   4  316 - #597c95
 564  324 - #597c95
 300  380 - #597c95
   4  592 - #597c95
 228  592 - #597c95
 592  592 - #597c95
";

/// The x of cargo build red under the pointer.
const MARK_RED: &str = r"
 220   20 - #dedede
 340   20 - #dedede
 576   20 - #dedede
 112   24 - #f5f5f5
 508   24 - #d38080
 548   24 - #d38080
  20   28 - #f5f5f5
  88   32 - #f5f5f5
  64   36 - #383838
 560   36 - #d38080
 136   40 - #eaeaea
 160   40 - #eaeaea
 172   40 - #eaeaea
 520   40 - #f6f6f6
 528   40 - #f6f6f6
 540   40 - #f6f6f6
  52   44 - #3f3f3f
 420   48 - #dedede
  24   56 - #f5f5f5
  72   56 - #f5f5f5
  96   56 - #f5f5f5
 260   56 - #dedede
 372   56 - #dedede
 504   56 - #d38080
 552   56 - #d38080
 576   56 - #d38080
   4  316 - #597c95
 564  324 - #597c95
 300  380 - #597c95
   4  592 - #597c95
 228  592 - #597c95
 592  592 - #597c95
";

/// The closed htop a stronger red under the pointer.
const CLOSED_LIT: &str = r"
 328   20 - #dedede
 460   20 - #dedede
  92   24 - #f5f5f5
 504   24 - #d44a4a
 568   24 - #d44a4a
  20   28 - #f5f5f5
  64   36 - #383838
 520   36 - #f6f6f6
 136   40 - #d2d2d2
 160   40 - #d2d2d2
 172   40 - #d2d2d2
 520   40 - #f6f6f6
 528   40 - #f6f6f6
 532   40 - #f5efef
 540   40 - #f6f6f6
  52   44 - #3f3f3f
 540   44 - #f6f5f5
  24   56 - #f5f5f5
  80   56 - #f5f5f5
 104   56 - #f5f5f5
 252   56 - #dedede
 368   56 - #dedede
 420   56 - #dedede
 504   56 - #d44a4a
 556   56 - #d44a4a
 576   56 - #d44a4a
 320  320 - #597c95
 592  388 - #597c95
   4  412 - #597c95
 116  592 - #597c95
 328  592 - #597c95
 540  592 - #597c95
";

/// The picked zsh under the pointer, as it was.
const PICKED_UNDER: &str = r"
 328   20 - #dedede
 460   20 - #dedede
  92   24 - #f5f5f5
 504   24 - #d38080
 568   24 - #d38080
  20   28 - #f5f5f5
  64   36 - #383838
 520   36 - #f6f6f6
 136   40 - #d2d2d2
 160   40 - #d2d2d2
 172   40 - #d2d2d2
 520   40 - #f6f6f6
 528   40 - #f6f6f6
 532   40 - #f4f1f1
 540   40 - #f6f6f6
  52   44 - #3f3f3f
 540   44 - #f6f6f6
  24   56 - #f5f5f5
  80   56 - #f5f5f5
 104   56 - #f5f5f5
 252   56 - #dedede
 368   56 - #dedede
 420   56 - #dedede
 504   56 - #d38080
 556   56 - #d38080
 576   56 - #d38080
 320  320 - #597c95
 592  388 - #597c95
   4  412 - #597c95
 116  592 - #597c95
 328  592 - #597c95
 540  592 - #597c95
";

#[view]
struct TabRowHover {
    #[init]
    row: TabRow,
}

impl Setup for TabRowHover {
    fn setup(self: Weak<Self>) {
        self.row.place().t(20).lr(20).h(40);
        self.row.set_tabs(vec![
            RowTab::open("zsh"),
            RowTab::open("cargo build"),
            RowTab::closed("htop"),
        ]);
        self.row.set_selected(0);
    }
}

fn move_to(point: Point) {
    inject_touches(format!("{:.0} {:.0} m", point.x, point.y));
}

impl ViewTest for TabRowHover {
    fn perform_test(view: Weak<Self>) -> Result<()> {
        let row = view.row;
        wait_until("the tabs laid out", move || {
            row.cells.len() == 3 && row.cells[2].width() > 0.0
        })?;

        move_to(title_point(row, 1));
        let lit = from_main(move || row.cells[1].is_hover_within() && !row.cells[1].close.is_hovered());
        ensure!(lit, "the pointer over cargo build lights only the tab");
        check_colors(TAB_LIT)?;
        checkpoint("cargo build is lighter under the pointer, its x is not red")?;

        move_to(mark_point(row, 1));
        let red = from_main(move || row.cells[1].close.is_hovered());
        ensure!(red, "the pointer is over the x of cargo build");
        check_colors(MARK_RED)?;
        checkpoint("the x of cargo build is red")?;

        move_to(title_point(row, 2));
        let lit = from_main(move || row.cells[2].is_hover_within());
        ensure!(lit, "the pointer is over htop");
        check_colors(CLOSED_LIT)?;
        checkpoint("the closed htop is a stronger red under the pointer")?;

        move_to(title_point(row, 0));
        check_colors(PICKED_UNDER)?;
        checkpoint("the picked zsh looks the same under the pointer")
    }
}

//! 3 open tabs and 1 closed one, the first picked. A click picks a tab,
//! its `×` and a middle click ask to close it, the `+` asks for a new one,
//! and a click on the closed tab asks to bring it back. The row only asks,
//! its tabs stay as they are. The status line names the last ask.

use anyhow::{Result, ensure};

use super::test_points::{add_point, click, mark_point, title_point};
use crate::{
    self as hilen,
    deps::{hreads::from_main, refs::Weak},
    gm::color::Color,
    ui::{
        Label, MouseButton, Setup, TextAlignment, ViewData, ViewFrame, ViewTest, view,
        views::complex::tab_row::{RowTab, TabRow},
    },
    ui_test::{check_colors, checkpoint, inject_click, inject_touches, system_input::wait_until},
};

/// zsh picked, cargo build and vim notes.md open, the + after them, htop closed
/// at the right end.
const START: &str = r"
 212   20 - #dedede
 408   20 - #dedede
  92   24 - #f5f5f5
 568   24 - #d38080
  20   28 - #f5f5f5
  64   36 - #383838
 520   36 - #f6f6f6
 136   40 - #d2d2d2
 172   40 - #d2d2d2
 276   40 - #d2d2d2
 288   40 - #7c7c7c
 320   40 - #d2d2d2
 520   40 - #f6f6f6
 532   40 - #f4f1f1
  52   44 - #3f3f3f
 540   44 - #f6f6f6
 368   52 - #dedede
 104   56 - #f5f5f5
 460   56 - #dedede
 504   56 - #d38080
 576   56 - #d38080
 288   92 - #1c1c1e
 272   96 - #597c95
 284   96 - #597c95
 308   96 - #1c1c1e
 320   96 - #597c95
 332   96 - #1e1f22
 344   96 - #1c1c1e
   4  316 - #597c95
 300  432 - #597c95
   4  592 - #597c95
 592  592 - #597c95
";

/// vim notes.md picked after its click.
const PICKED: &str = r"
 428   20 - #dedede
 576   20 - #dedede
 232   24 - #f5f5f5
 344   24 - #f5f5f5
  64   36 - #565656
 520   36 - #f6f6f6
 560   36 - #d38080
 136   40 - #d2d2d2
 160   40 - #d2d2d2
 172   40 - #d2d2d2
 284   40 - #f5f5f5
 288   40 - #727272
 528   40 - #f6f6f6
 540   40 - #f6f6f6
  52   44 - #5b5b5b
 324   56 - #f5f5f5
 388   56 - #dedede
 504   56 - #d38080
 576   56 - #d38080
 272   92 - #1c1c1e
 340   92 - #597c95
 260   96 - #1c1c1e
 272   96 - #1c1c1e
 284   96 - #303b44
 288   96 - #1c1c1e
 292   96 - #597c95
 308   96 - #597c95
 324   96 - #597c95
   4  316 - #597c95
 300  432 - #597c95
   4  592 - #597c95
 592  592 - #597c95
";

#[view]
struct TabRowTest {
    asks: Vec<String>,

    #[init]
    row:    TabRow,
    status: Label,
}

impl Setup for TabRowTest {
    fn setup(self: Weak<Self>) {
        self.row.place().t(20).lr(20).h(40);
        self.status
            .set_alignment(TextAlignment::Center)
            .set_text_size(16)
            .set_text_color(Color::hex("#1C1C1E"));
        self.status.set_text("asked: nothing");
        self.status.place().t(80).lr(20).h(30);
        self.row.set_tabs(vec![
            RowTab::open("zsh"),
            RowTab::open("cargo build"),
            RowTab::open("vim notes.md"),
            RowTab::closed("htop"),
        ]);
        self.row.set_selected(0);
        self.row.selected.val(move |index| self.ask(format!("pick {index}")));
        self.row.close_tapped.val(move |index| self.ask(format!("close {index}")));
        self.row.restore_tapped.val(move |index| self.ask(format!("restore {index}")));
        self.row.add_tapped.sub(move || self.ask("add".to_string()));
    }
}

impl TabRowTest {
    fn ask(mut self: Weak<Self>, ask: String) {
        self.status.set_text(format!("asked: {ask}"));
        self.asks.push(ask);
    }

    fn last_ask(self: Weak<Self>) -> Option<String> {
        from_main(move || self.asks.last().cloned())
    }
}

fn expect(view: Weak<TabRowTest>, ask: &str) -> Result<()> {
    let last = view.last_ask();
    ensure!(
        last.as_deref() == Some(ask),
        "the row asked {last:?}, not {ask:?}"
    );
    Ok(())
}

impl ViewTest for TabRowTest {
    fn perform_test(view: Weak<Self>) -> Result<()> {
        let row = view.row;
        wait_until("the tabs laid out", move || {
            row.cells.len() == 4 && row.cells[3].width() > 0.0
        })?;
        check_colors(START)?;
        checkpoint("3 open tabs, zsh picked, the + after them, htop closed at the right end")?;

        inject_touches(click(title_point(row, 2)));
        expect(view, "pick 2")?;
        let picked = from_main(move || row.selected_index());
        ensure!(picked == Some(2), "the row marks {picked:?}");
        check_colors(PICKED)?;
        checkpoint("vim notes.md picked")?;

        inject_touches(click(mark_point(row, 1)));
        expect(view, "close 1")?;
        checkpoint("the x of cargo build asks to close it, the tab stays")?;

        let point = title_point(row, 0);
        inject_click(point.x, point.y, MouseButton::Middle);
        expect(view, "close 0")?;
        checkpoint("a middle click on zsh asks to close it")?;

        inject_touches(click(add_point(row)));
        expect(view, "add")?;
        checkpoint("the + asks for a new tab")?;

        inject_touches(click(title_point(row, 3)));
        expect(view, "restore 3")?;
        checkpoint("a click on htop asks to bring it back")?;

        let point = title_point(row, 3);
        inject_click(point.x, point.y, MouseButton::Middle);
        let asks = from_main(move || view.asks.clone());
        ensure!(
            asks == ["pick 2", "close 1", "close 0", "add", "restore 3"],
            "a middle click on a closed tab asks nothing, the row asked {asks:?}"
        );
        let count = from_main(move || row.tabs.len());
        ensure!(count == 4, "the row changed its own tabs to {count}");
        Ok(())
    }
}

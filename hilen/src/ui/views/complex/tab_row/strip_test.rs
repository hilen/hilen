//! A tab row over a strip that moves the window, the title bar of an app
//! like term. The strip turns its touch on after the `+` of the row, so it
//! is asked first, and it took every press on the `+`. A press goes to the
//! view drawn in front: the `+` and the tabs answer, and only the empty
//! part of the strip and of the row reaches the strip.

use anyhow::{Result, ensure};

use super::test_points::{add_point, click, title_point};
use crate::{
    self as hilen,
    deps::{hreads::from_main, refs::Weak},
    gm::{color::Color, flat::Point},
    ui::{
        Container, Label, Setup, TextAlignment, ViewData, ViewFrame, ViewTest, ViewTouch, view,
        views::complex::tab_row::{RowTab, TabRow},
    },
    ui_test::{checkpoint, inject_touches, system_input::wait_until},
};

#[view]
struct TabRowOverStrip {
    asks: Vec<String>,

    #[init]
    strip:  Container,
    name:   Label,
    row:    TabRow,
    status: Label,
}

impl Setup for TabRowOverStrip {
    fn setup(self: Weak<Self>) {
        self.strip.set_color(Color::hex("#C8C8C8"));
        self.strip.place().t(20).lr(20).h(40);
        self.name
            .set_alignment(TextAlignment::Center)
            .set_text_size(16)
            .set_text_color(Color::hex("#1C1C1E"));
        self.name.set_text("strip");
        self.name.place().t(20).r(20).w(120).h(40);
        self.row.place().t(20).l(20).r(140).h(40);
        self.status
            .set_alignment(TextAlignment::Center)
            .set_text_size(16)
            .set_text_color(Color::hex("#1C1C1E"));
        self.status.set_text("asked: nothing");
        self.status.place().t(80).lr(20).h(30);

        // The setup of the row ran before this one, so the strip turns its
        // touch on after the `+`, the order term has.
        self.strip.enable_touch();
        self.strip.touch().began.sub(move || self.ask("strip".to_string()));

        self.row.set_tabs(vec![RowTab::open("zsh"), RowTab::open("cargo build")]);
        self.row.set_selected(0);
        self.row.selected.val(move |index| self.ask(format!("pick {index}")));
        self.row.add_tapped.sub(move || self.ask("add".to_string()));
    }
}

impl TabRowOverStrip {
    fn ask(mut self: Weak<Self>, ask: String) {
        self.status.set_text(format!("asked: {ask}"));
        self.asks.push(ask);
    }
}

fn press(view: Weak<TabRowOverStrip>, point: Point, ask: &str) -> Result<()> {
    let before = from_main(move || view.asks.len());
    inject_touches(click(point));
    let asks = from_main(move || view.asks[before..].to_vec());
    ensure!(
        asks == [ask],
        "the press at {point:?} asked {asks:?}, not {ask:?}"
    );
    Ok(())
}

/// The middle of the row between the `+` and its right end, where no tab is.
fn empty_row_point(view: Weak<TabRowOverStrip>) -> Point {
    from_main(move || {
        let add = *view.row.add.absolute_frame();
        let row = *view.row.absolute_frame();
        let left = add.origin.x + add.size.width;
        Point::new(
            (left + row.origin.x + row.size.width) / 2.0,
            row.origin.y + row.size.height / 2.0,
        )
    })
}

/// The middle of the strip right of the row, under the `strip` label.
fn empty_strip_point(view: Weak<TabRowOverStrip>) -> Point {
    from_main(move || {
        let frame = *view.name.absolute_frame();
        Point::new(
            frame.origin.x + frame.size.width / 2.0,
            frame.origin.y + frame.size.height / 2.0,
        )
    })
}

impl ViewTest for TabRowOverStrip {
    fn perform_test(view: Weak<Self>) -> Result<()> {
        let row = view.row;
        wait_until("the tabs laid out", move || {
            row.cells.len() == 2 && row.cells[1].width() > 0.0
        })?;
        checkpoint("zsh and cargo build over the gray strip, the + after them")?;

        press(view, add_point(row), "add")?;
        checkpoint("the + in front of the strip asks for a new tab")?;

        press(view, title_point(row, 1), "pick 1")?;
        checkpoint("a click on cargo build picks it")?;

        press(view, empty_row_point(view), "strip")?;
        checkpoint("the empty end of the row lets the press through to the strip")?;

        press(view, empty_strip_point(view), "strip")?;
        checkpoint("the strip right of the row takes the press")
    }
}

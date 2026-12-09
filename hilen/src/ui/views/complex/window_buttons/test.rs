//! The 3 window buttons at the right end of a strip, shown on every
//! platform for the test. Gray icons at rest, minimize lit under the
//! pointer, close red with a white `x`. A tap acts on the window of the
//! system, a headless run has none, so the taps are tried in a real
//! window, see docs/title-bar.md.

use anyhow::{Result, ensure};

use crate::{
    self as hilen,
    deps::{hreads::from_main, refs::Weak},
    gm::{color::Color, flat::Point},
    ui::{
        Container, DynamicColor, Label, Setup, TabRowColors, ViewData, ViewFrame, ViewTest, ViewTouch, view,
        views::complex::window_buttons::{WindowButtons, WindowButtonsColors, button::WindowButton},
    },
    ui_test::{check_colors, checkpoint, inject_touches, system_input::wait_until},
};

/// 3 gray icons at the right end of the strip, none lit.
const REST: &str = r"
  24   20 - #dedede
 140   20 - #dedede
 264   20 - #dedede
 356   20 - #dedede
 508   36 - #dedede
 512   36 - #dedede
 508   40 - #dedede
 512   40 - #dedede
 428   56 - #dedede
 576   56 - #dedede
 112   92 - #000001
 164   92 - #141b21
 192   92 - #11181d
 216   92 - #000000
  48   96 - #597c95
  56   96 - #0b0f12
  64   96 - #597c95
  92   96 - #597c95
 108   96 - #151e24
 124   96 - #1d2830
 164   96 - #000000
 196   96 - #597c95
 212   96 - #597c95
 216   96 - #000000
 224   96 - #597c95
  60  100 - #000001
 388  248 - #597c95
 580  312 - #597c95
  52  348 - #597c95
 300  424 - #597c95
   4  592 - #597c95
 592  592 - #597c95
";

/// Minimize filled under the pointer.
const MINIMIZE_LIT: &str = r"
  24   20 - #dedede
 140   20 - #dedede
 252   20 - #dedede
 336   20 - #dedede
 444   20 - #bdbdbd
 480   20 - #bdbdbd
 508   36 - #dedede
 512   36 - #dedede
 456   40 - #bdbdbd
 508   40 - #dedede
 512   40 - #dedede
 472   52 - #2a6fdb
 444   56 - #bdbdbd
 112   92 - #000001
 164   92 - #141b21
 192   92 - #11181d
  48   96 - #597c95
  56   96 - #0b0f12
  64   96 - #597c95
  92   96 - #597c95
 108   96 - #151e24
 124   96 - #1d2830
 164   96 - #000000
 196   96 - #597c95
 216   96 - #000000
 224   96 - #597c95
  60  100 - #000001
 580  312 - #597c95
  52  348 - #597c95
 300  424 - #597c95
   4  592 - #597c95
 592  592 - #597c95
";

/// Close red with a white x under the pointer.
const CLOSE_RED: &str = r"
  24   20 - #dedede
 264   20 - #dedede
 356   20 - #dedede
 544   20 - #e81123
 576   20 - #e81123
 508   36 - #dedede
 512   36 - #dedede
 508   40 - #dedede
 512   40 - #dedede
 548   40 - #e81123
 564   52 - #2a6fdb
 428   56 - #dedede
 536   56 - #e81123
 112   92 - #000001
 164   92 - #141b21
 192   92 - #11181d
  48   96 - #597c95
  56   96 - #0b0f12
  64   96 - #597c95
  92   96 - #597c95
 108   96 - #151e24
 124   96 - #1d2830
 164   96 - #000000
 196   96 - #597c95
 216   96 - #000000
 224   96 - #597c95
  60  100 - #000001
   4  320 - #597c95
 592  340 - #597c95
 248  388 - #597c95
   4  548 - #597c95
 456  592 - #597c95
";

/// The pointer below the strip, no button lit.
const LEFT: &str = r"
  24   20 - #dedede
 140   20 - #dedede
 264   20 - #dedede
 356   20 - #dedede
 508   36 - #dedede
 512   36 - #dedede
 508   40 - #dedede
 512   40 - #dedede
 428   56 - #dedede
 576   56 - #dedede
 112   92 - #000001
 164   92 - #141b21
 192   92 - #11181d
 216   92 - #000000
  48   96 - #597c95
  56   96 - #0b0f12
  64   96 - #597c95
  92   96 - #597c95
 108   96 - #151e24
 124   96 - #1d2830
 164   96 - #000000
 196   96 - #597c95
 212   96 - #597c95
 216   96 - #000000
 224   96 - #597c95
  60  100 - #000001
 388  248 - #597c95
 580  312 - #597c95
  52  348 - #597c95
 300  424 - #597c95
   4  592 - #597c95
 592  592 - #597c95
";

const BAR: f32 = 40.0;
const MARK: f32 = 6.0;

#[view]
struct WindowButtonsTest {
    #[init]
    strip:   Container,
    buttons: WindowButtons,
    note:    Label,
    /// Where the injected pointer is, a move draws nothing by itself.
    pointer: Container,
}

impl Setup for WindowButtonsTest {
    fn setup(self: Weak<Self>) {
        self.strip.set_color(TabRowColors::default().row);
        self.strip.place().t(20).lr(20).h(BAR);
        let mut buttons = self.buttons;
        buttons.always_shown = true;
        self.buttons.place().t(20).r(20).h(BAR).w(WindowButtons::WIDTH);
        // The default fill under the pointer is 36 from the strip, a probe
        // tells apart only more than 45.
        self.buttons.set_colors(WindowButtonsColors {
            hovered: DynamicColor::new(Color::hex("#BDBDBD"), Color::hex("#4A4A4A")),
            ..WindowButtonsColors::default()
        });
        self.note.set_text("strip with the window buttons").set_text_size(16);
        self.note.place().t(BAR + 40.0).lr(20).h(30);
        self.pointer.set_color(Color::hex("#2A6FDB")).set_corner_radius(MARK / 2.0);
        self.pointer.set_hidden(true);
    }
}

/// The middle of `button` in the points of the window.
fn middle(button: Weak<WindowButton>) -> Point {
    from_main(move || {
        let frame = *button.absolute_frame();
        Point::new(
            frame.origin.x + frame.size.width / 2.0,
            frame.origin.y + frame.size.height / 2.0,
        )
    })
}

/// Moves the pointer to `point` and the mark a little below and right of
/// it, so the mark leaves the icon in sight.
fn move_to(view: Weak<WindowButtonsTest>, point: Point) {
    from_main(move || {
        view.pointer.set_hidden(false);
        view.pointer.set_frame((point.x + 4.0, point.y + 8.0, MARK, MARK));
    });
    inject_touches(format!("{:.0} {:.0} m", point.x, point.y));
}

impl ViewTest for WindowButtonsTest {
    fn perform_test(view: Weak<Self>) -> Result<()> {
        let buttons = view.buttons;
        wait_until("the buttons laid out", move || {
            buttons.close.width() > 0.0 && !buttons.close.is_hidden()
        })?;
        check_colors(REST)?;
        checkpoint("3 gray icons at the right end of the strip, none lit")?;

        move_to(view, middle(buttons.minimize));
        let lit = from_main(move || buttons.minimize.is_hovered());
        ensure!(lit, "the pointer is over minimize");
        check_colors(MINIMIZE_LIT)?;
        checkpoint("minimize is lit under the pointer")?;

        move_to(view, middle(buttons.close));
        let red = from_main(move || buttons.close.is_hovered() && !buttons.minimize.is_hovered());
        ensure!(red, "the pointer is over close only");
        check_colors(CLOSE_RED)?;
        checkpoint("close is red with a white x under the pointer")?;

        move_to(view, Point::new(300.0, 400.0));
        let none = from_main(move || !buttons.close.is_hovered());
        ensure!(none, "the pointer left the buttons");
        check_colors(LEFT)?;
        checkpoint("the pointer left, no button is lit")
    }
}

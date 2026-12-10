//! A window with the resize grip in its bottom right corner, shown on every
//! platform for the test. The grip is a gray triangle by default and takes
//! the fill the app gives it. It takes no press, a click on it reaches the
//! window under it. The resize itself acts on the window of the system, a
//! headless run has none, see docs/title-bar.md.

use anyhow::{Result, ensure};

use crate::{
    self as hilen,
    deps::{hreads::from_main, refs::Weak},
    gm::{color::Color, flat::Point},
    ui::{
        Container, DynamicColor, Label, Setup, TextAlignment, ViewData, ViewFrame, ViewSubviews, ViewTest,
        ViewTouch, view, views::complex::resize_grip::ResizeGrip,
    },
    ui_test::{check_colors, checkpoint, inject_touches, system_input::wait_until},
};

/// The gray grip of the engine in the corner of the window.
const GRAY: &str = r"
 592    4 - #597c95
 376   20 - #fefbec
  20   24 - #fefbec
 200   56 - #fefbec
 212   56 - #fefbec
 312  136 - #fefbec
 136  180 - #fefbec
 376  244 - #3c3c3c
 376  248 - #3c3c3c
 368  252 - #3c3c3c
 372  252 - #3c3c3c
 376  252 - #3c3c3c
  20  256 - #fefbec
 364  256 - #3c3c3c
 368  256 - #3c3c3c
 372  256 - #3c3c3c
 376  256 - #3c3c3c
 384  292 - #597c95
 220  296 - #1c1c1f
 228  296 - #303b44
 296  296 - #597c95
 304  296 - #252b30
 332  296 - #1e1f22
 344  296 - #1c1c1e
 348  296 - #597c95
 356  296 - #597c95
 384  296 - #597c95
 388  296 - #1c1c1e
 592  372 - #597c95
 300  588 - #597c95
   4  592 - #597c95
 592  592 - #597c95
";

/// The grip in the blue the app gave it.
const BLUE: &str = r"
 592    4 - #597c95
  24   20 - #fefbec
 376   20 - #fefbec
 204   52 - #1c1c1e
 200   56 - #fefbec
 212   56 - #fefbec
 312  136 - #fefbec
 152  180 - #fefbec
  20  200 - #fefbec
 372  248 - #2a6fdb
 376  248 - #2a6fdb
 368  252 - #2a6fdb
 372  252 - #2a6fdb
 376  252 - #2a6fdb
 364  256 - #2a6fdb
 368  256 - #2a6fdb
 372  256 - #2a6fdb
 376  256 - #2a6fdb
 384  292 - #597c95
 220  296 - #1c1c1f
 228  296 - #303b44
 296  296 - #597c95
 304  296 - #252b30
 332  296 - #1e1f22
 348  296 - #597c95
 356  296 - #597c95
 384  296 - #597c95
 388  296 - #1c1c1e
 592  372 - #597c95
 300  588 - #597c95
   4  592 - #597c95
 592  592 - #597c95
";

#[view]
struct ResizeGripTest {
    grip:    Weak<ResizeGrip>,
    presses: usize,

    #[init]
    window: Container,
    name:   Label,
    status: Label,
}

impl Setup for ResizeGripTest {
    fn setup(mut self: Weak<Self>) {
        self.window.set_color(Color::hex("#FEFBEC"));
        self.window.place().t(20).l(20).w(360).h(240);
        self.window.enable_touch();
        self.window.touch().began.sub(move || {
            self.presses += 1;
            self.status.set_text(format!("presses on the window: {}", self.presses));
        });
        self.name
            .set_alignment(TextAlignment::Center)
            .set_text_size(16)
            .set_text_color(Color::hex("#1C1C1E"));
        self.name.set_text("window");
        self.name.place().t(40).l(20).w(360).h(30);
        let mut grip = self.window.add_view::<ResizeGrip>();
        grip.always_shown = true;
        self.grip = grip;
        self.status
            .set_alignment(TextAlignment::Center)
            .set_text_size(16)
            .set_text_color(Color::hex("#1C1C1E"));
        self.status.set_text("presses on the window: 0");
        self.status.place().t(280).lr(20).h(30);
    }
}

/// The middle of the filled half of the grip, in the points of the window.
fn grip_point(view: Weak<ResizeGripTest>) -> Point {
    from_main(move || {
        let frame = *view.grip.absolute_frame();
        Point::new(
            frame.origin.x + frame.size.width * 0.75,
            frame.origin.y + frame.size.height * 0.75,
        )
    })
}

impl ViewTest for ResizeGripTest {
    fn perform_test(view: Weak<Self>) -> Result<()> {
        let grip = view.grip;
        wait_until("the grip laid out", move || {
            grip.width() > 0.0 && !grip.triangle.is_hidden()
        })?;
        check_colors(GRAY)?;
        checkpoint("a gray triangle in the bottom right corner of the window")?;

        from_main(move || {
            grip.set_fill(DynamicColor::new(Color::hex("#2A6FDB"), Color::hex("#2A6FDB")));
        });
        check_colors(BLUE)?;
        checkpoint("the grip takes the blue fill of the app")?;

        let point = grip_point(view);
        inject_touches(format!("{0:.0} {1:.0} b\n{0:.0} {1:.0} e", point.x, point.y));
        let presses = from_main(move || view.presses);
        ensure!(
            presses == 1,
            "a press on the grip reached the window {presses} times"
        );
        checkpoint("a press on the grip goes to the window under it")
    }
}

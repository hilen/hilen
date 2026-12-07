use anyhow::{Result, ensure};

use crate::{
    deps::{
        hreads::{from_main, wait_for_next_frame},
        refs::Weak,
    },
    gm::color::BLUE,
    ui::{
        Container, Input, Setup, Tooltip, Touch, UIManager, ViewData, ViewFrame, ViewTest, ViewTooltip, view,
    },
    ui_test::wait_for_tooltip,
    window::{AppWindow, WindowLevel, WindowPlace, WindowSpec},
};

/// A box with a tooltip, the content of the second window.
#[view]
struct TooltipWindowContent {
    #[init]
    target: Container,
}

impl Setup for TooltipWindowContent {
    fn setup(self: Weak<Self>) {
        self.target.set_color(BLUE);
        self.target.set_frame((50, 50, 100, 60));
        self.target.set_tooltip("In the second window");
    }
}

/// The pointer rests on a view with a tooltip in a second window, like the
/// panel of a tray icon. The tooltip shows in that window. Its delay runs as
/// queued work, which runs as the main window, and the state of a tooltip is
/// kept per window, so the delay has to come back to the window it started
/// in.
#[view]
struct TooltipSecondWindow {}

impl Setup for TooltipSecondWindow {
    fn setup(self: Weak<Self>) {}
}

/// A pointer move to `x y` in `window`, the way an event of that window
/// comes.
fn move_in(window: AppWindow, x: f32, y: f32) -> Result<()> {
    from_main(move || {
        window.within(|| {
            let scale = UIManager::scale();
            for mut touch in Touch::vec_from_str(&format!("{x} {y} m")) {
                touch.position *= scale;
                Input::process_touch_event(touch);
            }
        })
    })
}

impl ViewTest for TooltipSecondWindow {
    fn perform_test(_: Weak<Self>) -> Result<()> {
        let window = from_main(|| {
            AppWindow::open(
                WindowSpec {
                    title:       "Tooltip window".into(),
                    place:       WindowPlace::Frame((0, 0, 400, 300).into()),
                    level:       WindowLevel::Normal,
                    decorations: true,
                },
                || TooltipWindowContent::new(),
            )
        })?;
        while !from_main(move || window.is_ready()) {
            wait_for_next_frame();
        }

        move_in(window, 100.0, 80.0)?;
        wait_for_tooltip();
        let shown = from_main(move || window.within(|| Tooltip::shown().is_ok()))?;
        let in_main = from_main(|| Tooltip::shown().is_ok());
        from_main(move || window.close());

        ensure!(shown, "the tooltip of a view in the second window shows there");
        ensure!(!in_main, "nothing of the second window shows in the main window");
        Ok(())
    }
}

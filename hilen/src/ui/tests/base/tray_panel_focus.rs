use anyhow::{Result, ensure};
use log::error;
use plat::Platform;

use crate::{
    deps::{
        hreads::{from_main, wait_for_next_frame},
        refs::Weak,
    },
    gm::{
        color::GREEN,
        flat::{Point, Rect},
    },
    tray::{TrayClick, TrayIcon, TrayPanel},
    ui::{Container, Label, Setup, ViewData, ViewFrame, ViewTest, view},
    ui_test::checkpoint,
    window::AppWindow,
};

/// A glyph of the engine, a headless run never draws it.
const GLYPH: &[u8] = include_bytes!("../../images/right.png");

/// The content of the panel, a green box with its name.
#[view]
struct FocusContent {
    #[init]
    target: Container,
    name:   Label,
}

impl Setup for FocusContent {
    fn setup(self: Weak<Self>) {
        self.target.set_color(GREEN);
        self.target.set_frame((20, 20, 100, 40));
        self.name.set_text("open panel");
        self.name.set_frame((20, 70, 200, 30));
    }
}

/// A popup closes when it loses the focus, a click into another app on
/// Windows and Linux. winit on X11 reports the focus a window has at its
/// map, before the window manager gives it, so a lost focus counts only
/// after the panel had the focus once. Else every panel on X11 closed as
/// soon as it opened.
#[view]
struct TrayPanelFocusTest {
    icon:  Option<TrayIcon>,
    panel: Option<TrayPanel>,
}

impl Setup for TrayPanelFocusTest {
    fn setup(mut self: Weak<Self>) {
        self.panel = Some(TrayPanel::new((300, 200), || FocusContent::new()));
    }
}

fn panel_window(view: Weak<TrayPanelFocusTest>) -> Option<AppWindow> {
    from_main(move || view.panel.as_ref().and_then(TrayPanel::window))
}

impl ViewTest for TrayPanelFocusTest {
    fn perform_test(mut view: Weak<Self>) -> Result<()> {
        let made: Result<()> = from_main(move || {
            let icon = TrayIcon::new(GLYPH, "Tray panel focus test", move |click| {
                if let Some(panel) = view.panel.as_mut()
                    && let Err(err) = panel.toggle(&click)
                {
                    error!("The tray panel did not open: {err:#}");
                }
            })?;
            view.icon = Some(icon);
            Ok(())
        });
        if !Platform::DESKTOP && !from_main(crate::window::Window::headless) {
            ensure!(made.is_err(), "A phone has no tray");
            return Ok(());
        }
        made?;

        let at = TrayClick {
            icon:  Some(Rect::new(100.0, 0.0, 24.0, 24.0)),
            point: Point::new(112.0, 12.0),
        };
        from_main(move || {
            if let Some(icon) = view.icon.as_ref() {
                icon.click(at);
            }
        });
        let window = loop {
            if let Some(window) = panel_window(view)
                && from_main(move || window.is_ready())
            {
                break window;
            }
            wait_for_next_frame();
        };
        checkpoint("a click on the tray icon opened the panel")?;

        from_main(move || window.report_focus(false));
        wait_for_next_frame();
        ensure!(
            from_main(move || window.is_open()),
            "a lost focus the panel never had leaves it open"
        );
        checkpoint("the panel lost a focus it never had and stays open")?;

        from_main(move || {
            window.report_focus(true);
            window.report_focus(false);
        });
        wait_for_next_frame();
        ensure!(
            !from_main(move || window.is_open()),
            "the panel closes when it loses the focus it had"
        );
        ensure!(panel_window(view).is_none(), "the closed panel has no window");
        checkpoint("the panel had the focus, lost it and closed")?;

        from_main(move || view.icon = None);
        Ok(())
    }
}

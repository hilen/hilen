use std::{
    sync::atomic::{AtomicU32, Ordering},
    thread::sleep,
    time::Duration,
};

use anyhow::{Result, ensure};
use log::error;
use plat::Platform;

use crate::{
    deps::{
        hreads::{from_main, wait_for_next_frame},
        refs::Weak,
    },
    gm::{
        color::{BLUE, U8Color},
        flat::{Point, Rect, Size},
    },
    tray::{TrayClick, TrayIcon, TrayPanel},
    ui::{Container, Input, Setup, Touch, UIManager, ViewData, ViewFrame, ViewTest, ViewTouch, view},
    ui_test::{checkpoint, save_window_shot},
    window::AppWindow,
};

/// A glyph of the engine, a headless run never draws it.
const GLYPH: &[u8] = include_bytes!("../../images/right.png");

/// The taps on the box of the panel. The content is made again for every
/// opening, so the count lives outside it.
static TAPS: AtomicU32 = AtomicU32::new(0);

/// The content of the panel, a blue box that counts its taps.
#[view]
struct TrayContent {
    #[init]
    target: Container,
}

impl Setup for TrayContent {
    fn setup(self: Weak<Self>) {
        self.target.set_color(BLUE);
        self.target.set_frame((20, 20, 100, 40));
        self.target.enable_touch();
        self.target.touch().up_inside.sub(self, || {
            TAPS.fetch_add(1, Ordering::Relaxed);
        });
    }
}

/// A click on a tray icon opens the panel under it, a second click closes
/// it, and so does a lost focus, the way a click into another app takes it.
/// The click that took the focus does not open the panel again. The panel
/// is a window of its own: it takes taps, and its corners show what is
/// behind it.
#[view]
struct TrayPanelTest {
    icon:   Option<TrayIcon>,
    panel:  Option<TrayPanel>,
    clicks: u32,
}

impl Setup for TrayPanelTest {
    fn setup(mut self: Weak<Self>) {
        self.panel = Some(TrayPanel::new((300, 200), || TrayContent::new()));
    }
}

/// A click on the test icon, then the turn of the loop that runs its action.
fn click(view: Weak<TrayPanelTest>, at: &TrayClick) {
    let at = at.clone();
    from_main(move || {
        if let Some(icon) = view.icon.as_ref() {
            icon.click(at);
        }
    });
    wait_for_next_frame();
    wait_for_next_frame();
}

fn panel_window(view: Weak<TrayPanelTest>) -> Option<AppWindow> {
    from_main(move || view.panel.as_ref().and_then(TrayPanel::window))
}

/// The panel is open, and its window is up.
fn opened(view: Weak<TrayPanelTest>) -> Result<AppWindow> {
    let window = panel_window(view).ok_or_else(|| anyhow::anyhow!("a click must open the panel"))?;
    while !from_main(move || window.is_ready()) {
        wait_for_next_frame();
    }
    Ok(window)
}

/// A tap at `x y` into `window`, the way an event of that window comes.
fn tap_in(window: AppWindow, x: f32, y: f32) -> Result<()> {
    from_main(move || {
        window.within(|| {
            let scale = UIManager::scale();
            for mut touch in Touch::vec_from_str(&format!("{x} {y} b\n{x} {y} e")) {
                touch.position *= scale;
                Input::process_touch_event(touch);
            }
        })
    })
}

fn the_panel_shows_its_box_on_a_round_see_through_back(window: AppWindow) -> Result<()> {
    let shot = window.take_screenshot()?;
    save_window_shot("the panel with its box", &shot)?;
    let scale = from_main(UIManager::scale);
    let pixel = |x: f32, y: f32| shot.get_pixel((x * scale, y * scale));

    let corner = pixel(1.0, 1.0);
    ensure!(
        corner.a == 0,
        "the corner outside the round back must show what is behind, alpha {}",
        corner.a
    );
    let back = pixel(200.0, 150.0);
    ensure!(
        (190..=210).contains(&back.a),
        "the back is part see-through, alpha {} where 199 is 0.78",
        back.a
    );
    let target = pixel(70.0, 40.0);
    ensure!(
        target == U8Color::from(BLUE),
        "the box of the content is {}, not blue",
        target.as_hex()
    );
    Ok(())
}

impl ViewTest for TrayPanelTest {
    fn perform_test(mut view: Weak<Self>) -> Result<()> {
        TAPS.store(0, Ordering::Relaxed);
        let made: Result<()> = from_main(move || {
            let icon = TrayIcon::new(GLYPH, "Tray panel test", move |click| {
                view.clicks += 1;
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
            ensure!(made.is_err(), "A phone and a page have no tray");
            return Ok(());
        }
        made?;

        let at = TrayClick {
            icon:  Some(Rect::new(100.0, 0.0, 24.0, 24.0)),
            point: Point::new(112.0, 12.0),
        };
        let frame = from_main({
            let at = at.clone();
            move || view.panel.as_ref().map(|panel| panel.frame_for(&at))
        });
        ensure!(
            frame == Some(Rect::new(100.0, 28.0, 300.0, 200.0)),
            "the panel opens under the icon from its left edge, at {frame:?}"
        );

        click(view, &at);
        let window = opened(view)?;
        checkpoint("a click on the tray icon opened the panel under it")?;
        let size = from_main(move || window.size())?;
        ensure!(
            size == Size::new(300.0, 200.0),
            "the panel has the size it was made with, not {size:?}"
        );
        the_panel_shows_its_box_on_a_round_see_through_back(window)?;

        tap_in(window, 70.0, 40.0)?;
        ensure!(
            TAPS.load(Ordering::Relaxed) == 1,
            "a tap into the panel reaches its box"
        );

        click(view, &at);
        ensure!(
            !from_main(move || window.is_open()),
            "a second click closes the panel"
        );

        click(view, &at);
        let window = opened(view)?;
        from_main(move || window.lose_focus());
        ensure!(
            !from_main(move || window.is_open()),
            "the panel closes when it loses the focus"
        );

        // The click on the icon took the focus from the panel and closed it,
        // it must not open it again.
        click(view, &at);
        ensure!(
            panel_window(view).is_none(),
            "the click that took the focus does not open the panel again"
        );

        // A new size takes effect at the next opening.
        from_main(move || {
            if let Some(panel) = view.panel.as_mut() {
                panel.set_size((300, 260));
            }
        });
        sleep(Duration::from_millis(500));
        click(view, &at);
        let window = opened(view)?;
        let size = from_main(move || window.size())?;
        ensure!(
            size == Size::new(300.0, 260.0),
            "the panel opens at its new size, not {size:?}"
        );
        ensure!(
            from_main(move || view.clicks) == 5,
            "every click reached the action of the icon"
        );

        from_main(move || {
            if let Some(panel) = view.panel.as_mut() {
                panel.close();
            }
            view.icon = None;
        });
        ensure!(!from_main(move || window.is_open()), "close closes the panel");
        Ok(())
    }
}

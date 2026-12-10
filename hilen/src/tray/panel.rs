//! The panel a click on a tray icon opens, like the menu of an icon in the
//! menu bar of a Mac.

use std::rc::Rc;
#[cfg(not_wasm)]
use std::time::Duration;

use anyhow::Result;
#[cfg(not_wasm)]
use log::debug;
use log::info;
use ui_proc::view;

#[cfg(not_wasm)]
use crate::window::extra::clicked_away_within;
use crate::{
    deps::refs::{Own, Weak},
    gm::{
        color::Color,
        flat::{Rect, Size},
    },
    tray::{TrayClick, place::panel_frame},
    ui::{DynamicColor, Setup, View, ViewData, ViewSubviews},
    window::{AppHandler, AppWindow, Display, WindowLevel, WindowPlace, WindowSpec, extra::ExtraStyle},
};

/// A click on the icon takes the focus from its open panel, and that closes
/// the panel before the click itself comes. A click within this time after
/// such a close is that same click.
#[cfg(not_wasm)]
const SAME_CLICK: Duration = Duration::from_millis(400);

const RADIUS: f32 = 10.0;
/// The fill over the blurred desktop, light enough to read the content on.
const SEE_THROUGH_FILL: DynamicColor = DynamicColor::new(
    Color::rgba(0.96, 0.96, 0.96, 0.78),
    Color::rgba(0.16, 0.16, 0.17, 0.78),
);
/// The fill where the system shows nothing through the window.
const SOLID_FILL: DynamicColor = DynamicColor::new(
    Color::rgba(0.96, 0.96, 0.96, 1.0),
    Color::rgba(0.16, 0.16, 0.17, 1.0),
);
const BORDER: DynamicColor =
    DynamicColor::new(Color::rgba(0.0, 0.0, 0.0, 0.12), Color::rgba(1.0, 1.0, 1.0, 0.14));

type MakeContent = Rc<dyn Fn() -> Own<dyn View>>;

/// The panel of a tray icon. `toggle` opens it under the icon of a click, a
/// second click or a click anywhere else closes it. The content is made
/// again for each opening by the function given to `new`, its views live
/// while the panel is open. The panel has round corners and the desktop
/// shows blurred through it where the system can, see `docs/tray.md`.
pub struct TrayPanel {
    size:    Size,
    content: MakeContent,
    window:  Option<AppWindow>,
}

impl TrayPanel {
    /// A panel of `size` in points, closed.
    pub fn new(size: impl Into<Size>, content: impl Fn() -> Own<dyn View> + 'static) -> Self {
        Self {
            size:    size.into(),
            content: Rc::new(content),
            window:  None,
        }
    }

    /// The size of the panel from its next opening on, like a height that
    /// follows the rows of its content.
    pub fn set_size(&mut self, size: impl Into<Size>) {
        self.size = size.into();
    }

    /// Opens the panel under the icon of `click`, or closes it when it is
    /// open.
    pub fn toggle(&mut self, click: &TrayClick) -> Result<()> {
        if self.is_open() {
            self.close();
            return Ok(());
        }
        #[cfg(not_wasm)]
        if clicked_away_within(SAME_CLICK) {
            debug!("The click that closed the tray panel does not open it again");
            return Ok(());
        }
        self.open(click)
    }

    /// Opens the panel under the icon of `click`. An open panel moves there.
    pub fn open(&mut self, click: &TrayClick) -> Result<()> {
        self.close();
        let frame = panel_frame(click, self.size, &Display::all());
        info!("The tray panel opens at {frame:?}");
        let content = self.content.clone();
        self.window = Some(AppWindow::open_styled(
            WindowSpec {
                // The GNOME extension finds the panel by this title, see
                // `PANEL_TITLE` in `gnome/ts/extension/extension.ts`.
                title:       "Tray panel".into(),
                place:       WindowPlace::Frame(frame),
                level:       WindowLevel::Normal,
                decorations: false,
            },
            ExtraStyle {
                popup:       true,
                see_through: true,
            },
            move || {
                let panel = PanelBack::new();
                let mut back = panel.weak();
                back.content = Some(content);
                panel
            },
        )?);
        Ok(())
    }

    pub fn close(&mut self) {
        if let Some(window) = self.window.take()
            && window.is_open()
        {
            info!("The tray panel closes");
            window.close();
        }
    }

    /// The panel is open, also while its window is still on its way up.
    /// A click anywhere else closes it on its own.
    pub fn is_open(&self) -> bool {
        self.window.is_some_and(AppWindow::is_open)
    }

    /// The window of the open panel.
    pub fn window(&self) -> Option<AppWindow> {
        self.window.filter(|window| window.is_open())
    }

    /// Where the panel opens for `click`, in points.
    pub fn frame_for(&self, click: &TrayClick) -> Rect {
        panel_frame(click, self.size, &Display::all())
    }
}

/// The round back of the panel, with the content of the app over it.
#[view]
struct PanelBack {
    content: Option<MakeContent>,
}

impl Setup for PanelBack {
    fn setup(mut self: Weak<Self>) {
        // The window of the panel is the current one while its root is made.
        // A solid window is square, round corners would show the clear
        // color of the app in its corners.
        if AppHandler::window().see_through {
            self.set_color(SEE_THROUGH_FILL);
            self.set_corner_radius(RADIUS);
        } else {
            self.set_color(SOLID_FILL);
        }
        self.set_border_color(BORDER);
        self.set_border_width(1);
        if let Some(content) = self.content.take() {
            self.add_subview(content()).place().back();
        }
    }
}

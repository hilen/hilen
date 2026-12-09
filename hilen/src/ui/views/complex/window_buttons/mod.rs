//! The minimize, maximize and close buttons of a window with an own title
//! bar on Windows and Linux. There the window has no frame of the system,
//! so it has no buttons either, see `Window::set_own_title_bar`. The app
//! puts the view at the right end of its title bar, `WIDTH` wide. It hides
//! itself where the system keeps its own buttons: on macOS, in full screen,
//! with the title bar of the system and on a phone or in a browser.

mod button;
/// Hover needs a pointer, a touch screen has none, the gate of `Hover`.
#[cfg(all(feature = "ui-tests", any(desktop, wasm)))]
mod test;

use log::debug;
use plat::Platform;

use self::button::{Control, WindowButton};
use crate::{
    self as hilen, AppRunner,
    deps::refs::Weak,
    gm::color::{Color, WHITE},
    ui::{DynamicColor, Setup, TabRowColors, ViewData, view},
    window::Window,
};

/// The colors of `WindowButtons`, each a pair for the light and the dark
/// theme.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct WindowButtonsColors {
    pub icon:               DynamicColor,
    /// Behind minimize and maximize under the pointer.
    pub hovered:            DynamicColor,
    /// Behind close under the pointer, and its icon then.
    pub close_hovered:      DynamicColor,
    pub close_icon_hovered: DynamicColor,
}

/// The icons in the color of the tab titles and the fill of a tab under
/// the pointer, so the buttons look like a part of the row.
impl From<TabRowColors> for WindowButtonsColors {
    fn from(colors: TabRowColors) -> Self {
        // The red and the white of the close button of Windows, the same in
        // both themes.
        Self {
            icon:               colors.text,
            hovered:            colors.hovered,
            close_hovered:      DynamicColor::new(Color::hex("#E81123"), Color::hex("#E81123")),
            close_icon_hovered: DynamicColor::new(WHITE, WHITE),
        }
    }
}

impl Default for WindowButtonsColors {
    fn default() -> Self {
        TabRowColors::default().into()
    }
}

/// The 3 buttons of a window, see the module doc.
#[view]
pub struct WindowButtons {
    colors:                  WindowButtonsColors,
    /// Shown where the system keeps its own buttons too, so a test looks
    /// at them on every platform.
    pub(crate) always_shown: bool,

    #[init]
    minimize: WindowButton,
    maximize: WindowButton,
    close:    WindowButton,
}

impl Setup for WindowButtons {
    fn setup(mut self: Weak<Self>) {
        self.place().all_hor();
        self.colors = WindowButtonsColors::default();
        for (mut button, control) in [
            (self.minimize, Control::Minimize),
            (self.maximize, Control::Maximize),
            (self.close, Control::Close),
        ] {
            button.control = control;
            button.tapped.sub(move || pressed(control));
        }
        Window::on_maximized().val(self, move |_| self.maximize.paint());
        Window::on_fullscreen().val(self, move |_| self.show_when_needed());
        self.size_changed().sub(move || self.show_when_needed());
        self.paint();
        self.show_when_needed();
    }
}

impl WindowButtons {
    /// 3 buttons as wide as the caption buttons of Windows, 46 points each.
    pub const WIDTH: f32 = 138.0;

    /// The window has no buttons of the system, they are up to the app: an
    /// own title bar on Windows or Linux, out of full screen.
    pub fn needed() -> bool {
        Window::has_own_title_bar() && Platform::DESKTOP && !Platform::MAC && !Window::is_fullscreen()
    }

    pub fn set_colors(mut self: Weak<Self>, colors: WindowButtonsColors) {
        self.colors = colors;
        self.paint();
    }

    fn paint(self: Weak<Self>) {
        for mut button in [self.minimize, self.maximize, self.close] {
            button.colors = self.colors;
            button.paint();
        }
    }

    /// Only the buttons hide, the view itself keeps its size events, so it
    /// sees when it is needed again.
    fn show_when_needed(self: Weak<Self>) {
        let shown = self.always_shown || Self::needed();
        if self.close.is_hidden() == shown {
            debug!(
                "the window buttons are {}",
                if shown { "shown" } else { "hidden" }
            );
            for button in [self.minimize, self.maximize, self.close] {
                button.set_hidden(!shown);
            }
        }
    }
}

fn pressed(control: Control) {
    debug!("the window button {control:?} was pressed");
    match control {
        Control::Minimize => Window::minimize(),
        Control::Maximize => Window::set_maximized(!Window::is_maximized()),
        Control::Close => AppRunner::stop(),
    }
}

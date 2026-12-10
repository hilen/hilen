//! A grip in the bottom right corner of a window with no frame of the
//! system, on Windows and Linux. A filled triangle shows where the corner
//! of the window resizes it, the edge resize of `Window::set_own_title_bar`
//! does the resize. The corner takes a press in a bigger square than the
//! edges, see `window/title_bar.rs`. The app adds the view last in
//! its root, so it draws in front of all of it, and the view puts itself in
//! the corner. It takes no press. It hides itself where the window has the
//! frame of the system or does not change its size: on macOS, with the
//! title bar of the system, maximized, in full screen, on a phone and in a
//! browser.

#[cfg(feature = "ui-tests")]
mod test;

use log::debug;
use plat::Platform;

use crate::{
    self as hilen,
    deps::refs::Weak,
    gm::flat::{Point, Rect},
    ui::{
        DrawingView, DynamicColor, Setup, TabRowColors, UIManager, ViewCallbacks, ViewData, ViewFrame,
        ViewSubviews, view,
    },
    window::Window,
};

/// The side of the grip in pixels of the screen, a bit smaller than the
/// corner that takes the press, the size of the Alacritty fork.
const SIDE_PIXELS: f32 = 24.0;

/// The grip, see the module doc.
#[view]
pub struct ResizeGrip {
    /// The fill the app gave, the default with none.
    fill:                    Option<DynamicColor>,
    /// Shown where the window has a frame of the system too, so a test
    /// looks at it on every platform.
    pub(crate) always_shown: bool,

    #[init]
    triangle: DrawingView,
}

impl Setup for ResizeGrip {
    fn setup(self: Weak<Self>) {
        self.place().custom(move |frame: &mut Rect| {
            let side = SIDE_PIXELS / UIManager::scale();
            let corner = self.superview().size();
            *frame = Rect::new(corner.width - side, corner.height - side, side, side);
        });
        self.triangle.place().back();
        Window::on_maximized().val(self, move |_| self.show_when_needed());
        Window::on_fullscreen().val(self, move |_| self.show_when_needed());
        self.size_changed().sub(move || {
            self.paint();
            self.show_when_needed();
        });
        self.paint();
        self.show_when_needed();
    }
}

impl ViewCallbacks for ResizeGrip {
    /// The fill is resolved for the theme when it is drawn, a theme change
    /// has to draw it again.
    fn theme_changed(&mut self) {
        self.paint();
    }
}

impl ResizeGrip {
    /// The window has no frame of the system and can change its size: an
    /// own title bar on Windows or Linux, not maximized, not in full
    /// screen.
    pub fn needed() -> bool {
        Window::has_own_title_bar()
            && Platform::DESKTOP
            && !Platform::MAC
            && !Window::is_fullscreen()
            && !Window::is_maximized()
    }

    pub fn set_fill(mut self: Weak<Self>, fill: DynamicColor) {
        self.fill = Some(fill);
        self.paint();
    }

    /// The color of the icons of `WindowButtons` by default, so the two
    /// look like 1 frame.
    fn fill(&self) -> DynamicColor {
        self.fill.unwrap_or_else(|| TabRowColors::default().text)
    }

    /// The triangle of the corner: the right edge, the bottom edge and the
    /// line between their far ends.
    fn paint(&self) {
        self.triangle.remove_all_paths();
        let size = self.size();
        if size.width <= 0.0 || size.height <= 0.0 {
            return;
        }
        self.triangle.add_path(
            [
                Point::new(size.width, 0.0),
                Point::new(size.width, size.height),
                Point::new(0.0, size.height),
            ],
            self.fill().resolve(),
        );
    }

    /// Only the triangle hides, the view keeps its size events and its
    /// place, so it sees when it is needed again.
    fn show_when_needed(self: Weak<Self>) {
        let shown = self.always_shown || Self::needed();
        if self.triangle.is_hidden() == shown {
            debug!("the resize grip is {}", if shown { "shown" } else { "hidden" });
            self.triangle.set_hidden(!shown);
        }
    }
}

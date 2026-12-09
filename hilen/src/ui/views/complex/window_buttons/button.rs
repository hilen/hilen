use crate::{
    self as hilen,
    deps::{refs::Weak, vents::Event},
    gm::color::CLEAR,
    ui::{
        ImageView, Setup, UIImages, ViewCallbacks, ViewData, ViewTouch, view,
        views::complex::window_buttons::WindowButtonsColors,
    },
    window::Window,
};

/// The side of an icon, in points.
const ICON: f32 = 16.0;

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub(super) enum Control {
    #[default]
    Minimize,
    /// Maximizes the window, or gives it back its size before.
    Maximize,
    Close,
}

/// 1 button of `WindowButtons`: an icon in the middle and a fill under the
/// pointer, red for close.
#[view]
pub(super) struct WindowButton {
    pub(super) control: Control,
    pub(super) colors:  WindowButtonsColors,
    pub(super) tapped:  Event,

    #[init]
    icon: ImageView,
}

impl Setup for WindowButton {
    fn setup(self: Weak<Self>) {
        self.icon.place().center().size(ICON, ICON);
        self.enable_touch();
        self.enable_hover();
        self.touch().up_inside.sub(self, move || self.tapped.trigger(()));
        self.touch().hovered.val(self, move |_| self.paint());
    }
}

impl ViewCallbacks for WindowButton {
    /// The icon is an SVG with the color written in, a theme change has
    /// to tint it again.
    fn theme_changed(&mut self) {
        self.paint();
    }
}

impl WindowButton {
    /// Takes the control, the colors, the hover and the maximized state in.
    pub(super) fn paint(&self) {
        let colors = self.colors;
        let (fill, tint) = match (self.is_hovered(), self.control) {
            (false, _) => (None, colors.icon),
            (true, Control::Close) => (Some(colors.close_hovered), colors.close_icon_hovered),
            (true, _) => (Some(colors.hovered), colors.icon),
        };
        match fill {
            Some(fill) => self.set_color(fill),
            None => self.set_color(CLEAR),
        };
        let tint = tint.resolve();
        self.icon.set_image(match self.control {
            Control::Minimize => UIImages::minus(tint),
            Control::Maximize if Window::is_maximized() => UIImages::copy(tint),
            Control::Maximize => UIImages::square(tint),
            Control::Close => UIImages::x(tint),
        });
    }
}

use crate::{
    deps::refs::{Weak, main_lock::MainLock},
    gm::color::Color,
    text::Font,
    ui::{DynamicColor, UIColor},
};

static STYLE: MainLock<Option<SegmentedStyle>> = MainLock::new();

/// The look of every `SegmentedControl`. The default is the gray of Radix
/// Themes, a see through track with a pill on the picked segment, light and
/// dark. An app with its own palette sets one once at startup with
/// `apply_globally`, before any control is built.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct SegmentedStyle {
    /// The rounded track behind the segments.
    pub track:         UIColor,
    /// The pill of the picked segment.
    pub picked:        UIColor,
    /// The text of the picked segment, drawn a step bolder than the others.
    pub picked_text:   UIColor,
    /// The text of a segment that is not picked.
    pub text:          UIColor,
    /// The ring around the pill and the lines between segments.
    pub line:          UIColor,
    /// The fill of a segment that is not picked, under the pointer or a press.
    pub hover:         UIColor,
    /// The height of the control.
    pub height:        f32,
    /// The corners of the track and of the pill.
    pub corner_radius: f32,
    /// The ring around the pill, zero draws none.
    pub ring_width:    f32,
    /// The line between 2 segments that are not picked, zero draws none.
    pub line_width:    f32,
    /// How far a line between 2 segments stays from the top and the bottom.
    pub line_inset:    f32,
    pub text_size:     f32,
    /// The font of the picked text, none is Roboto at weight 500, or the
    /// default font in a build with no Roboto.
    pub picked_font:   Option<Weak<Font>>,
    /// The font of the other texts, none is the default font of the app.
    pub font:          Option<Weak<Font>>,
}

impl SegmentedStyle {
    // The track is the surface color of Radix with its gray-a3 over it, as
    // 1 color, so it stays see through over any ground like the original.
    pub const DEFAULT: Self = Self {
        track:         dynamic("#EEEEEEDB", "#383B3F4F"),
        picked:        dynamic("#FFFFFF", "#DDEAF814"),
        picked_text:   dynamic("#202020", "#EDEEF0"),
        text:          dynamic("#202020", "#EDEEF0"),
        line:          dynamic("#00000017", "#D3EDF81D"),
        hover:         dynamic("#00000006", "#D8F4F609"),
        height:        32.0,
        corner_radius: 4.0,
        ring_width:    1.0,
        line_width:    1.0,
        line_inset:    3.0,
        text_size:     14.0,
        picked_font:   None,
        font:          None,
    };

    pub fn apply_globally(self) {
        *STYLE.get_mut() = Some(self);
    }

    /// The style a segmented control is built with now.
    pub fn current() -> Self {
        STYLE.unwrap_or(Self::DEFAULT)
    }

    /// The test harness gives every test the default look and hands the
    /// app's own style back after the run.
    #[cfg(feature = "gpu")]
    pub(crate) fn take_global() -> Option<Self> {
        STYLE.get_mut().take()
    }

    #[cfg(feature = "gpu")]
    pub(crate) fn restore_global(style: Option<&Self>) {
        *STYLE.get_mut() = style.copied();
    }
}

impl Default for SegmentedStyle {
    fn default() -> Self {
        Self::DEFAULT
    }
}

const fn dynamic(light: &str, dark: &str) -> UIColor {
    UIColor::Dynamic(DynamicColor::new(Color::hex(light), Color::hex(dark)))
}

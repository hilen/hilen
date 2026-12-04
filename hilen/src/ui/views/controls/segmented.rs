use crate::{
    self as hilen,
    deps::{
        refs::{Weak, weak_from_ref},
        vents::Event,
    },
    gm::flat::CornerRadii,
    text::Font,
    ui::{Container, SegmentedStyle, Setup, ToolButton, ViewData, ViewSubviews, view},
};

/// A row of equal segments of which exactly 1 is picked, like the picker of
/// a period or a view mode. It fills the width it is given. The picked
/// segment is a pill with a ring and a bolder text, a thin line parts 2
/// segments that are not picked, like the segmented control of Radix Themes.
/// `changed` fires only for a tap of the user, with the picked index. Its
/// colors, sizes and fonts come from the global `SegmentedStyle` when it is
/// built, `set_style` gives 1 control its own.
#[view]
pub struct SegmentedControl {
    style:       SegmentedStyle,
    picked:      usize,
    segments:    Vec<Weak<ToolButton>>,
    /// The line at the left edge of each segment, inside it.
    lines:       Vec<Weak<Container>>,
    /// The picked index after a tap of the user.
    pub changed: Event<usize>,
}

impl SegmentedControl {
    /// Replaces the segments, the first one is picked.
    pub fn set_texts<T: ToString>(&self, texts: impl IntoIterator<Item = T>) -> &Self {
        let mut this = weak_from_ref(self);
        for mut segment in this.segments.drain(..) {
            segment.remove_from_superview();
        }
        this.lines.clear();
        for (index, text) in texts.into_iter().enumerate() {
            let segment = this.add_view::<ToolButton>();
            segment.set_text(text.to_string()).set_fills_width(true).set_centered(true);
            // The tiling gives it the height of the control.
            segment.place().drop_height();
            segment.on_tap(move || this.tapped(index));
            let line = segment.add_view::<Container>();
            this.segments.push(segment);
            this.lines.push(line);
        }
        this.picked = 0;
        self.apply_style();
        self
    }

    /// The look of this control alone, in place of the global style. The
    /// height of the style replaces the height the control was placed with.
    pub fn set_style(&self, style: SegmentedStyle) -> &Self {
        weak_from_ref(self).style = style;
        self.place().h(style.height);
        self.apply_style();
        self
    }

    pub fn style(&self) -> &SegmentedStyle {
        &self.style
    }

    /// Picks a segment with no `changed`. An index past the end is ignored.
    pub fn set_picked(&self, index: usize) -> &Self {
        if index < self.segments.len() {
            weak_from_ref(self).picked = index;
            self.show();
        }
        self
    }

    pub fn picked(&self) -> usize {
        self.picked
    }

    /// The text of the picked segment, empty with no segments.
    pub fn picked_text(&self) -> &str {
        self.segments.get(self.picked).map_or("", |segment| segment.text())
    }

    fn tapped(mut self: Weak<Self>, index: usize) {
        if index == self.picked {
            return;
        }
        self.picked = index;
        self.show();
        self.changed.trigger(index);
    }

    /// The parts of the style that do not change with the pick.
    fn apply_style(&self) {
        let style = self.style;
        self.set_color(style.track).set_corner_radius(style.corner_radius);
        for segment in &self.segments {
            segment
                .set_text_size(style.text_size)
                .set_tint(style.text)
                .set_on_tint(style.picked_text)
                .set_hover_color(style.hover)
                .set_pressed_color(style.hover)
                .set_on_color(style.picked)
                .set_on_hover_color(style.picked);
            segment.set_border_color(style.line);
        }
        for line in &self.lines {
            line.set_color(style.line);
            line.place().clear().l(0).w(style.line_width).tb(style.line_inset);
        }
        self.show();
    }

    fn show(&self) {
        let style = self.style;
        let last = self.segments.len().saturating_sub(1);
        for (index, segment) in self.segments.iter().enumerate() {
            let on = index == self.picked;
            segment.set_on(on);
            if on {
                segment.set_font(style.picked_font.unwrap_or_else(medium));
                segment
                    .set_corner_radius(style.corner_radius)
                    .set_border_width(style.ring_width);
            } else {
                segment.set_font(style.font.unwrap_or_else(Font::default));
                segment
                    .set_corner_radii(end_corners(index, last, style.corner_radius))
                    .set_border_width(0);
            }
        }
        // A line stands only between 2 segments that are not picked.
        for (index, line) in self.lines.iter().enumerate() {
            line.set_hidden(index == 0 || index == self.picked || index == self.picked + 1);
        }
    }
}

/// Roboto at weight 500, the default font in a build with no Roboto.
fn medium() -> Weak<Font> {
    #[cfg(feature = "font-roboto")]
    {
        Font::medium()
    }
    #[cfg(not(feature = "font-roboto"))]
    {
        Font::default()
    }
}

/// The fill of a segment that is not picked reaches the rounded ends of the
/// track and is square between 2 segments.
fn end_corners(index: usize, last: usize, radius: f32) -> CornerRadii {
    let left = if index == 0 { radius } else { 0.0 };
    let right = if index == last { radius } else { 0.0 };
    CornerRadii {
        top_left:     left,
        top_right:    right,
        bottom_left:  left,
        bottom_right: right,
    }
}

impl Setup for SegmentedControl {
    fn setup(mut self: Weak<Self>) {
        self.style = SegmentedStyle::current();
        self.place().h(self.style.height).all_hor();
        self.apply_style();
    }
}

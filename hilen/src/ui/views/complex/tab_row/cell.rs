use crate::{
    self as hilen,
    deps::{refs::Weak, vents::Event},
    gm::flat::CornerRadii,
    ui::{
        Label, Setup, TextAlignment, ViewData, ViewFrame, ViewTouch, view,
        views::complex::tab_row::TabRowStyle,
    },
};

/// The mark of an open tab that closes it.
const CLOSE_MARK: &str = "\u{00d7}";
/// The mark of a closed tab that brings it back.
const RESTORE_MARK: &str = "↺";

/// 1 tab of a `TabRow`: its title and its `×`, or the `↺` of a closed tab.
/// The row sets its frame. It is also the picture a drag carries, so it
/// draws itself from its data fields.
#[view]
pub(super) struct TabCell {
    /// A click on the tab, out of its `×`. A middle click reaches no view,
    /// the row hears it, see `TabRow::middle_pressed`.
    pub(super) clicked:       Event,
    pub(super) close_clicked: Event,

    pub(super) title:  String,
    pub(super) closed: bool,
    pub(super) picked: bool,
    pub(super) style:  TabRowStyle,
    /// The room before the title and the room of the mark at the right, in
    /// points.
    pub(super) lead:   f32,
    pub(super) mark:   f32,
    pub(super) radius: f32,

    #[init]
    pub(super) name:  Label,
    pub(super) close: Label,
}

impl Setup for TabCell {
    fn setup(self: Weak<Self>) {
        self.name.set_ellipsize(true).set_alignment(TextAlignment::Center);
        self.close.set_alignment(TextAlignment::Center);
        self.enable_touch();
        self.enable_hover();
        // After the tab, so a press on the mark reaches the mark first.
        self.close.enable_touch();
        self.close.enable_hover();
        self.touch().up_inside.sub(self, move || self.clicked.trigger(()));
        self.close.touch().up_inside.sub(self, move || self.close_clicked.trigger(()));
        self.touch().hover_within.val(self, move |_| self.paint());
        self.close.touch().hovered.val(self, move |_| self.paint());
        self.size_changed().sub(move || self.arrange());
        self.show();
    }
}

impl TabCell {
    /// The width of the whole title in the font of the row.
    pub(super) fn title_width(&self) -> f32 {
        self.name.content_size().width
    }

    /// Takes the data fields in: the text, the font and the colors.
    pub(super) fn show(self: Weak<Self>) {
        let style = self.style;
        for label in [self.name, self.close] {
            if let Some(font) = style.font {
                label.set_font(font);
            }
            label.set_text_size(style.text_size);
        }
        self.name.set_text(&self.title);
        self.close.set_text(if self.closed { RESTORE_MARK } else { CLOSE_MARK });
        self.set_corner_radii(CornerRadii {
            top_left:     self.radius,
            top_right:    self.radius,
            bottom_left:  0.0,
            bottom_right: 0.0,
        });
        self.arrange();
        self.paint();
    }

    fn arrange(self: Weak<Self>) {
        let size = self.size();
        let mark = self.mark.min(size.width);
        let lead = self.lead.min(size.width - mark).max(0.0);
        self.name
            .set_frame((lead, 0.0, (size.width - lead - mark).max(0.0), size.height));
        self.close.set_frame((size.width - mark, 0.0, mark, size.height));
    }

    fn paint(self: Weak<Self>) {
        let colors = self.style.colors;
        let hovered = self.is_hover_within();
        let (fill, text) = if self.closed {
            let fill = if hovered {
                colors.closed_hovered
            } else {
                colors.closed
            };
            (fill, colors.closed_text)
        } else if self.picked {
            (colors.selected, colors.selected_text)
        } else if hovered {
            (colors.hovered, colors.text)
        } else {
            (colors.tab, colors.text)
        };
        self.set_color(fill);
        self.name.set_text_color(text);
        let mark = if !self.closed && self.close.is_hovered() {
            colors.close_hovered
        } else {
            text
        };
        self.close.set_text_color(mark);
    }
}

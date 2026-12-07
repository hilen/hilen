use super::decor::MarkKind;
use crate::{
    deps::refs::Weak,
    gm::color::Color,
    text::Font,
    ui::{DynamicColor, UIColor, text_selection::SELECTION_COLOR},
};

/// The look of a `CodeEditor`, set with `CodeEditor::set_style`. Every
/// default color is a light and dark pair.
#[derive(Clone, Copy)]
pub struct CodeEditorStyle {
    pub text_size:     f32,
    /// The font of the code and the line numbers, `Font::mono()` when
    /// none. Columns line up only with a mono font.
    pub font:          Option<Weak<Font>>,
    /// Room between 2 lines on top of the line pitch of the font.
    pub line_spacing:  f32,
    /// Room between the gutter and the code.
    pub padding:       f32,
    pub background:    UIColor,
    /// The text of the code where no color run of the app is.
    pub text:          UIColor,
    /// The column of the line numbers.
    pub gutter:        UIColor,
    pub line_number:   UIColor,
    pub caret:         UIColor,
    pub selection:     UIColor,
    /// The lines of `set_highlight`.
    pub highlight:     UIColor,
    /// The line number and the message of a line with a mark, an error.
    pub mark:          UIColor,
    /// The background of a line with a mark.
    pub mark_line:     UIColor,
    /// The same 2 for a mark that is a warning.
    pub warning:       UIColor,
    pub warning_line:  UIColor,
    /// The same 2 for a mark that is a note.
    pub note:          UIColor,
    pub note_line:     UIColor,
    /// The background of every match of the find bar.
    pub find_match:    UIColor,
    /// The background of the current match, stronger than the others.
    pub find_current:  UIColor,
    /// The find bar over the top of the editor.
    pub find_bar:      UIColor,
    /// The fields of the find bar.
    pub find_field:    UIColor,
    /// The text of the fields and the buttons of the find bar.
    pub find_text:     UIColor,
    /// A toggle of the find bar that is on, like the one for the case.
    pub find_toggle:   UIColor,
    /// The list of completions: its ground, its border and the ground of
    /// its marked row. Its names have the color of `text`, their details
    /// the one of `line_number`.
    pub list:          UIColor,
    pub list_border:   UIColor,
    pub list_selected: UIColor,
    /// A text of `set_inlays`, which is no part of the file: its color
    /// and the color behind it.
    pub inlay:         UIColor,
    pub inlay_ground:  UIColor,
    /// The ground of an icon of `set_gutter_icon` under the pointer and
    /// while it is pressed.
    pub icon_hover:    UIColor,
    pub icon_pressed:  UIColor,
}

impl CodeEditorStyle {
    pub const DEFAULT: Self = Self {
        text_size:     14.0,
        font:          None,
        line_spacing:  4.0,
        padding:       8.0,
        background:    dynamic("#ffffff", "#0d1117"),
        text:          dynamic("#24292f", "#e6edf3"),
        gutter:        dynamic("#f6f8fa", "#161b22"),
        line_number:   dynamic("#8c959f", "#6e7681"),
        caret:         dynamic("#0969da", "#58a6ff"),
        selection:     UIColor::Plain(SELECTION_COLOR),
        highlight:     dynamic("#fff8c5", "#3b2e00"),
        mark:          dynamic("#cf222e", "#ff7b72"),
        mark_line:     dynamic("#ffebe9", "#3d1d1f"),
        warning:       dynamic("#9a6700", "#d29922"),
        warning_line:  dynamic("#fff1d6", "#3a2c12"),
        note:          dynamic("#0969da", "#58a6ff"),
        note_line:     dynamic("#ddf4ff", "#12233a"),
        find_match:    dynamic("#fff1a8", "#4d3d00"),
        find_current:  dynamic("#f9c513", "#9e6a03"),
        find_bar:      dynamic("#eaeef2", "#21262d"),
        find_field:    dynamic("#ffffff", "#0d1117"),
        find_text:     dynamic("#24292f", "#e6edf3"),
        find_toggle:   dynamic("#b6e3ff", "#1f6feb"),
        list:          dynamic("#ffffff", "#161b22"),
        list_border:   dynamic("#d0d7de", "#30363d"),
        list_selected: dynamic("#ddf4ff", "#1f3a5f"),
        inlay:         dynamic("#656d76", "#8b949e"),
        inlay_ground:  dynamic("#eef1f4", "#1c2129"),
        icon_hover:    dynamic("#e4e8ec", "#262c36"),
        icon_pressed:  dynamic("#d0d7de", "#30363d"),
    };

    /// The color of the number and the message of a mark, and the
    /// background of its line.
    pub(super) fn mark_colors(&self, kind: MarkKind) -> (UIColor, UIColor) {
        match kind {
            MarkKind::Error => (self.mark, self.mark_line),
            MarkKind::Warning => (self.warning, self.warning_line),
            MarkKind::Note => (self.note, self.note_line),
        }
    }

    pub(super) fn regular_font(&self) -> Weak<Font> {
        self.font.unwrap_or_else(Font::mono_or_default)
    }
}

impl Default for CodeEditorStyle {
    fn default() -> Self {
        Self::DEFAULT
    }
}

const fn dynamic(light: &str, dark: &str) -> UIColor {
    UIColor::Dynamic(DynamicColor::new(Color::hex(light), Color::hex(dark)))
}

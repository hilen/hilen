//! Where the message of a mark stands: after the code when it fits in 1
//! row there, else under the code from the indent of the line. A marked
//! line is as tall as its code and its message, so the lines of the editor
//! have tops of their own.

use unicode_width::UnicodeWidthChar;

use super::{
    decor::MarkKind,
    view::{BAR_ROOM, CodeEditor, columns_of},
};
use crate::{gm::LossyConvert, ui::ViewFrame};

/// The message of a mark starts this many chars after the code.
pub(super) const MESSAGE_GAP: usize = 3;
/// A message under the code wraps at the right edge, but never into fewer
/// chars than this, also under a line with a deep indent.
pub(super) const MIN_MESSAGE_ROOM: usize = 20;

/// The message of a mark as a row shows it.
pub(super) struct MarkLook<'a> {
    /// The lines the message wraps to, each on a row of its own.
    pub lines: Vec<&'a str>,
    pub kind:  MarkKind,
    /// The column the message starts at under the code, the indent of the
    /// line. None for a message after the code, from the row of the code
    /// down.
    pub under: Option<usize>,
}

impl MarkLook<'_> {
    /// How many rows the line takes with its message.
    pub(super) fn rows(&self) -> usize {
        self.lines.len().max(1) + usize::from(self.under.is_some())
    }
}

impl CodeEditor {
    /// The message of the mark on `line` in the lines it shows in. A
    /// message that fits in 1 row after the code stands there. Any other
    /// stands under the code from the indent of the line, wrapped at the
    /// right edge of the rows.
    pub(super) fn mark_look(&self, line: usize) -> Option<MarkLook<'_>> {
        let (message, kind) = self.decor.get(line)?.mark.as_ref()?;
        let shown = (self.table.width() - BAR_ROOM - self.columns.text_x) / self.columns.char_width;
        let shown: usize = shown.floor().max(0.0).lossy_convert();
        let code = self.widths.get(line).copied().unwrap_or(0);
        let after = shown.saturating_sub(code + MESSAGE_GAP);
        let lines = message_lines(message, after);
        if lines.len() == 1 {
            return Some(MarkLook {
                lines,
                kind: *kind,
                under: None,
            });
        }
        let text = self.text.line(line);
        let indent = columns_of(&text[..text.len() - text.trim_start().len()]);
        let room = shown.saturating_sub(indent).max(MIN_MESSAGE_ROOM);
        Some(MarkLook {
            lines: message_lines(message, room),
            kind:  *kind,
            under: Some(indent),
        })
    }

    /// How many rows `line` takes: 1, or as many as its code and its
    /// message take.
    pub(super) fn rows_of(&self, line: usize) -> usize {
        self.mark_look(line).map_or(1, |mark| mark.rows())
    }

    /// Where `line` starts, from the top of the first line.
    pub(super) fn line_top(&self, line: usize) -> f32 {
        let below: usize = self
            .marked_lines()
            .take_while(|marked| *marked < line)
            .map(|marked| self.rows_of(marked) - 1)
            .sum();
        (line + below).lossy_convert() * self.columns.row_height
    }

    /// The line at `y` from the top of the first line. A `y` under the
    /// last line gives a line past it.
    pub(super) fn line_at(&self, y: f32) -> usize {
        let row = self.columns.row_height;
        let mut below = 0;
        for marked in self.marked_lines() {
            let top: f32 = (marked + below).lossy_convert() * row;
            if y < top {
                break;
            }
            let rows = self.rows_of(marked);
            if y < top + rows.lossy_convert() * row {
                return marked;
            }
            below += rows - 1;
        }
        let rows: usize = (y / row).floor().max(0.0).lossy_convert();
        rows.saturating_sub(below)
    }

    /// The lines with a mark, from the top.
    fn marked_lines(&self) -> impl Iterator<Item = usize> + '_ {
        self.decor
            .iter()
            .enumerate()
            .filter(|(_, decor)| decor.mark.is_some())
            .map(|(line, _)| line)
    }
}

/// The lines `message` shows in, at most `room` chars wide. A line breaks
/// at a space, a word longer than a line at the char that does not fit,
/// and a line break of the message stays.
pub(super) fn message_lines(message: &str, room: usize) -> Vec<&str> {
    let room = room.max(1);
    let mut lines = Vec::new();
    for paragraph in message.split('\n') {
        let mut rest = paragraph.trim_end();
        if rest.is_empty() {
            lines.push(rest);
        }
        while !rest.is_empty() {
            let (line, next) = split_at_room(rest, room);
            lines.push(line.trim_end());
            rest = next.trim_start();
        }
    }
    lines
}

/// The first line of `text` at most `room` chars wide, and the text after
/// it.
fn split_at_room(text: &str, room: usize) -> (&str, &str) {
    let mut width = 0;
    let mut space = None;
    for (at, ch) in text.char_indices() {
        let next = width + ch.width().unwrap_or(0);
        if next > room {
            // A first char wider than the room still takes the line.
            let cut = match space {
                Some(space) if space > 0 => space,
                _ if at == 0 => ch.len_utf8(),
                _ => at,
            };
            return text.split_at(cut);
        }
        if ch == ' ' {
            space = Some(at);
        }
        width = next;
    }
    (text, "")
}

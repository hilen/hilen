//! Places in a text as the protocol names them: a line and a count of
//! units along it, bytes or UTF-16 units, whichever the editor asked for.

use std::{iter::once, ops::Range};

use lsp_types::{InitializeParams, Position, PositionEncodingKind};

use crate::error::Pos;

#[derive(Clone, Copy)]
pub enum Encoding {
    Utf8,
    Utf16,
}

impl Encoding {
    /// Bytes when the editor offers them. UTF-16 is what the protocol
    /// takes when nothing is said.
    pub fn picked(params: &InitializeParams) -> Self {
        let offered = params
            .capabilities
            .general
            .as_ref()
            .and_then(|general| general.position_encodings.as_ref());
        if offered.is_some_and(|kinds| kinds.contains(&PositionEncodingKind::UTF8)) {
            Self::Utf8
        } else {
            Self::Utf16
        }
    }

    pub fn kind(self) -> PositionEncodingKind {
        match self {
            Self::Utf8 => PositionEncodingKind::UTF8,
            Self::Utf16 => PositionEncodingKind::UTF16,
        }
    }

    fn units(self, text: &str) -> u32 {
        let count = match self {
            Self::Utf8 => text.len(),
            Self::Utf16 => text.encode_utf16().count(),
        };
        u32::try_from(count).unwrap_or(u32::MAX)
    }

    /// The byte of `line` that `units` units lead to, its end when the
    /// line is shorter.
    fn byte(self, line: &str, units: u32) -> usize {
        let units = usize::try_from(units).unwrap_or(usize::MAX);
        match self {
            Self::Utf8 => {
                let mut byte = units.min(line.len());
                while !line.is_char_boundary(byte) {
                    byte -= 1;
                }
                byte
            }
            Self::Utf16 => {
                let mut seen = 0;
                for (byte, c) in line.char_indices() {
                    if seen >= units {
                        return byte;
                    }
                    seen += c.len_utf16();
                }
                line.len()
            }
        }
    }
}

/// A text with the start of each of its lines.
pub struct Lines<'a> {
    text: &'a str,
    starts: Vec<usize>,
    encoding: Encoding,
}

impl<'a> Lines<'a> {
    pub fn new(text: &'a str, encoding: Encoding) -> Self {
        let after_breaks = text.match_indices('\n').map(|(at, _)| at + 1);
        Self {
            text,
            starts: once(0).chain(after_breaks).collect(),
            encoding,
        }
    }

    /// A line without its break, empty past the last line.
    fn line(&self, index: usize) -> &'a str {
        let Some(&start) = self.starts.get(index) else {
            return "";
        };
        let end = self
            .starts
            .get(index + 1)
            .map_or(self.text.len(), |next| next - 1);
        &self.text[start..end]
    }

    pub fn position(&self, byte: usize) -> Position {
        let byte = byte.min(self.text.len());
        // The first start is 0, so at least 1 start is not after the byte.
        let line = self.starts.partition_point(|start| *start <= byte) - 1;
        let before = &self.text[self.starts[line]..byte];
        Position::new(
            u32::try_from(line).unwrap_or(u32::MAX),
            self.encoding.units(before),
        )
    }

    /// The parts of a range of bytes on each of its lines, without the
    /// line breaks. Only a raw text goes over lines.
    pub fn pieces(&self, bytes: &Range<usize>) -> Vec<Range<usize>> {
        let mut pieces = Vec::new();
        let mut start = bytes.start;
        for (at, _) in self.text[bytes.clone()].match_indices('\n') {
            pieces.push(start..bytes.start + at);
            start = bytes.start + at + 1;
        }
        pieces.push(start..bytes.end);
        pieces
    }

    pub fn range(&self, bytes: &Range<usize>) -> lsp_types::Range {
        lsp_types::Range::new(self.position(bytes.start), self.position(bytes.end))
    }

    pub fn byte(&self, position: Position) -> usize {
        let index = usize::try_from(position.line).unwrap_or(usize::MAX);
        match self.starts.get(index) {
            Some(start) => start + self.encoding.byte(self.line(index), position.character),
            None => self.text.len(),
        }
    }

    /// The byte of a place the compiler names. It counts lines and chars
    /// from 1.
    pub fn byte_of(&self, pos: Pos) -> usize {
        let index = pos.line.saturating_sub(1);
        let Some(&start) = self.starts.get(index) else {
            return self.text.len();
        };
        let line = self.line(index);
        let along = line
            .char_indices()
            .nth(pos.column.saturating_sub(1))
            .map_or(line.len(), |(byte, _)| byte);
        start + along
    }
}

#[cfg(test)]
mod tests {
    use std::slice::from_ref;

    use super::*;
    use crate::error::Origin;

    // The comment holds 2 chars of 2 bytes each and 1 of 4 bytes, which is
    // 2 units in UTF-16.
    const TEXT: &str = "// да \u{1F600}\nfn main() {}\n";

    #[test]
    fn a_place_counts_in_the_units_of_the_editor() {
        let end_of_comment = TEXT.find('\n').unwrap();
        let bytes = Lines::new(TEXT, Encoding::Utf8);
        let units = Lines::new(TEXT, Encoding::Utf16);
        assert_eq!(bytes.position(end_of_comment), Position::new(0, 12));
        assert_eq!(units.position(end_of_comment), Position::new(0, 8));
        assert_eq!(bytes.byte(Position::new(0, 12)), end_of_comment);
        assert_eq!(units.byte(Position::new(0, 8)), end_of_comment);
    }

    #[test]
    fn a_range_over_lines_is_1_piece_for_each_line() {
        let text = "x = `a\n  bc\n`";
        let lines = Lines::new(text, Encoding::Utf16);
        let raw = text.find('`').unwrap()..text.len();
        assert_eq!(lines.pieces(&raw), [4..6, 7..11, 12..13]);
        let short = 0..1;
        assert_eq!(lines.pieces(&short), from_ref(&short));
    }

    #[test]
    fn the_second_line_starts_after_the_break() {
        let lines = Lines::new(TEXT, Encoding::Utf16);
        let main = TEXT.find("main").unwrap();
        assert_eq!(lines.position(main), Position::new(1, 3));
        assert_eq!(lines.byte(Position::new(1, 3)), main);
        assert_eq!(
            lines.byte_of(Pos {
                origin: Origin::Program,
                line: 2,
                column: 4
            }),
            main
        );
    }

    #[test]
    fn a_place_past_the_text_is_its_end() {
        let lines = Lines::new(TEXT, Encoding::Utf8);
        assert_eq!(lines.byte(Position::new(9, 0)), TEXT.len());
        assert_eq!(lines.byte(Position::new(1, 99)), TEXT.len() - 1);
        // A byte in the middle of a char steps back to its start.
        assert_eq!(lines.byte(Position::new(0, 4)), 3);
    }
}

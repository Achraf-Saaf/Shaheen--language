//! UTF-16 boundary contract between the compiler and the LSP layer.
//!
//! The compiler works in **bytes** (byte offsets) and in two column flavors:
//!   - `SourceManager`-derived spans (arena `SpanTable`): byte-based columns
//!   - legacy AST / lexer spans: char-based (scalar-value) columns
//!
//! LSP positions are **UTF-16 code units**, 0-based. Every Arabic letter is
//! one UTF-16 unit (so char/byte columns agree with UTF-16 for BMP text), but
//! supplementary characters (emoji 🚀, math alphanumerics) are two UTF-16
//! units. Getting this wrong silently underlines the wrong token in the IDE.
//!
//! This module is the ONLY place that converts between these coordinate
//! systems. The adapter layer must NOT re-derive columns.

use crate::source_manager::BytePos;

/// Precomputed byte offset of each line's start (0-based line numbers).
#[derive(Debug, Clone)]
pub struct LineIndex {
    /// Byte offset where line `i` starts. `line_starts[0] == 0`.
    pub line_starts: Vec<usize>,
}

impl LineIndex {
    pub fn build(source: &str) -> Self {
        let mut line_starts = Vec::new();
        line_starts.push(0);
        for (i, b) in source.bytes().enumerate() {
            if b == b'\n' {
                line_starts.push(i + 1);
            }
        }
        LineIndex { line_starts }
    }

    pub fn line_count(&self) -> usize {
        self.line_starts.len()
    }

    /// Byte offset of the start of the given 0-based line.
    pub fn line_start(&self, line: u32) -> Option<usize> {
        self.line_starts.get(line as usize).copied()
    }

    /// (start, end) byte offsets of a 0-based line, where `end` excludes the
    /// trailing newline / CRLF.
    pub fn line_bounds(&self, line: u32, source: &str) -> Option<(usize, usize)> {
        let start = self.line_start(line)?;
        let end = self
            .line_starts
            .get(line as usize + 1)
            .copied()
            .unwrap_or(source.len());
        // Strip trailing '\r' (CRLF) so the underline never covers it.
        let end = if end > start && source.as_bytes().get(end.wrapping_sub(1)) == Some(&b'\n') {
            if end > start + 1 && source.as_bytes().get(end.wrapping_sub(2)) == Some(&b'\r') {
                end - 2
            } else {
                end - 1
            }
        } else {
            end
        };
        Some((start, end))
    }

    /// Find the 0-based line containing a byte offset.
    pub fn line_of(&self, byte_offset: usize) -> usize {
        match self.line_starts.binary_search(&byte_offset) {
            Ok(i) => i,
            Err(i) => i.saturating_sub(1),
        }
    }
}

/// Central adapter for converting between compiler positions and UTF-16 positions.
pub struct Utf16Converter<'a> {
    source: &'a str,
    index: LineIndex,
}

impl<'a> Utf16Converter<'a> {
    pub fn new(source: &'a str) -> Self {
        Self {
            source,
            index: LineIndex::build(source),
        }
    }

    pub fn line_index(&self) -> &LineIndex {
        &self.index
    }

    /// Number of UTF-16 code units in the whole document.
    pub fn utf16_len(&self) -> usize {
        self.source.encode_utf16().count()
    }

    // ── ByteOffset → UTF-16 position ──────────────────────────────────────

    /// Convert an absolute byte offset to (0-based line, 0-based UTF-16 character).
    /// This is the canonical conversion for `SourceManager`/`BytePos` spans.
    pub fn byte_offset_to_utf16_pos(&self, byte_offset: usize) -> (u32, u32) {
        let mut byte_offset = byte_offset.min(self.source.len());
        while byte_offset > 0 && !self.source.is_char_boundary(byte_offset) {
            byte_offset -= 1;
        }
        let line = self.index.line_of(byte_offset);
        let line_start = self.index.line_starts[line];
        let prefix = &self.source[line_start..byte_offset];
        let col = prefix.encode_utf16().count();
        (line as u32, col as u32)
    }

    /// Convert a compiler `BytePos` into (0-based line, 0-based UTF-16 character).
    pub fn byte_pos_to_utf16_pos(&self, pos: BytePos) -> (u32, u32) {
        self.byte_offset_to_utf16_pos(pos.as_usize())
    }

    /// 1-based **byte** column on a 1-based line → 0-based UTF-16 character.
    /// (Arena `SpanTable` columns come from `SourceManager::line_col`, which is
    /// byte-based and 1-based.)
    pub fn byte_col_to_utf16(&self, line1: u32, byte_col1: u32) -> u32 {
        let (start, end) = match self.index.line_bounds(line1.saturating_sub(1), self.source) {
            Some(b) => b,
            None => return 0,
        };
        let mut byte = start + (byte_col1.saturating_sub(1)) as usize;
        byte = byte.min(end);
        // Back up to a char boundary so slicing cannot panic on a split char.
        while byte > start && !self.source.is_char_boundary(byte) {
            byte -= 1;
        }
        self.source[start..byte].encode_utf16().count() as u32
    }

    /// 1-based **char** column on a 1-based line → 0-based UTF-16 character.
    /// (Legacy AST `Span`/lexer positions are char-based and 1-based.)
    pub fn char_col_to_utf16(&self, line1: u32, char_col1: u32) -> u32 {
        let (start, end) = match self.index.line_bounds(line1.saturating_sub(1), self.source) {
            Some(b) => b,
            None => return 0,
        };
        let mut units: u32 = 0;
        let mut char_pos: u32 = 1;
        for ch in self.source[start..end].chars() {
            if char_pos >= char_col1 {
                break;
            }
            units += ch.len_utf16() as u32;
            char_pos += 1;
        }
        units
    }

    /// 1-based char column on a 1-based line → number of UTF-16 units of the
    /// token starting there, so a range end lands on the correct boundary.
    pub fn char_col_range_utf16(
        &self,
        line1: u32,
        start_char_col1: u32,
        len_chars: u32,
    ) -> (u32, u32) {
        let start = self.char_col_to_utf16(line1, start_char_col1);
        let end = self.char_col_to_utf16(line1, start_char_col1.saturating_add(len_chars));
        (start, end)
    }

    // ── UTF-16 position → ByteOffset ──────────────────────────────────────

    /// Convert an LSP (0-based line, 0-based UTF-16 character) to a byte offset.
    pub fn utf16_pos_to_byte_offset(&self, line0: u32, character0: u32) -> usize {
        let (start, end) = match self.index.line_bounds(line0, self.source) {
            Some(b) => b,
            None => return self.source.len(),
        };
        let mut units: u32 = 0;
        for (i, ch) in self.source[start..end].char_indices() {
            if units >= character0 {
                return start + i;
            }
            units += ch.len_utf16() as u32;
        }
        if units < character0 {
            return end;
        }
        end
    }

    /// UTF-16 (0-based) character of an absolute byte offset on its line.
    pub fn byte_pos_to_utf16_col(&self, pos: BytePos) -> u32 {
        self.byte_pos_to_utf16_pos(pos).1
    }

    /// Byte offset of a (0-based line, 0-based UTF-16 column) pair.
    pub fn utf16_col_to_byte_pos(&self, line: u32, utf16_col: u32) -> BytePos {
        BytePos::from_u32(self.utf16_pos_to_byte_offset(line, utf16_col) as u32)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn p(offset: usize) -> BytePos {
        BytePos::from_u32(offset as u32)
    }

    #[test]
    fn arabic_bmp_columns_match_utf16() {
        let text = "متغير اسم = abc";
        let conv = Utf16Converter::new(text);
        // bytes: متغير(10) ' '(1) اسم(6) ' '(1) '='(1) ' '(1) abc(3)
        // → abc starts at byte 20 (0-based).
        let (line, col) = conv.byte_offset_to_utf16_pos(20);
        assert_eq!((line, col), (0, 12));
        // Legacy char-column path agrees for BMP-only lines: 'a' is the 13th
        // character (1-based) → UTF-16 col 12.
        assert_eq!(conv.char_col_to_utf16(1, 13), 12);
        // SourceManager byte-column path: 1-based byte col of 'a' is 21.
        assert_eq!(conv.byte_col_to_utf16(1, 21), 12);
        // End of `abc` (byte 23) → UTF-16 col 15.
        assert_eq!(conv.byte_offset_to_utf16_pos(23), (0, 15));
    }

    #[test]
    fn mixed_arabic_latin() {
        let text = "متغير name = abc";
        let conv = Utf16Converter::new(text);
        // متغير(5 u16) + ' '(1) = 6; `name` starts at byte 11 → utf16 col 6.
        let (line, col) = conv.byte_offset_to_utf16_pos(11);
        assert_eq!((line, col), (0, 6));
    }

    #[test]
    fn emoji_surrogate_pair_adds_utf16_unit() {
        let text = "اطبع(\"🚀\" + abc)";
        let conv = Utf16Converter::new(text);
        // chars: ا ط ب ع ( " 🚀 "   +   a b c )
        //    idx: 0 1 2 3 4 5 6  7 8 9 10 11 12 13 14
        // UTF-16 units of prefix before 'a' (char idx 11, byte 18) = 11 BMP
        // units + 1 extra for 🚀 (2 units instead of 1) = 12.
        let (line, col) = conv.byte_offset_to_utf16_pos(18);
        assert_eq!(line, 0);
        assert_eq!(col, 12);
        // char-based path must also produce 12 (BMP prefix + surrogate).
        assert_eq!(conv.char_col_to_utf16(1, 12), 12);
    }

    #[test]
    fn emoji_col_naive_char_would_be_wrong() {
        let text = "اطبع(\"🚀\" + abc)";
        // Sanity: naive counting (1 unit per char) would say col 11.
        let chars_before_a = text[..text.find("abc").unwrap()].chars().count();
        assert_eq!(chars_before_a, 11);
    }

    #[test]
    fn multiline_lines_and_crlf() {
        let text = "س = 1\r\nمتغير اسم = abc\r\n";
        let conv = Utf16Converter::new(text);
        // Line 1 (0-based): starts after the first \r\n at byte 8.
        let (line, col) = conv.byte_offset_to_utf16_pos(8);
        assert_eq!((line, col), (1, 0));
        // Line 1 = `متغير اسم = abc`; `abc` starts at byte 28 → utf16 col 12.
        let (line2, col2) = conv.byte_offset_to_utf16_pos(28);
        assert_eq!((line2, col2), (1, 12));
        assert_eq!(conv.line_index().line_count(), 3);
        // CRLF must not leak into the line bounds.
        let (_, end) = conv.line_index().line_bounds(0, text).unwrap();
        assert_eq!(&text[..end], "س = 1");
    }

    #[test]
    fn utf16_pos_to_byte_roundtrip() {
        let text = "متغير name = \"🚀\"";
        let conv = Utf16Converter::new(text);
        for line in 0..conv.line_index().line_count() as u32 {
            let (_, end) = conv.line_index().line_bounds(line, text).unwrap();
            for (i, ch) in text[end..].chars().take(0).enumerate() {
                let _ = i;
                let _ = ch;
            }
        }
        let mut byte = 0usize;
        for (i, ch) in text.char_indices() {
            let _ = ch;
            byte = i;
        }
        let _ = byte;
        // Round-trip at positions that are character starts.
        let cases = [(0u32, 0u32), (0, 6), (0, 12)];
        for (line, col) in cases {
            let bo = conv.utf16_pos_to_byte_offset(line, col);
            let (l2, c2) = conv.byte_offset_to_utf16_pos(bo);
            assert_eq!((l2, c2), (line, col), "round-trip {:?}", (line, col));
        }
    }

    #[test]
    fn byte_col_handles_arabic_utf8() {
        let text = "متغير س = ";
        let conv = Utf16Converter::new(text);
        // '=' is at byte 14 (0-based); 1-based byte col = 15.
        // UTF-16 units before it = متغير(5) + ' '(1) + س(1) + ' '(1) = 8.
        assert_eq!(conv.byte_col_to_utf16(1, 15), 8);
    }
}

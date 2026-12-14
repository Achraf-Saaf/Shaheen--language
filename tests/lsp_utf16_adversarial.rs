//! Adversarial UTF-16 boundary probes for the LSP adapter.
//!
//! `lsp::unicode` is declared the ONLY byte/char ↔ UTF-16 conversion point
//! (src/lsp/unicode.rs banner). These tests attack its edges: empty input,
//! out-of-range lines/columns, mid-surrogate byte offsets, CRLF terminators,
//! BOM, and a full round-trip property over every character start.

use shahin::lsp::unicode::{LineIndex, Utf16Converter};

// =====================================================================
// Empty / degenerate input
// =====================================================================

#[test]
fn empty_source_is_safe() {
    let src = "";
    let c = Utf16Converter::new(src);
    assert_eq!(c.utf16_len(), 0);
    assert_eq!(c.line_index().line_count(), 1);
    assert_eq!(c.line_index().line_bounds(0, src), Some((0, 0)));
    assert_eq!(c.byte_offset_to_utf16_pos(0), (0, 0));
    assert_eq!(c.utf16_pos_to_byte_offset(0, 0), 0);
    // A line far beyond the document must clamp, never panic.
    assert_eq!(c.utf16_pos_to_byte_offset(99, 5), 0);
}

// =====================================================================
// Out-of-range positions clamp (no panic)
// =====================================================================

#[test]
fn out_of_range_positions_clamp() {
    let src = "سطر\n"; // 3 Arabic chars (6 bytes) + '\n' (1 byte) = 7 bytes
    let len = src.len();
    let c = Utf16Converter::new(src);

    // Byte offset beyond EOF clamps to the document end.
    assert_eq!(c.byte_offset_to_utf16_pos(len + 1000), (1, 0));
    // Line beyond the document → byte offset = source length.
    assert_eq!(c.utf16_pos_to_byte_offset(50, 0), len);
    // Column-based helpers on a missing line return 0, not a bogus value.
    assert_eq!(c.char_col_to_utf16(50, 1), 0);
    assert_eq!(c.byte_col_to_utf16(50, 1), 0);
}

#[test]
fn column_beyond_line_clamps_to_line_end() {
    let src = "عدد"; // ع د د = 3 chars, 6 bytes → 3 UTF-16 units
    let c = Utf16Converter::new(src);
    assert_eq!(c.utf16_pos_to_byte_offset(0, 999), src.len());
    assert_eq!(c.char_col_to_utf16(1, 999), 3);
    assert_eq!(c.byte_col_to_utf16(1, 999), 3);
}

// =====================================================================
// Supplementary characters (surrogate pairs) & mid-character offsets
// =====================================================================

#[test]
fn mid_surrogate_byte_offset_backs_up_to_char_boundary() {
    let src = "أ🚀ب"; // أ=2B, 🚀=4B (2 UTF-16 units), ب=2B
    let c = Utf16Converter::new(src);
    assert_eq!(c.byte_offset_to_utf16_pos(2), (0, 1)); // after أ
    assert_eq!(c.byte_offset_to_utf16_pos(3), (0, 1)); // byte inside 🚀 → back up
    assert_eq!(c.byte_offset_to_utf16_pos(6), (0, 3)); // after 🚀 (1 + 2 units)
    assert_eq!(c.byte_offset_to_utf16_pos(8), (0, 4)); // full length
    assert_eq!(c.utf16_len(), 4);
}

#[test]
fn utf16_len_equals_encode_utf16_count() {
    for src in ["abc🚀عد", "🚀🚀🚀", "عربي", "a\nb\r\nc"] {
        let c = Utf16Converter::new(src);
        assert_eq!(c.utf16_len(), src.encode_utf16().count(), "src={:?}", src);
    }
}

// =====================================================================
// CRLF terminators
// =====================================================================

#[test]
fn crlf_bounds_exclude_terminator() {
    let src = "س = 1\r\nمتغير\r\n";
    let c = Utf16Converter::new(src);
    let (s, e) = c.line_index().line_bounds(0, src).unwrap();
    assert_eq!(&src[s..e], "س = 1", "CRLF must not leak into line bounds");
    assert!(!src[s..e].contains('\r'));
    // Following line starts exactly after the \r\n ("س = 1"=6B, CR=6, LF=7 → 8).
    assert_eq!(c.line_index().line_start(1), Some(8));
}

// =====================================================================
// BOM
// =====================================================================

#[test]
fn bom_counts_as_one_utf16_unit() {
    let src = "\u{FEFF}عدد"; // BOM (3B, 1 unit) + 3 Arabic chars (3 units)
    let c = Utf16Converter::new(src);
    assert_eq!(c.utf16_len(), 4);
    assert_eq!(
        c.byte_offset_to_utf16_pos(3),
        (0, 1),
        "position after BOM is col 1"
    );
}

// =====================================================================
// Round-trip property over every character start
// =====================================================================

#[test]
fn byte_to_utf16_to_byte_roundtrip_at_every_char_start() {
    let src = "متغير اسم = \"🚀\"\r\nمصطفى = 1";
    let c = Utf16Converter::new(src);
    for (i, ch) in src.char_indices() {
        // Bytes inside a line terminator belong to no token and are
        // intentionally non-round-trippable (line_bounds strips CR/LF).
        if ch == '\r' || ch == '\n' {
            continue;
        }
        let (l, col) = c.byte_offset_to_utf16_pos(i);
        let back = c.utf16_pos_to_byte_offset(l, col);
        assert_eq!(back, i, "round-trip failed at byte {} ({:?})", i, ch);
    }
}

#[test]
fn line_index_builds_correct_line_count() {
    assert_eq!(LineIndex::build("").line_count(), 1);
    assert_eq!(LineIndex::build("a").line_count(), 1);
    assert_eq!(LineIndex::build("a\n").line_count(), 2);
    assert_eq!(LineIndex::build("a\nb").line_count(), 2);
    assert_eq!(LineIndex::build("a\r\nb\r\n").line_count(), 3);
}

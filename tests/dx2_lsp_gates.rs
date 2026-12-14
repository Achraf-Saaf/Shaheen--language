//! DX-2 — Arabic Diagnostics gates (compiler → ToolingDiagnostic → LSP).
//!
//! Gate coverage (per DX-2 milestone spec):
//!   1. compiler diagnostics surfaced through the lint channel
//!   2. stable ToolingDiagnostic contract (UTF-16, 0-based)
//!   3. LSP conversion preserves range/code/message
//!   4. UTF-16 Arabic correctness (BMP + emoji surrogate pairs)
//!   5. mixed Arabic/Latin lines
//!   6. multiple diagnostics, order preserved (top-to-bottom)
//!   7. incremental update (didOpen → didChange) + clearing stale diagnostics
//!   8. ownership diagnostics with real positions
//!   9. no regressions in valid code (empty diagnostics ⇒ publish [])

use shahin::lsp::analysis::{ToolingDiagnostic, ToolingRange, ToolingSeverity};
use shahin::lsp::lint;

fn analyze(source: &str) -> Vec<ToolingDiagnostic> {
    lint::analyze(source, "file:///test.sh")
}

fn codes(diags: &[ToolingDiagnostic]) -> Vec<&str> {
    diags
        .iter()
        .map(|d| d.code.as_deref().unwrap_or("<none>"))
        .collect()
}

// ── 1/2/4/5: compiler diagnostics, UTF-16 Arabic, mixed lines ────────────

#[test]
fn unknown_identifier_arabic_range() {
    let diags = analyze("متغير اسم = abc");
    assert_eq!(
        diags.len(),
        1,
        "expected exactly one diagnostic, got {:?}",
        codes(&diags)
    );
    let d = &diags[0];
    assert_eq!(d.severity, ToolingSeverity::Error);
    assert_eq!(d.code.as_deref(), Some("E-UNKNOWN-NAME"));
    // `abc` is at UTF-16 col 12 on line 0 (متغير اسم =  → 12 units).
    assert_eq!(d.range.start_line, 0);
    assert_eq!(d.range.start_character, 12, "underline must start at `abc`");
    assert!(d.range.end_character > d.range.start_character);
    assert!(d.message.contains("abc") || d.message.contains("غير معرّف"));
}

#[test]
fn type_mismatch_code() {
    let diags = analyze("متغير س = 5 + \"مرحبا\"");
    assert!(!diags.is_empty(), "type mismatch must be reported");
    assert_eq!(codes(&diags), vec!["E-TYPE"]);
    assert_eq!(diags[0].range.start_line, 0);
}

#[test]
fn syntax_error_has_position() {
    let diags = analyze("متغير س = ");
    assert!(
        !diags.is_empty(),
        "malformed statement must be a syntax error"
    );
    let d = &diags[0];
    // M1 (SH-UNIFICATION-01 phase 4): the parser emits stable `E1xxx` codes
    // (`E10001` generic, `E10002` illegal token, `E10003` unclosed block).
    // The contract is the stable family, not the historical `E-SYNTAX` label.
    let code = d.code.as_deref().unwrap_or("");
    assert!(
        code.starts_with("E1"),
        "syntax error must carry a stable E1xxx code, got {code:?}"
    );
    assert_eq!(d.range.start_line, 0);
    // The caret must land somewhere on the line (not at a bogus huge column).
    assert!(d.range.start_character <= "متغير س = ".encode_utf16().count() as u32);
}

// ── 3: LSP conversion is a UTF-16 passthrough ────────────────────────────

#[test]
fn adapter_preserves_utf16_range() {
    let diag = ToolingDiagnostic::error("خطأ عربي")
        .with_range(ToolingRange::new(2, 5, 2, 8))
        .with_code("E-UNKNOWN-NAME")
        .with_source("file:///test.sh");
    let lsp = shahin::lsp::adapter::convert_diagnostic(&diag, "file:///test.sh");
    assert_eq!(lsp.range.start.line, 2);
    assert_eq!(lsp.range.start.character, 5);
    assert_eq!(lsp.range.end.line, 2);
    assert_eq!(lsp.range.end.character, 8);
    assert_eq!(
        lsp.code,
        Some(lsp_types::NumberOrString::String("E-UNKNOWN-NAME".into()))
    );
    assert_eq!(lsp.severity, Some(lsp_types::DiagnosticSeverity::ERROR));
    assert_eq!(lsp.message, "خطأ عربي");
}

#[test]
fn utf16_emoji_double_unit_in_lint_channel() {
    // `اطبع("🚀")` contains a surrogate pair (2 UTF-16 units). An unknown
    // identifier on the same line must be reported at its true UTF-16 column.
    let diags = analyze("اطبع(\"🚀\"); abc");
    assert!(!diags.is_empty());
    let d = &diags[0];
    // Prefix `اطبع("🚀"); ` = 12 units, so `abc` starts at col 12.
    assert_eq!(d.range.start_line, 0);
    assert_eq!(
        d.range.start_character, 12,
        "emoji must count as TWO UTF-16 units"
    );
}

// ── 6: multiple diagnostics, order preserved ─────────────────────────────

#[test]
fn multiple_diagnostics_in_order() {
    let src = "متغير س1 = abc\nمتغير س2 = def";
    let diags = analyze(src);
    assert!(
        diags.len() >= 2,
        "two unknown identifiers must both be reported: {:?}",
        codes(&diags)
    );
    assert_eq!(diags[0].range.start_line, 0);
    assert_eq!(diags[1].range.start_line, 1);
    assert!(diags[0].range.start_line < diags[1].range.start_line);
    assert!(
        diags.iter().all(|d| d.code.is_some()),
        "every diagnostic must carry a stable code"
    );
}

// ── 8: ownership diagnostics with real positions ─────────────────────────

#[test]
fn use_after_move_positioned() {
    let src = concat!(
        "نوع خيار { ب(نص) }\n",
        "دالة foo() {\n",
        "    متغير س = خيار::ب(\"مرحبا\")\n",
        "    متغير س2 = س\n",
        "    طابق س {\n",
        "        خيار::ب(ع) => { }\n",
        "    }\n",
        "}",
    );
    let diags = analyze(src);
    assert!(
        !diags.is_empty(),
        "use-after-move must be reported: {:?}",
        codes(&diags)
    );
    let d = &diags[0];
    assert_eq!(d.code.as_deref(), Some("E-USE-AFTER-MOVE"));
    assert_eq!(
        d.range.start_line, 4,
        "error must point at the `طابق س` line (0-based)"
    );
    assert!(
        d.range.start_character >= 7,
        "must underline `س` in the match line"
    );
}

#[test]
fn borrow_conflict_positioned() {
    let src = concat!(
        "دالة foo() {\n",
        "    متغير س = 5\n",
        "    متغير م = &س\n",
        "    س = 6\n",
        "}",
    );
    let diags = analyze(src);
    assert!(
        !diags.is_empty(),
        "borrow conflict must be reported: {:?}",
        codes(&diags)
    );
    let d = &diags[0];
    assert_eq!(d.code.as_deref(), Some("E-BORROW-CONFLICT"));
    assert_eq!(
        d.range.start_line, 3,
        "error must point at the mutation line (0-based)"
    );
}

#[test]
fn ownership_message_is_arabic_and_names_variable() {
    let src = concat!(
        "نوع خيار { ب(نص) }\n",
        "دالة foo() {\n",
        "    متغير س = خيار::ب(\"مرحبا\")\n",
        "    متغير س2 = س\n",
        "    طابق س {\n",
        "        خيار::ب(ع) => { }\n",
        "    }\n",
        "}",
    );
    let diags = analyze(src);
    assert!(!diags.is_empty());
    assert!(
        diags[0].message.contains('س'),
        "message must name the moved variable: {}",
        diags[0].message
    );
}

// ── 9: valid code ⇒ empty diagnostics (clear stale) ──────────────────────

#[test]
fn valid_source_is_empty() {
    assert!(
        analyze("متغير س = 5").is_empty(),
        "valid code must produce no diagnostics"
    );
    assert!(analyze("دالة foo() {\n    متغير س = 1 + 2\n}").is_empty());
}

// ── 7: incremental didOpen → didChange + clearing stale diagnostics ──────

#[test]
fn workspace_incremental_update_clears_stale() {
    use shahin::lsp::workspace::ShahinWorkspace;
    let mut ws = ShahinWorkspace::new();
    let uri = "file:///test.sh";

    ws.document_opened(uri.to_string(), "متغير اسم = abc".to_string());
    let bad = ws.diagnostics_for(uri);
    assert!(
        !bad.is_empty(),
        "open with an error must publish diagnostics"
    );

    ws.document_changed(uri.to_string(), "متغير س = 5".to_string());
    let good = ws.diagnostics_for(uri);
    assert!(
        good.is_empty(),
        "fixing the code must clear stale diagnostics (publish [])"
    );

    ws.document_closed(uri);
    assert!(ws.diagnostics_for(uri).is_empty());
}

// ── check_for_lsp entrypoint (used by existing tooling) ─────────────────

#[test]
fn check_for_lsp_uses_lint_channel() {
    let result = shahin::check_for_lsp("متغير اسم = abc").unwrap();
    assert_eq!(result.diagnostics.len(), 1);
    assert_eq!(
        result.diagnostics[0].code.as_deref(),
        Some("E-UNKNOWN-NAME")
    );

    let clean = shahin::check_for_lsp("متغير س = 5").unwrap();
    assert!(clean.diagnostics.is_empty());
}

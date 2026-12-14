// ═══════════════════════════════════════════════════════════════════════
// DX-4 HOVER PROBES — Arabic-first hover contract, written BEFORE the
// implementation. The lead's requirement: Shahin hover must not be an
// English hover that happens to work with Arabic; these probes lock in the
// Arabic + RTL + UTF-16 behavior from day one.
//
//   1. متغير عربي            → hover over an Arabic variable
//   2. دالة عربية            → hover over an Arabic function
//   3. struct field عربي     → hover over an Arabic field
//   4. parameter عربي        → hover over an Arabic parameter
//   5. type عربي             → hover over an Arabic type name
//   6. cursor داخل حرف عربي  → hover resolves at every interior column
//   7. cursor بين أحرف عربية → boundaries between Arabic letters
//   8. mixed Arabic/Latin    → hover works on Latin identifiers too
//   9. emoji قبل cursor      → emoji shifts UTF-16 columns, hover follows
//  10. syntax errors         → hover tolerates a mid-typing broken file
// ═══════════════════════════════════════════════════════════════════════

use shahin::lsp::contract::SymbolKind;
use shahin::lsp::symbols::hover;

// ── 1: متغير عربي ──────────────────────────────────────────────────────

#[test]
fn hover_over_arabic_variable() {
    let source = "متغير سرعة = 100\n";
    // `متغير ` = 6 UTF-16 units; سرعة spans [6, 11).
    let h = hover(source, "file:///p1.sha", (0, 7)).expect("hover over سرعة");
    assert_eq!(h.name, "سرعه", "lexer normalizes ة→ه in the identifier");
    assert_eq!(h.kind, SymbolKind::Variable);
    assert_eq!(
        h.type_info.as_ref().map(|t| t.qualified.as_str()),
        Some("عدد"),
        "variable type resolves to عدد"
    );
    let r = h.range.expect("hover range");
    assert_eq!(
        (r.start_line, r.start_character, r.end_line, r.end_character),
        (0, 6, 0, 10)
    );
}

// ── 2: دالة عربية ──────────────────────────────────────────────────────

#[test]
fn hover_over_arabic_function() {
    let source = "داله اضافه(س: عدد, ص: عدد) -> عدد {\n  ارجع س + ص\n}\n";
    // `داله ` = 5 units; اضافه spans [5, 10).
    let h = hover(source, "file:///p2.sha", (0, 6)).expect("hover over اضافه");
    assert_eq!(h.name, "اضافه");
    assert_eq!(h.kind, SymbolKind::Function);
    let detail = h.detail.expect("function detail");
    assert!(
        detail.contains("دالة("),
        "detail must render the signature: {detail}"
    );
    assert!(
        detail.contains("عدد"),
        "detail must mention the return type: {detail}"
    );
}

// ── 3: struct field عربي ───────────────────────────────────────────────

#[test]
fn hover_over_arabic_struct_field() {
    let source = "هيكل شخص { الاسم: نص, الوزن: عدد }\n";
    // `هيكل شخص { ` = 11 units; الاسم spans [11, 16).
    let h = hover(source, "file:///p3.sha", (0, 12)).expect("hover over الاسم");
    assert_eq!(h.name, "الاسم");
    assert_eq!(h.kind, SymbolKind::Field);
    assert_eq!(
        h.type_info.as_ref().map(|t| t.qualified.as_str()),
        Some("نص"),
        "field type resolves to نص"
    );
}

// ── 4: parameter عربي ──────────────────────────────────────────────────

#[test]
fn hover_over_arabic_parameter() {
    let source = "داله اضافه(س: عدد, ص: عدد) -> عدد {\n  ارجع س + ص\n}\n";
    // `داله اضافه(` = 11 units; parameter س spans [11, 12).
    let h = hover(source, "file:///p4.sha", (0, 12)).expect("hover over parameter س");
    assert_eq!(h.name, "س");
    assert_eq!(h.kind, SymbolKind::Parameter);
    assert_eq!(
        h.type_info.as_ref().map(|t| t.qualified.as_str()),
        Some("عدد")
    );
}

// ── 5: type عربي ───────────────────────────────────────────────────────

#[test]
fn hover_over_arabic_type_name() {
    let source = "هيكل شخص { الاسم: نص }\n\nمتغير ضيف = شخص { الاسم: \"م\" }\n";
    // Line 2: `متغير ضيف = ` = 12 units; the struct type usage شخص spans [12, 15).
    let h = hover(source, "file:///p5.sha", (2, 13)).expect("hover over شخص usage");
    assert_eq!(h.name, "شخص");
    assert_eq!(h.kind, SymbolKind::Struct);
}

// ── 6 + 7: cursor داخل / بين أحرف عربية ────────────────────────────────

#[test]
fn hover_resolves_at_every_interior_arabic_column() {
    let source = "متغير مرحبا = 5\n";
    // مرحبا spans UTF-16 [6, 11): every column inside (and the two inclusive
    // boundaries) must resolve to the identifier, never panic, never None.
    for col in 6..=11 {
        let h = hover(source, "file:///p6.sha", (0, col));
        assert_eq!(
            h.as_ref().map(|x| x.name.as_str()),
            Some("مرحبا"),
            "column {col} must resolve مرحبا"
        );
        assert_eq!(h.as_ref().map(|x| x.kind), Some(SymbolKind::Variable));
    }
}

#[test]
fn hover_after_keyword_between_arabic_letters() {
    // Cursor between the letters of the variable name (after the keyword).
    let source = "متغير مرحبا = 5\n";
    let h = hover(source, "file:///p6b.sha", (0, 9)).expect("hover inside مرحبا");
    assert_eq!(h.name, "مرحبا");
}

// ── 8: mixed Arabic / Latin ────────────────────────────────────────────

#[test]
fn hover_over_latin_identifier_in_arabic_source() {
    let source = "متغير englishVar = 5\nمتغير عربي = 10\n";
    // `متغير ` = 6 units; englishVar spans [6, 16).
    let h = hover(source, "file:///p7.sha", (0, 8)).expect("hover over englishVar");
    assert_eq!(h.name, "englishVar");
    assert_eq!(h.kind, SymbolKind::Variable);
}

// ── 9: emoji قبل موضع الـ cursor ───────────────────────────────────────

#[test]
fn hover_after_emoji_keeps_utf16_columns() {
    let source = "اطبع(\"🚀\", ترحيب)\nمتغير ترحيب = 5\n";
    // Line 0: اطبع(" = 6 units, 🚀 = 2 units (surrogate), `", ` = 3 units →
    // ترحيب spans [11, 16) even though it is only 5 chars.
    let h = hover(source, "file:///p8.sha", (0, 13)).expect("hover over ترحيب");
    assert_eq!(h.name, "ترحيب");
    assert_eq!(h.kind, SymbolKind::Variable);
    let r = h.range.expect("hover range");
    assert_eq!(
        (r.start_line, r.start_character, r.end_line, r.end_character),
        (0, 11, 0, 16),
        "hover range must be UTF-16-exact after an emoji"
    );
}

// ── 10: syntax errors أثناء الكتابة ────────────────────────────────────

#[test]
fn hover_survives_broken_mid_typing_file() {
    // Line 1 is an unterminated struct literal; hover must still answer on
    // both the struct declaration and the variable.
    let source = "هيكل شخص { الاسم: نص, العمر: عدد }\nمتغير زائر = شخص { الاسم: \"م\"\nمتغير ";
    let struct_h = hover(source, "file:///p10.sha", (0, 7)).expect("hover over شخص decl");
    assert_eq!(struct_h.name, "شخص");
    assert_eq!(struct_h.kind, SymbolKind::Struct);

    let var_h = hover(source, "file:///p10.sha", (1, 8)).expect("hover over زائر");
    assert_eq!(var_h.name, "زائر");
    assert_eq!(var_h.kind, SymbolKind::Variable);
}

// ── Bonus (keeps hover useful on unresolved/table names) ───────────────

#[test]
fn hover_over_keyword_shows_documentation() {
    let source = "متغير س = 5\n";
    let h = hover(source, "file:///p11.sha", (0, 2)).expect("hover over keyword");
    assert_eq!(h.kind, SymbolKind::Keyword);
    assert!(
        h.documentation.is_some(),
        "keywords carry Arabic documentation"
    );
}

#[test]
fn hover_over_builtin_shows_signature() {
    let source = "اطبع(\"مرحبا\")\n";
    let h = hover(source, "file:///p12.sha", (0, 3)).expect("hover over اطبع");
    assert_eq!(h.kind, SymbolKind::Builtin);
    assert!(h.detail.is_some(), "builtins carry a signature detail");
}

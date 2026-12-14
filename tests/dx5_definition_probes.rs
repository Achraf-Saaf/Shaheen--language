// ═══════════════════════════════════════════════════════════════════════
// DX-5 GO-TO-DEFINITION PROBES — Arabic-first definition contract, written
// BEFORE the implementation. Same philosophy as DX-4: not an English
// go-to-definition that happens to work with Arabic.
//
//   LSP Position → UTF-16→byte → Symbol Resolution → Definition Location
//                  → Tooling Contract → LSP Location
//
// The lead's cases:
//   1. متغير سرعة            → variable usage jumps to its definition
//   2. دالة عربية            → function usage jumps to its definition
//   3. parameter             → parameter usage jumps to its declaration
//   4. struct field          → field usage jumps to the field declaration
//   5. type عربي             → type usage jumps to the struct/enum definition
//   6. cross-file            → definition in another open document
//   7. mixed Arabic/Latin    → Latin identifiers resolve too
//   8. cursor داخل كلمة عربية→ every interior column resolves
//   9. emoji قبل cursor      → UTF-16 columns stay exact after emoji
//  10. broken source         → mid-typing files still define
//  11. shadowing             → the visible declaration wins per scope
//  12. member access         → field after `.` jumps to the field
//  13. تعريف غير موجود       → None, never a crash
//  14. Definition ≠ Hover    → definition targets the declaration token,
//                              hover targets the cursor token
// ═══════════════════════════════════════════════════════════════════════

use shahin::lsp::contract::{DefinitionInfo, SymbolKind};
use shahin::lsp::symbols::{definition, hover};

fn range4(d: &DefinitionInfo) -> (u32, u32, u32, u32) {
    let r = d.selection_range;
    (r.start_line, r.start_character, r.end_line, r.end_character)
}

// ── 1: متغير سرعة → تعريف المتغير ──────────────────────────────────────

#[test]
fn variable_usage_jumps_to_its_definition() {
    let source = "متغير سرعة = 100\nاطبع(سرعة)\n";
    // Line 1: `اطبع(` = 6 units; the usage سرعة spans [6, 10).
    let d = definition(source, "file:///d1.sha", (1, 7), &[]).expect("usage سرعة must resolve");
    assert_eq!(d.name, "سرعه", "lexer normalizes ة→ه");
    assert_eq!(d.kind, SymbolKind::Variable);
    assert_eq!(
        range4(&d),
        (0, 6, 0, 10),
        "definition = the declaration name token"
    );
    assert_eq!(d.uri, "file:///d1.sha");
}

// ── 2: استخدام دالة عربية → تعريف الدالة ──────────────────────────────

#[test]
fn function_usage_jumps_to_function_definition() {
    let source = "داله اضافه(س: عدد) -> عدد { ارجع س }\nاطبع(اضافه(2))\n";
    // Line 1: `اطبع(` = 6 units; اضافه spans [6, 11).
    let d = definition(source, "file:///d2.sha", (1, 7), &[]).expect("usage اضافه must resolve");
    assert_eq!(d.name, "اضافه");
    assert_eq!(d.kind, SymbolKind::Function);
    assert_eq!(range4(&d), (0, 5, 0, 10));
}

// ── 3: parameter → تعريف parameter ─────────────────────────────────────

#[test]
fn parameter_usage_jumps_to_parameter_declaration() {
    let source = "داله اضافه(س: عدد) -> عدد { ارجع س }\n";
    // The `س` inside the body sits at column 33.
    let d = definition(source, "file:///d3.sha", (0, 33), &[]).expect("body usage س must resolve");
    assert_eq!(d.name, "س");
    assert_eq!(d.kind, SymbolKind::Parameter);
    assert_eq!(range4(&d), (0, 11, 0, 12));
}

// ── 4: struct field → تعريف الحقل ──────────────────────────────────────

#[test]
fn field_member_access_jumps_to_field_definition() {
    let source = "هيكل شخص { الاسم: نص }\nمتغير ضيف = شخص { الاسم: \"م\" }\nاطبع(ضيف.الاسم)\n";
    // Line 2: `اطبع(ضيف.` = 10 units; الاسم spans [10, 15).
    let d = definition(source, "file:///d4.sha", (2, 12), &[]).expect("ضيف.الاسم must resolve");
    assert_eq!(d.name, "الاسم");
    assert_eq!(d.kind, SymbolKind::Field);
    assert_eq!(range4(&d), (0, 11, 0, 16));
}

// ── 5: استخدام type عربي → تعريف الـstruct/enum ───────────────────────

#[test]
fn struct_type_usage_jumps_to_struct_definition() {
    let source = "هيكل شخص { الاسم: نص }\nمتغير ضيف = شخص { الاسم: \"م\" }\n";
    // Line 1: `متغير ضيف = ` = 12 units; the type usage شخص spans [12, 15).
    let d =
        definition(source, "file:///d5.sha", (1, 13), &[]).expect("type usage شخص must resolve");
    assert_eq!(d.name, "شخص");
    assert_eq!(d.kind, SymbolKind::Struct);
    assert_eq!(range4(&d), (0, 5, 0, 8));
}

#[test]
fn enum_type_usage_jumps_to_enum_definition() {
    let source = "نوع لون { احمر, اخضر }\nمتغير ل = لون.احمر\n";
    // Line 1: `متغير ل = ` = 10 units; لون spans [10, 13).
    let d =
        definition(source, "file:///d5b.sha", (1, 11), &[]).expect("type usage لون must resolve");
    assert_eq!(d.name, "لون");
    assert_eq!(d.kind, SymbolKind::Enum);
    assert_eq!(range4(&d), (0, 4, 0, 7));
}

// ── 6: تعريف في ملف آخر → cross-file definition ────────────────────────

#[test]
fn cross_file_definition_resolves_in_another_open_document() {
    let source = "استورد \"utils\"\nاطبع(العمر)\n";
    // Line 1: `اطبع(` = 6 units; العمر spans [6, 11). Not declared here.
    let others = vec![(
        "file:///utils.sha".to_string(),
        "متغير العمر = 30\n".to_string(),
    )];
    let d = definition(source, "file:///main.sha", (1, 7), &others)
        .expect("cross-file العمر must resolve");
    assert_eq!(d.name, "العمر");
    assert_eq!(d.kind, SymbolKind::Variable);
    assert_eq!(
        d.uri, "file:///utils.sha",
        "definition lives in the other file"
    );
    assert_eq!(range4(&d), (0, 6, 0, 11));
}

// ── 7: mixed Arabic / Latin ────────────────────────────────────────────

#[test]
fn latin_identifier_usage_jumps_to_definition() {
    let source = "متغير count = 5\nاطبع(count)\n";
    // Line 1: count spans [6, 11).
    let d = definition(source, "file:///d7.sha", (1, 7), &[]).expect("count must resolve");
    assert_eq!(d.name, "count");
    assert_eq!(d.kind, SymbolKind::Variable);
    assert_eq!(range4(&d), (0, 6, 0, 11));
}

// ── 8: cursor داخل كلمة عربية ──────────────────────────────────────────

#[test]
fn every_interior_column_of_a_usage_resolves() {
    let source = "متغير مرحبا = 5\nاطبع(مرحبا)\n";
    // `اطبع(` = 5 UTF-16 units; the usage مرحبا spans [5, 10); every column
    // inside must jump to the same declaration — never panic, never None.
    for col in 5..=9 {
        let d = definition(source, "file:///d8.sha", (1, col), &[]);
        assert_eq!(
            d.as_ref().map(|x| x.name.as_str()),
            Some("مرحبا"),
            "column {col}"
        );
        assert_eq!(range4(&d.unwrap()), (0, 6, 0, 11));
    }
}

// ── 9: emoji قبل موضع المؤشر ───────────────────────────────────────────

#[test]
fn definition_after_emoji_keeps_utf16_columns() {
    let source = "اطبع(\"🚀\", ترحيب)\nمتغير ترحيب = 5\n";
    // Line 0: `اطبع("🚀", ` = 11 units; ترحيب spans [11, 16) (5 chars, emoji
    // cost an extra UTF-16 unit). The definition is on line 1 at [6, 11).
    let d = definition(source, "file:///d9.sha", (0, 13), &[]).expect("ترحيب usage must resolve");
    assert_eq!(d.name, "ترحيب");
    assert_eq!(d.kind, SymbolKind::Variable);
    assert_eq!(range4(&d), (1, 6, 1, 11));
}

// ── 10: broken / incomplete source ─────────────────────────────────────

#[test]
fn definition_survives_broken_mid_typing_file() {
    // Line 1 is an unterminated struct literal; the type usage on that very
    // line must still jump to the struct declaration on line 0.
    let source = "هيكل شخص { الاسم: نص, العمر: عدد }\nمتغير ضيف = شخص { الاسم: \"م\"\n";
    let d = definition(source, "file:///d10.sha", (1, 13), &[])
        .expect("broken file must still define شخص");
    assert_eq!(d.name, "شخص");
    assert_eq!(d.kind, SymbolKind::Struct);
    assert_eq!(range4(&d), (0, 5, 0, 8));
}

// ── 11: shadowing — متغيران بنفس الاسم في نطاقين ───────────────────────

#[test]
fn shadowed_inner_usage_jumps_to_inner_declaration() {
    let source = "متغير س = 1\n\nداله د() {\n  متغير س = 2\n  اطبع(س)\n}\nاطبع(س)\n";
    // Line 4: `  اطبع(` = 8 units; the inner usage س spans [8, 9).
    let d = definition(source, "file:///d11.sha", (4, 8), &[]).expect("inner س must resolve");
    assert_eq!(d.name, "س");
    assert_eq!(
        range4(&d),
        (3, 8, 3, 9),
        "inner usage → inner declaration (line 3)"
    );
}

#[test]
fn outer_usage_outside_scope_jumps_to_outer_declaration() {
    let source = "متغير س = 1\n\nداله د() {\n  متغير س = 2\n  اطبع(س)\n}\nاطبع(س)\n";
    // Line 6: `اطبع(` = 6 units; the outer usage س spans [6, 7) — OUTSIDE the
    // inner scope, so it must resolve to the global declaration, not the
    // shadowed inner one.
    let d = definition(source, "file:///d11b.sha", (6, 6), &[]).expect("outer س must resolve");
    assert_eq!(d.name, "س");
    assert_eq!(
        range4(&d),
        (0, 6, 0, 7),
        "outer usage → global declaration (line 0)"
    );
}

// ── 12: member access — شخص.الاسم ──────────────────────────────────────

#[test]
fn struct_literal_field_key_jumps_to_field_declaration() {
    let source = "هيكل شخص { الاسم: نص }\nمتغير ضيف = شخص { الاسم: \"م\" }\n";
    // Line 1: `متغير ضيف = شخص { ` = 18 units; the field key الاسم spans [18, 23).
    let d =
        definition(source, "file:///d12.sha", (1, 19), &[]).expect("field key الاسم must resolve");
    assert_eq!(d.name, "الاسم");
    assert_eq!(d.kind, SymbolKind::Field);
    assert_eq!(range4(&d), (0, 11, 0, 16));
}

// ── 13: تعريف غير موجود → None وليس crash ──────────────────────────────

#[test]
fn undefined_symbol_returns_none_without_crashing() {
    let source = "اطبع(غيرموجود)\n";
    // غيرموجود spans [6, 14) on line 0; no such declaration exists anywhere.
    assert!(definition(source, "file:///d13.sha", (0, 10), &[]).is_none());
    // Even mid-word, undefined names never panic.
    assert!(definition(source, "file:///d13.sha", (0, 8), &[]).is_none());
}

// ── 14: Definition ≠ Hover ─────────────────────────────────────────────

#[test]
fn definition_targets_declaration_while_hover_targets_cursor_token() {
    let source = "داله اضافه(س: عدد) -> عدد { ارجع س }\nاطبع(اضافه(2))\n";
    // Same usage position (1,7): the function is used on line 1.
    let d = definition(source, "file:///d14.sha", (1, 7), &[]).expect("definition");
    let h = hover(source, "file:///d14.sha", (1, 7)).expect("hover");
    assert_eq!(d.name, "اضافه");
    assert_eq!(h.name, "اضافه");
    // Definition → the DECLARATION name token (line 0).
    assert_eq!(range4(&d), (0, 5, 0, 10));
    // Hover → the CURSOR token (the usage on line 1). They MUST differ.
    let hr = h.range.expect("hover range");
    assert_eq!(
        (
            hr.start_line,
            hr.start_character,
            hr.end_line,
            hr.end_character
        ),
        (1, 5, 1, 10)
    );
    assert_ne!(
        (
            hr.start_line,
            hr.start_character,
            hr.end_line,
            hr.end_character
        ),
        range4(&d),
        "definition and hover must point at different tokens on a usage"
    );
}

#[test]
fn definition_and_hover_agree_on_the_declaration_itself() {
    let source = "داله اضافه(س: عدد) -> عدد { ارجع س }\n";
    // On the declaration token both features point at the same span.
    let d = definition(source, "file:///d14b.sha", (0, 6), &[]).expect("definition");
    let h = hover(source, "file:///d14b.sha", (0, 6)).expect("hover");
    let hr = h.range.expect("hover range");
    assert_eq!(
        (
            hr.start_line,
            hr.start_character,
            hr.end_line,
            hr.end_character
        ),
        range4(&d),
        "on a declaration, hover and definition share the name token"
    );
}

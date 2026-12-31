// ═══════════════════════════════════════════════════════════════════════
// DX-3 CLOSURE GATE — the lead's 10-case review before DX-3 is officially
// closed. Every case is a real Arabic editing scenario:
//
//   متغير س            → Arabic variable completion
//   ن.                 → struct member completion after a dot
//   كائن.أ             → member completion filtered by an Arabic prefix
//   كتابة ناقصة        → completion never dies mid-typing
//   UTF-16             → ranges / positions stay correct
//   Arabic + English   → mixed identifiers work in both directions
//   Arabic + emoji     → emoji shifts UTF-16 columns without breaking us
//   syntax errors      → completion keeps serving while the file is broken
//   shadowing          → the visible symbol wins over the shadowed one
//   scope              → out-of-scope symbols never leak into the list
// ═══════════════════════════════════════════════════════════════════════

use shahin::lsp::contract::{CompletionItem, SymbolKind};
use shahin::lsp::symbols::complete;

fn labels(items: &[CompletionItem]) -> Vec<&str> {
    items.iter().map(|i| i.label.as_str()).collect()
}

// ── 1: متغير س — Arabic variable completion ────────────────────────────

#[test]
fn arabic_variable_completion() {
    let source = "متغير سرعة = 100\n\n";
    // Cursor on the empty trailing line → no prefix → the variable is offered.
    let items = complete(source, "file:///c1.sha", (2, 0));
    let labs = labels(&items);
    // The lexer normalizes ة→ه, so سرعة is collected as "سرعه".
    assert!(labs.contains(&"سرعه"), "variable سرعة missing: {labs:?}");
}

#[test]
fn arabic_variable_prefix_filter() {
    let source = "متغير سرعة = 100\nمتغير سهل = 200\nمتغير قوة = 300\nس";
    // Trailing `س` is the user's typed prefix.
    let items = complete(source, "file:///c1b.sha", (3, 1));
    let labs = labels(&items);
    assert!(labs.contains(&"سرعه"), "سرعة must match prefix س: {labs:?}");
    assert!(labs.contains(&"سهل"), "سهل must match prefix س: {labs:?}");
    assert!(
        !labs.contains(&"قوه"),
        "قوة must NOT match prefix س: {labs:?}"
    );
}

// ── 2: ن. — struct member completion after a dot ───────────────────────

#[test]
fn struct_member_completion_after_dot() {
    let source = "هيكل نقطه { س: عدد, ص: عدد }\n\nمتغير ن = نقطه { س: 1, ص: 2 }\nن.";
    let items = complete(source, "file:///c2.sha", (3, 2));
    let labs = labels(&items);
    assert!(labs.contains(&"س"), "field س missing: {labs:?}");
    assert!(labs.contains(&"ص"), "field ص missing: {labs:?}");
    assert!(
        !labs.contains(&"نقطه"),
        "struct name must not be a member: {labs:?}"
    );
    assert!(
        items.iter().all(|i| i.kind == SymbolKind::Field),
        "member completion must only offer fields"
    );
}

// ── 3: كائن.أ — member completion filtered by prefix ───────────────────

#[test]
fn member_completion_with_arabic_prefix() {
    // Prefix الا must keep الاسم but drop الوزن (which starts with الو).
    let source =
        "هيكل شخص { الاسم: نص, الوزن: عدد }\n\nمتغير ضيف = شخص { الاسم: \"م\", الوزن: 70 }\nضيف.الا";
    // `ضيف.الا` = 7 UTF-16 units; cursor at the end → prefix "الا".
    let items = complete(source, "file:///c3.sha", (3, 7));
    let labs = labels(&items);
    assert!(
        labs.contains(&"الاسم"),
        "الاسم must match prefix الا: {labs:?}"
    );
    assert!(
        !labs.contains(&"الوزن"),
        "الوزن must NOT match prefix الا: {labs:?}"
    );
}

// ── 4: كتابة ناقصة — completion never dies mid-typing ─────────────────

#[test]
fn incomplete_typing_keeps_language_tables() {
    // Mid-typing statements that do not (yet) carry a member object must
    // keep offering the language tables.
    for (src, pos) in [
        ("متغير ", (0, 6)),
        ("متغير ن = ", (0, 9)),
        ("اذا (", (0, 4)),
        ("اطبع(ن.", (0, 6)),
    ] {
        let items = complete(src, "file:///c4.sha", pos);
        assert!(!items.is_empty(), "no completion at all for {src:?}");
    }
}

#[test]
fn member_access_on_unresolved_object_never_panics() {
    // `كائن.` / `ن.` before the object exists → no candidates, but no crash.
    for (src, pos) in [
        ("كائن.", (0, 5)),
        ("متغير ن = كائن.", (0, 15)),
        ("ن.", (0, 2)),
    ] {
        let _ = complete(src, "file:///c4b.sha", pos);
    }
}

// ── 5: UTF-16 — positions stay correct (exact ranges are asserted at the
//        contract level in src/lsp/symbols.rs closure_ranges_*) ─────────

#[test]
fn utf16_cursor_at_end_of_arabic_identifier() {
    let source = "متغير الترحيب = \"مرحبا\"\n";
    // "متغير " = 6 units, الترحيب = 7 units → spans [6, 13); cursor at 13.
    let items = complete(source, "file:///c5.sha", (0, 13));
    let labs = labels(&items);
    assert!(labs.contains(&"الترحيب"), "identifier at cursor: {labs:?}");
}

#[test]
fn utf16_emoji_before_the_cursor() {
    // An emoji consumes 2 UTF-16 units and sits on the SAME line before the
    // identifier at the cursor; byte→UTF-16 mapping must survive it.
    let source = "متغير مرحبا = 5\nاطبع(\"🚀\", مرحبا)\n";
    // Line 1: اطبع("🚀", مرحبا) → مرحبا spans UTF-16 [11, 16); cursor at 14.
    let items = complete(source, "file:///c5b.sha", (1, 14));
    let labs = labels(&items);
    assert!(labs.contains(&"مرحبا"), "after-emoji identifier: {labs:?}");
}

#[test]
fn utf16_emoji_mid_typing_keeps_tables() {
    // `متغير 🚀 ` is the user mid-typing a name after an emoji; the language
    // tables (and the prior line's declaration) must still come through.
    let source = "متغير ترحيب = \"🚀\"\nمتغير 🚀 ";
    let items = complete(source, "file:///c5c.sha", (1, 9));
    assert!(
        !items.is_empty(),
        "completion must survive emoji-heavy lines"
    );
    assert!(
        labels(&items).contains(&"متغير"),
        "keyword completion must survive the emoji line"
    );
}

// ── 6: Arabic + English — mixed identifiers work both ways ─────────────

#[test]
fn mixed_arabic_english_identifiers() {
    let source = "متغير enginePower = 100\nمتغير قوهSpeed = 200\n";
    let items = complete(source, "file:///c6.sha", (2, 0));
    let labs = labels(&items);
    assert!(
        labs.contains(&"enginePower"),
        "English identifier missing: {labs:?}"
    );
    assert!(
        labs.contains(&"قوهSpeed"),
        "mixed identifier missing: {labs:?}"
    );
}

#[test]
fn english_prefix_matches_mixed_identifier() {
    let source = "متغير enginePower = 100\nمتغير قوهSpeed = 200\nengine";
    let items = complete(source, "file:///c6b.sha", (2, 6));
    let labs = labels(&items);
    assert!(
        labs.contains(&"enginePower"),
        "engine… must match: {labs:?}"
    );
    assert!(
        !labs.contains(&"قوهSpeed"),
        "قوهSpeed must NOT match engine…: {labs:?}"
    );
}

#[test]
fn arabic_prefix_matches_mixed_identifier() {
    let source = "متغير enginePower = 100\nمتغير قوهSpeed = 200\nقوهS";
    let items = complete(source, "file:///c6c.sha", (2, 4));
    let labs = labels(&items);
    assert!(labs.contains(&"قوهSpeed"), "قوهS… must match: {labs:?}");
    assert!(
        !labs.contains(&"enginePower"),
        "enginePower must NOT match قوهS…: {labs:?}"
    );
}

// ── 8: syntax errors — completion keeps serving ────────────────────────

#[test]
fn syntax_errors_keep_completion_alive() {
    for src in [
        "هيكل { ",
        "داله ( { [ } )",
        "متغير س = ",
        "(((((",
        "متغير 🚀 = ",
    ] {
        let items = complete(src, "file:///c8.sha", (0, 0));
        assert!(!items.is_empty(), "no completion for broken doc {src:?}");
        assert!(
            items.iter().all(|i| !i.label.is_empty()),
            "labels must be non-empty for {src:?}"
        );
    }
}

#[test]
fn declarations_before_the_break_are_still_offered() {
    let source = "داله اجمع(س: عدد) -> عدد { ارجع س }\nمتغير زائر = شخص {";
    let items = complete(source, "file:///c8b.sha", (1, 99));
    let labs = labels(&items);
    assert!(
        labs.contains(&"اجمع"),
        "function before the break: {labs:?}"
    );
    assert!(
        labs.contains(&"زائر"),
        "variable on the broken line: {labs:?}"
    );
}

// ── 9: shadowing — the visible symbol wins ─────────────────────────────

#[test]
fn shadowing_offers_the_visible_symbol() {
    // Global اسم is عدد (from `1`); the local shadow is نص (from a string).
    // Inside the function the local must be the one offered.
    let source = "متغير اسم = 1\nداله عرض() {\n  متغير اسم = \"محلي\"\n  ارجع اسم\n}\n";
    let items = complete(source, "file:///c9.sha", (3, 99));
    let item = items
        .iter()
        .find(|i| i.label == "اسم")
        .expect("اسم must be offered");
    let detail = item.detail.as_deref().unwrap_or("");
    assert!(
        detail.contains("نص"),
        "local shadow (نص) must win over global (عدد): {detail}"
    );
}

#[test]
fn shadowing_outside_the_scope_keeps_the_global() {
    let source = "متغير اسم = 1\nداله عرض() {\n  متغير اسم = \"محلي\"\n  ارجع اسم\n}\n";
    // Cursor AFTER the function (on the empty trailing line) → the local
    // shadow is out of scope.
    let items = complete(source, "file:///c9b.sha", (5, 0));
    let item = items
        .iter()
        .find(|i| i.label == "اسم")
        .expect("اسم must be offered");
    let detail = item.detail.as_deref().unwrap_or("");
    assert!(
        detail.contains("عدد"),
        "outside the function the global (عدد) is the visible one: {detail}"
    );
}

// ── 10: scope — no out-of-scope symbols ────────────────────────────────

#[test]
fn out_of_scope_locals_do_not_leak() {
    let source = "داله الف_أ() {\n  متغير سريه = 1\n}\n\nداله الف_ب() {\n  متغير ظاهره = 2\n  ارجع ظاهره\n}\n";
    // Cursor inside الف_ب's body.
    let items = complete(source, "file:///c10.sha", (5, 2));
    let labs = labels(&items);
    assert!(labs.contains(&"ظاهره"), "in-scope local missing: {labs:?}");
    assert!(
        !labs.contains(&"سريه"),
        "out-of-scope local سريه must NOT leak into الف_ب: {labs:?}"
    );

    // Cursor inside الف_أ's body → the other function's local is hidden.
    let items2 = complete(source, "file:///c10.sha", (1, 2));
    let labs2 = labels(&items2);
    assert!(labs2.contains(&"سريه"), "in-scope local missing: {labs2:?}");
    assert!(
        !labs2.contains(&"ظاهره"),
        "out-of-scope local ظاهره must NOT leak into الف_أ: {labs2:?}"
    );
}

#[test]
fn nested_block_locals_stay_in_their_block() {
    let source = "داله عرض() {\n  اذا (1 == 1) {\n    متغير داخلي = 5\n  }\n  ارجع 0\n}\n";
    // Cursor after the if-block (on the return line) → the block local must
    // not appear; function-level symbols and keywords still do.
    let items = complete(source, "file:///c10b.sha", (4, 2));
    let labs = labels(&items);
    assert!(
        !labs.contains(&"داخلي"),
        "block-local داخلي must not leak past its block: {labs:?}"
    );
}

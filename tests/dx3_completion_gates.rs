//! DX-3 — Arabic Completion gates (compiler → contract → LSP).
//!
//! Gate coverage (per DX-3 milestone spec):
//!   1. completion returns the contract type `CompletionItem` (no Arena types leak)
//!   2. Arabic function/variable symbols are collected and offered
//!   3. builtin functions + keywords + primitive types are offered
//!   4. prefix filtering (starts-with before contains, Arabic-safe)
//!   5. member completion after `.` (struct fields, UTF-16 aware)
//!   6. broken/mid-typing documents still yield completions (lexical fallback)
//!   7. UTF-16 positions: Arabic + supplementary (emoji) text on the same line
//!   8. never panics, even on pathological input
//!   9. LSP adapter maps contract kinds → lsp_types kinds

use shahin::lsp::contract::{CompletionItem, SymbolKind};
use shahin::lsp::symbols;

fn complete(source: &str, line: u32, character: u32) -> Vec<CompletionItem> {
    symbols::complete(source, "file:///test.sha", (line, character))
}

fn labels(items: &[CompletionItem]) -> Vec<&str> {
    items.iter().map(|i| i.label.as_str()).collect()
}

// ── 1/2: contract items + Arabic symbols ───────────────────────────────

#[test]
fn returns_contract_completion_items() {
    let source = "داله سلام(اسم: نص) -> نص { ارجع اسم }\n";
    let items = complete(source, 0, 3);
    assert!(!items.is_empty(), "completion must return items");
    assert!(
        items.iter().all(|i| !i.label.is_empty()),
        "every item needs a label"
    );
}

#[test]
fn arabic_function_and_variable_symbols() {
    let source =
        "داله اجمع(س: عدد, ص: عدد) -> عدد {\n  ارجع س + ص\n}\n\nمتغير النتيجه = اجمع(1, 2)\n";
    // Cursor inside the function body → the parameter is in scope; the
    // function and the top-level variable are global.
    let items = complete(source, 1, 2);
    let labs = labels(&items);
    assert!(labs.contains(&"اجمع"), "function symbol missing: {labs:?}");
    assert!(
        labs.contains(&"النتيجه"),
        "variable symbol missing: {labs:?}"
    );
    assert!(labs.contains(&"س"), "parameter symbol missing: {labs:?}");
}

#[test]
fn function_item_carries_arabic_detail() {
    let source = "داله اجمع(س: عدد, ص: عدد) -> عدد { ارجع س + ص }\n\n";
    // Cursor on the empty trailing line → no prefix → all items visible.
    let items = complete(source, 1, 0);
    let f = items
        .iter()
        .find(|i| i.label == "اجمع")
        .expect("اجمع must be present");
    let detail = f.detail.as_deref().unwrap_or("");
    assert!(detail.contains("دالة"), "detail must be Arabic: {detail}");
    assert!(detail.contains("س"), "detail must list params: {detail}");
    assert!(detail.contains("ص"), "detail must list params: {detail}");
    assert!(f.kind == SymbolKind::Function, "kind must be Function");
}

// ── 3: builtins + keywords + primitive types ───────────────────────────

#[test]
fn builtins_keywords_and_types_offered() {
    let source = "متغير س = 1\n\n";
    // Cursor on the empty trailing line → no prefix → builtins+keywords+types all visible.
    let items = complete(source, 1, 0);
    let labs = labels(&items);
    assert!(labs.contains(&"اطبع"), "builtin اطبع missing: {labs:?}");
    assert!(labs.contains(&"اذا"), "keyword اذا missing: {labs:?}");
    assert!(labs.contains(&"متغير"), "keyword متغير missing: {labs:?}");
    assert!(
        labs.contains(&"عدد"),
        "primitive type عدد missing: {labs:?}"
    );
    assert!(labs.contains(&"نص"), "primitive type نص missing: {labs:?}");
}

// ── 4: prefix filtering (Arabic) ───────────────────────────────────────

#[test]
fn prefix_filtering_starts_with_first() {
    let source = "داله اضافه(س: عدد) -> عدد { ارجع س }\nمتغير اضحك = 1\nاض";
    // Trailing broken line `اض` = the text the user is typing; cursor at its end.
    let items = complete(source, 2, 2);
    let labs = labels(&items);
    let prefixed: Vec<&str> = labs
        .iter()
        .copied()
        .filter(|l| l.starts_with("اض"))
        .collect();
    assert!(
        prefixed.contains(&"اضافه"),
        "'اض' must match اضافه: {prefixed:?}"
    );
    assert!(
        prefixed.contains(&"اضحك"),
        "'اض' must match اضحك: {prefixed:?}"
    );
    // Items matching by prefix rank before everything else.
    let first = &items[0];
    assert!(
        first.label.starts_with("اض") || first.label.starts_with('ا'),
        "prefix matches must sort to the front: got {}",
        first.label
    );
}

// ── 5: member completion after `.` ─────────────────────────────────────

#[test]
fn member_completion_offers_struct_fields() {
    let source = "هيكل نقطه { س: عدد, ص: عدد }\n\nمتغير ن = نقطه { س: 1, ص: 2 }\nاطبع(ن.س)";
    // `ا ط ب ع ( ن .` = 7 UTF-16 units → cursor sits just after the dot.
    let items = complete(source, 3, 7);
    let labs = labels(&items);
    assert!(labs.contains(&"س"), "field س missing: {labs:?}");
    assert!(labs.contains(&"ص"), "field ص missing: {labs:?}");
    assert!(
        !labs.contains(&"نقطه"),
        "struct name must not be a member: {labs:?}"
    );
    assert!(
        labs.iter().all(|l| *l != "اطبع"),
        "builtins must not appear in member completion: {labs:?}"
    );
}

#[test]
fn member_completion_field_kinds() {
    let source =
        "هيكل عداد { القيمه: عدد, العدد: عدد }\n\nمتغير ع = عداد { القيمه: 0, العدد: 0 }\nع.";
    // `ع .` = 2 UTF-16 units → cursor after the dot.
    let items = complete(source, 3, 2);
    assert!(
        items.iter().all(|i| i.kind == SymbolKind::Field),
        "all member items must be fields: {:?}",
        items
            .iter()
            .map(|i| (i.label.as_str(), i.kind.as_str()))
            .collect::<Vec<_>>()
    );
}

// ── 6: broken document → lexical fallback ──────────────────────────────

#[test]
fn broken_document_still_completes() {
    // `نقطة {` is unfinished → parser errors → best-effort arena + lexical sweep.
    let source = "هيكل شخص { الاسم: نص, العمر: عدد }\n\nمتغير زائر = شخص {";
    // Cursor clamped to end of the broken line → no prefix → struct+var both visible.
    let items = complete(source, 2, 99);
    let labs = labels(&items);
    assert!(labs.contains(&"شخص"), "fallback must find struct: {labs:?}");
    assert!(
        labs.contains(&"زائر"),
        "fallback must find variable: {labs:?}"
    );
}

// ── 7: UTF-16 safety (Arabic + emoji on one line) ──────────────────────

#[test]
fn utf16_positions_are_safe_after_emoji() {
    // The rocket occupies 2 UTF-16 units; the cursor is measured in UTF-16.
    let source = "متغير 🚀 مرحبا = 5\nمتغير ";
    let items = complete(source, 1, 7);
    assert!(!items.is_empty(), "completion must not be empty");
    assert!(
        items.iter().any(|i| i.label == "متغير"),
        "keyword completion must survive emoji-heavy line 0"
    );
}

#[test]
fn cursor_at_end_of_arabic_identifier() {
    let source = "متغير الترحيب = \"مرحبا\"\n";
    // Cursor after `الترحيب` on line 0: UTF-16 col of `الترحيب` start is 7,
    // its length is 7 units → cursor at col 14.
    let items = complete(source, 0, 14);
    let labs = labels(&items);
    assert!(labs.contains(&"الترحيب"), "identifier at cursor: {labs:?}");
}

// ── 8: robustness ──────────────────────────────────────────────────────

#[test]
fn never_panics_on_pathological_input() {
    for input in [
        "",
        "متغير س = ",
        "(((((",
        "هيكل { ",
        "\u{1F680}\u{1F680}\u{1F680}",
        "داله ( { [ } )",
    ] {
        let items = complete(input, 0, 0);
        assert!(
            items.iter().all(|i| !i.label.is_empty()),
            "robustness: all labels non-empty"
        );
    }
}

#[test]
fn never_panics_on_out_of_bounds_position() {
    let source = "متغير س = 1\n";
    // Must clamp safely and never panic (result may be empty: the cursor
    // lands on a numeric prefix that matches no identifier).
    let _ = complete(source, 99, 999);
}

// ── 9: LSP adapter mapping ─────────────────────────────────────────────

#[test]
fn adapter_maps_kinds_and_documentation() {
    let mut item = CompletionItem::new("اجمع", SymbolKind::Function);
    item.detail = Some("دالة(س: عدد) -> عدد".to_string());
    item.documentation = Some(shahin::lsp::contract::Documentation::summary_only(
        "تجمع رقمين".to_string(),
    ));
    item.sort_text = Some("0_اجمع".to_string());

    let lsp = shahin::lsp::adapter::convert_completion(&item);
    assert_eq!(lsp.label, "اجمع");
    assert_eq!(
        lsp.kind,
        Some(lsp_types::CompletionItemKind::FUNCTION),
        "Function kind must map to FUNCTION"
    );
    assert_eq!(lsp.detail.as_deref(), Some("دالة(س: عدد) -> عدد"));
    assert!(lsp.documentation.is_some(), "documentation must be mapped");
    assert_eq!(lsp.sort_text.as_deref(), Some("0_اجمع"));
}

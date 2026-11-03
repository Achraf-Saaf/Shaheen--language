// ═══════════════════════════════════════════════════════════════════════
// DX-6 FIND-REFERENCES PROBES — Arabic-first references contract, written
// BEFORE the implementation. Stronger than DX-5: every usage, every shape,
// plus rename/shadowing semantics so DX-7 Rename consumes the SAME list
// instead of reinventing resolution.
//
//   LSP Position → UTF-16→byte → Symbol Resolution → ReferenceInfo[]
//                     (scope-aware, shadowing-correct, cross-file)
//                        → Tooling Contract → LSP Location[]
//
// The lead's cases:
//   1.  كل استخدام لمتغير عربي       → every usage of an Arabic variable
//   2.  كل استخدام لدالة عربية       → every usage of an Arabic function
//   3.  parameter                    → param decl + body usages
//   4.  struct field                 → decl + literal key + member access
//   5.  type عربي                    → struct type decl + usages
//   6.  cross-file                   → usages in main + decl in utils
//   7.  shadowing                    → only the visible binding's usages
//   8.  declaration                  → the contract ALWAYS includes it
//                                      (role=Declaration); the LSP handler
//                                      filters on include_declaration
//   9.  references داخل اذا ووالا    → usages inside if and else
//  10.  references داخل طابق        → usages inside match arms
//  11.  Arabic + Latin mixed         → each binding isolated by name
//  12.  broken source أثناء الكتابة → mid-typing still finds refs
//  13.  UTF-16 + emoji قبل reference → columns stay exact after emoji
//  14.  rename/shadowing semantics   → DX-7 rename set = Declaration+Usage
//                                      of ONE binding, never a shadowed one
//  15.  تعريف غير موجود              → empty Vec, never a crash
// ═══════════════════════════════════════════════════════════════════════

use shahin::lsp::contract::{ReferenceInfo, ReferenceRole};
use shahin::lsp::symbols::references;

fn r4(refs: &[ReferenceInfo]) -> Vec<(u32, u32, u32, u32, char)> {
    refs.iter()
        .map(|r| {
            (
                r.range.start_line,
                r.range.start_character,
                r.range.end_line,
                r.range.end_character,
                if r.role == ReferenceRole::Declaration {
                    'D'
                } else {
                    'U'
                },
            )
        })
        .collect()
}

// ── 1: كل استخدام لمتغير عربي ──────────────────────────────────────────

#[test]
fn every_usage_of_an_arabic_variable() {
    let source = "متغير سرعة = 100\nاطبع(سرعة)\nاطبع(سرعة + 1)\n";
    // `متغير ` = 6 units → decl سرعة [6,10) (4 chars). `اطبع(` = 5 units →
    // usages سرعة [5,9).
    let refs = references(source, "file:///r1.sha", (1, 7), &[]);
    assert_eq!(
        r4(&refs),
        vec![(0, 6, 0, 10, 'D'), (1, 5, 1, 9, 'U'), (2, 5, 2, 9, 'U'),],
        "declaration + every usage, in source order"
    );
    assert_eq!(refs[0].name, "سرعه", "lexer normalization ة→ه");
    assert_eq!(refs[0].kind, shahin::lsp::contract::SymbolKind::Variable);
}

// ── 2: كل استخدام لدالة عربية ──────────────────────────────────────────

#[test]
fn every_usage_of_an_arabic_function() {
    let source = "داله اضافه(س: عدد) -> عدد { ارجع س }\nاطبع(اضافه(2))\nاطبع(اضافه(3))\n";
    // decl اضافه [5,10); `اطبع(` = 5 units → call usages [5,10).
    let refs = references(source, "file:///r2.sha", (1, 7), &[]);
    assert_eq!(
        r4(&refs),
        vec![(0, 5, 0, 10, 'D'), (1, 5, 1, 10, 'U'), (2, 5, 2, 10, 'U'),]
    );
    assert_eq!(refs[0].kind, shahin::lsp::contract::SymbolKind::Function);
}

// ── 3: parameter ───────────────────────────────────────────────────────

#[test]
fn parameter_declaration_and_body_usages() {
    let source = "داله اضافه(س: عدد) -> عدد { ارجع س }\n";
    // param س [11,12); body usage س spans [33,34) (one UTF-16 unit).
    let refs = references(source, "file:///r3.sha", (0, 33), &[]);
    assert_eq!(r4(&refs), vec![(0, 11, 0, 12, 'D'), (0, 33, 0, 34, 'U'),]);
    assert_eq!(refs[0].kind, shahin::lsp::contract::SymbolKind::Parameter);
}

// ── 4: struct field ────────────────────────────────────────────────────

#[test]
fn struct_field_declaration_literal_key_and_member_access() {
    let source =
        "هيكل شخص { الاسم: نص, العمر: عدد }\nمتغير ضيف = شخص { الاسم: \"م\" }\nاطبع(ضيف.الاسم)\n";
    // field decl الاسم [11,16); literal key الاسم [18,23); `اطبع(ضيف.` = 9
    // units → member access الاسم [9,14).
    let refs = references(source, "file:///r4.sha", (2, 12), &[]);
    assert_eq!(
        r4(&refs),
        vec![(0, 11, 0, 16, 'D'), (1, 18, 1, 23, 'U'), (2, 9, 2, 14, 'U'),]
    );
    assert_eq!(refs[0].kind, shahin::lsp::contract::SymbolKind::Field);
}

// ── 5: type عربي ───────────────────────────────────────────────────────

#[test]
fn struct_type_declaration_and_its_usages() {
    let source =
        "هيكل شخص { الاسم: نص }\nمتغير ضيف = شخص { الاسم: \"م\" }\nمتغير اخر = شخص { الاسم: \"ب\" }\n";
    // decl شخص [5,8); `متغير ضيف = ` = 12 units → type usages [12,15).
    let refs = references(source, "file:///r5.sha", (1, 13), &[]);
    assert_eq!(
        r4(&refs),
        vec![(0, 5, 0, 8, 'D'), (1, 12, 1, 15, 'U'), (2, 12, 2, 15, 'U'),]
    );
    assert_eq!(refs[0].kind, shahin::lsp::contract::SymbolKind::Struct);
}

// ── 6: cross-file references ───────────────────────────────────────────

#[test]
fn cross_file_references_span_main_and_utils() {
    let source = "استورد \"utils\"\nاطبع(العمر)\nاطبع(العمر + 1)\n";
    let others = vec![(
        "file:///utils.sha".to_string(),
        "متغير العمر = 30\n".to_string(),
    )];
    // Cursor on the first usage in main; the declaration lives in utils.
    // العمر = 5 chars → usage [5,10); decl in utils `متغير العمر = 30` → [6,11).
    let refs = references(source, "file:///main.sha", (1, 7), &others);
    assert_eq!(refs.len(), 3, "2 usages in main + 1 declaration in utils");
    // Current document first, then the others in caller order.
    assert_eq!(
        r4(&refs[0..2]),
        vec![(1, 5, 1, 10, 'U'), (2, 5, 2, 10, 'U')]
    );
    assert_eq!(refs[0].uri, "file:///main.sha");
    assert_eq!(r4(&refs[2..3]), vec![(0, 6, 0, 11, 'D')]);
    assert_eq!(
        refs[2].uri, "file:///utils.sha",
        "declaration is reported in its own file"
    );
}

// ── 7: shadowing — النطاق المرئي فقط ───────────────────────────────────

#[test]
fn shadowed_inner_binding_references_exclude_the_outer_binding() {
    let source = "متغير س = 1\n\nداله د() {\n  متغير س = 2\n  اطبع(س)\n}\nاطبع(س)\n";
    // Cursor on the INNER usage (line 4, `  اطبع(` = 7 units → س [7,8)).
    let refs = references(source, "file:///r7.sha", (4, 8), &[]);
    assert_eq!(
        r4(&refs),
        vec![(3, 8, 3, 9, 'D'), (4, 7, 4, 8, 'U'),],
        "inner binding = inner declaration + inner usage ONLY"
    );
    // The global declaration (line 0) and the outer usage (line 6) belong to
    // a DIFFERENT binding and must never appear.
    let present: Vec<(u32, u32, u32, u32)> = refs
        .iter()
        .map(|r| {
            (
                r.range.start_line,
                r.range.start_character,
                r.range.end_line,
                r.range.end_character,
            )
        })
        .collect();
    assert!(
        !present.contains(&(0, 6, 0, 7)),
        "outer declaration must be excluded"
    );
    assert!(
        !present.contains(&(6, 6, 6, 7)),
        "outer usage must be excluded"
    );
}

// ── 8: declaration = جزء من مجموعة المراجع دائمًا ──────────────────────

#[test]
fn cursor_on_the_declaration_itself_returns_the_same_reference_set() {
    let source = "متغير سرعة = 100\nاطبع(سرعة)\nاطبع(سرعة + 1)\n";
    // Invoking references FROM the declaration name must report the exact
    // same set as invoking it from a usage (r1) — declaration included.
    let refs = references(source, "file:///r8.sha", (0, 7), &[]);
    assert_eq!(
        r4(&refs),
        vec![(0, 6, 0, 10, 'D'), (1, 5, 1, 9, 'U'), (2, 5, 2, 9, 'U'),],
        "declaration is part of the reference set by contract"
    );
}

// ── 9: references داخل اذا ووالا ───────────────────────────────────────

#[test]
fn usages_inside_if_and_else_branches_are_references() {
    let source = "متغير م = 5\nاذا م > 10 { اطبع(م) }\nوالا { اطبع(م) }\n";
    // decl م [6,7); line1: condition م [4,5) and if-body م [18,19);
    // line2: `والا { اطبع(` = 12 units → else-body م [12,13).
    let refs = references(source, "file:///r9.sha", (1, 4), &[]);
    assert_eq!(
        r4(&refs),
        vec![
            (0, 6, 0, 7, 'D'),
            (1, 4, 1, 5, 'U'),
            (1, 18, 1, 19, 'U'),
            (2, 12, 2, 13, 'U'),
        ],
        "if-condition, if-body and else-body usages are all references"
    );
}

// ── 10: references داخل طابق ───────────────────────────────────────────

#[test]
fn usages_inside_match_arms_are_references() {
    let source = "نوع لون { احمر, اخضر }\nمتغير ن = لون.احمر\nطابق ن {\n  احمر => اطبع(ن),\n  _ => اطبع(ن),\n}\n";
    // decl ن [6,7); `طابق ` = 5 units → subject ن [5,6); `  احمر => اطبع(` =
    // 15 units → arm ن [15,16); `  _ => اطبع(` = 12 units → arm ن [12,13).
    let refs = references(source, "file:///r10.sha", (2, 5), &[]);
    assert_eq!(
        r4(&refs),
        vec![
            (1, 6, 1, 7, 'D'),
            (2, 5, 2, 6, 'U'),
            (3, 15, 3, 16, 'U'),
            (4, 12, 4, 13, 'U'),
        ],
        "match subject + every arm-body usage"
    );
}

// ── 11: Arabic + Latin mixed ───────────────────────────────────────────

#[test]
fn latin_and_arabic_bindings_are_isolated_by_name() {
    let source = "متغير اسم = \"احمد\"\nمتغير name = \"sam\"\nاطبع(اسم)\nاطبع(name)\n";
    // Cursor on the latin usage (line 3): name spans [5,9) (`اطبع(` = 5 units,
    // 4 Latin chars); decl name [6,10).
    let refs = references(source, "file:///r11.sha", (3, 7), &[]);
    assert_eq!(r4(&refs), vec![(1, 6, 1, 10, 'D'), (3, 5, 3, 9, 'U')]);

    // And the Arabic binding stays untouched by the latin search.
    // اسم = 3 chars → decl [6,9); usage `اطبع(اسم)` → [5,8).
    let arabic = references(source, "file:///r11.sha", (2, 7), &[]);
    assert_eq!(r4(&arabic), vec![(0, 6, 0, 9, 'D'), (2, 5, 2, 8, 'U')]);
}

// ── 12: broken source أثناء الكتابة ────────────────────────────────────

#[test]
fn broken_mid_typing_file_still_reports_references() {
    // Line 1 is an unterminated `اذا` — the file is mid-typing.
    let source = "متغير العمر = 30\nاذا العمر > 18 { اطبع(\n";
    // decl العمر [6,11); `اذا ` = 4 units → usage العمر [4,9).
    let refs = references(source, "file:///r12.sha", (1, 4), &[]);
    assert_eq!(
        r4(&refs),
        vec![(0, 6, 0, 11, 'D'), (1, 4, 1, 9, 'U'),],
        "broken files keep arena + lexical fallback symbols"
    );
}

// ── 13: UTF-16 + emoji قبل reference ───────────────────────────────────

#[test]
fn emoji_before_the_reference_keeps_exact_utf16_columns() {
    let source = "اطبع(\"🚀\", ترحيب)\nاطبع(ترحيب)\nمتغير ترحيب = 5\n";
    // Line 0: `اطبع("🚀", ` = 11 units → ترحيب [11,16) (emoji costs an extra
    // UTF-16 unit). Line 1: [5,10). Line 2 decl: [6,11).
    let refs = references(source, "file:///r13.sha", (0, 13), &[]);
    assert_eq!(
        r4(&refs),
        vec![(0, 11, 0, 16, 'U'), (1, 5, 1, 10, 'U'), (2, 6, 2, 11, 'D'),],
        "all three occurrences, UTF-16 exact across the surrogate pair"
    );
}

// ── 14: rename/shadowing semantics (DX-7 readiness) ────────────────────

const SHADOW_SOURCE: &str = "متغير س = 1\n\nداله د() {\n  متغير س = 2\n  اطبع(س)\n}\nاطبع(س)\n";

fn spans(refs: &[ReferenceInfo]) -> Vec<(u32, u32, u32, u32, char)> {
    r4(refs)
}

#[test]
fn rename_set_of_the_inner_binding_is_exactly_its_declaration_and_usages() {
    // Cursor on the inner usage → rename must rewrite ONLY the inner binding.
    let inner = references(SHADOW_SOURCE, "file:///r14.sha", (4, 8), &[]);
    assert_eq!(spans(&inner), vec![(3, 8, 3, 9, 'D'), (4, 7, 4, 8, 'U')]);
}

#[test]
fn rename_set_of_the_outer_binding_never_touches_the_shadow() {
    // Cursor on the outer usage → rename must rewrite ONLY the outer binding.
    // Line 6 `اطبع(س)` → `اطبع(` = 5 units → س [5,6).
    let outer = references(SHADOW_SOURCE, "file:///r14.sha", (6, 6), &[]);
    assert_eq!(spans(&outer), vec![(0, 6, 0, 7, 'D'), (6, 5, 6, 6, 'U')]);
}

#[test]
fn the_two_rename_sets_are_disjoint() {
    // Same source, same name, two bindings — DX-7 must never mix them.
    let inner = references(SHADOW_SOURCE, "file:///r14.sha", (4, 8), &[]);
    let outer = references(SHADOW_SOURCE, "file:///r14.sha", (6, 6), &[]);
    let inner_keys: Vec<(u32, u32, u32, u32)> = inner
        .iter()
        .map(|r| {
            (
                r.range.start_line,
                r.range.start_character,
                r.range.end_line,
                r.range.end_character,
            )
        })
        .collect();
    let outer_keys: Vec<(u32, u32, u32, u32)> = outer
        .iter()
        .map(|r| {
            (
                r.range.start_line,
                r.range.start_character,
                r.range.end_line,
                r.range.end_character,
            )
        })
        .collect();
    for key in &inner_keys {
        assert!(
            !outer_keys.contains(key),
            "inner occurrence {key:?} must not be part of the outer rename set"
        );
    }
    for key in &outer_keys {
        assert!(
            !inner_keys.contains(key),
            "outer occurrence {key:?} must not be part of the inner rename set"
        );
    }
}

// ── 15: تعريف غير موجود → empty ────────────────────────────────────────

#[test]
fn undefined_symbol_returns_an_empty_list_without_crashing() {
    let source = "اطبع(غيرموجود)\n";
    assert!(references(source, "file:///r15.sha", (0, 10), &[]).is_empty());
    // Even mid-word, undefined names never panic.
    assert!(references(source, "file:///r15.sha", (0, 8), &[]).is_empty());
}

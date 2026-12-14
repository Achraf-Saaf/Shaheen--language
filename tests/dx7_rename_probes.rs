// ═══════════════════════════════════════════════════════════════════════
// DX-7 RENAME PROBES — Arabic-first rename contract, written
// AFTER DX-6 (references) is GREEN. Rename = references + new_name:
// every occurrence (Declaration + Usage) of the resolved binding is
// replaced, never a shadowed one.
//
//   LSP Position + new_name → UTF-16→byte → Symbol Resolution
//                     (scope-aware, shadowing-correct, cross-file)
//                     → ReferenceInfo[] → RenameTextEdit[] → WorkspaceEdit
//
// The lead's cases:
//   1.  rename متغير عربي            → all occurrences replaced
//   2.  rename دالة عربية            → all occurrences replaced
//   3.  rename parameter              → decl + body usages
//   4.  rename struct field           → decl + literal key + member access
//   5.  rename struct type            → decl + usages
//   6.  shadowing                     → only the visible binding renamed
//   7.  cross-file                    → occurrences in main + utils
//   8.  UTF-16 + emoji                → columns stay exact after emoji
//   9.  broken source                 → mid-typing still renames
//  10.  from declaration              → same rename set as from usage
//  11.  undefined symbol              → None, never a crash
//  12.  prepare_rename valid          → returns the identifier range
//  13.  prepare_rename undefined      → None
//  14.  rename_set disjoint           → shadowed bindings never mix
//  15.  Latin + Arabic isolated       → each binding only touches its own
// ═══════════════════════════════════════════════════════════════════════

use shahin::lsp::symbols::{prepare_rename, rename};

/// Extract (line, col_start, line, col_end, new_text) from each edit for easy assertion.
fn e7(edits: &[(u32, u32, u32, u32, &str)]) -> Vec<(u32, u32, u32, u32, String)> {
    edits
        .iter()
        .map(|(sl, sc, el, ec, nt)| (*sl, *sc, *el, *ec, nt.to_string()))
        .collect()
}

fn edits_to_tuple(
    edits: &[shahin::lsp::symbols::RenameTextEdit],
) -> Vec<(u32, u32, u32, u32, String, String)> {
    edits
        .iter()
        .map(|e| {
            (
                e.range.start_line,
                e.range.start_character,
                e.range.end_line,
                e.range.end_character,
                e.new_text.clone(),
                e.uri.clone(),
            )
        })
        .collect()
}

// ── 1: rename متغير عربي ─────────────────────────────────────────────

#[test]
fn rename_arabic_variable_all_occurrences_replaced() {
    let source = "متغير سرعة = 100\nاطبع(سرعة)\nاطبع(سرعة + 1)\n";
    // Cursor on the first usage (line 1): `اطبع(` = 5 units → سرعة [5,9).
    let edits = rename(source, "file:///r1.sha", (1, 7), "سرعة_جديده", &[]).unwrap();
    let tuples: Vec<(u32, u32, u32, u32, String)> = edits
        .iter()
        .map(|e| {
            (
                e.range.start_line,
                e.range.start_character,
                e.range.end_line,
                e.range.end_character,
                e.new_text.clone(),
            )
        })
        .collect();
    assert_eq!(
        tuples,
        e7(&[
            (0, 6, 0, 10, "سرعة_جديده"),
            (1, 5, 1, 9, "سرعة_جديده"),
            (2, 5, 2, 9, "سرعة_جديده"),
        ]),
        "declaration + every usage replaced with new name"
    );
}

// ── 2: rename دالة عربية ──────────────────────────────────────────────

#[test]
fn rename_arabic_function_all_occurrences_replaced() {
    let source = "داله اضافه(س: عدد) -> عدد { ارجع س }\nاطبع(اضافه(2))\nاطبع(اضافه(3))\n";
    // Cursor on the call usage (line 1): `اطبع(` = 5 units → اضافه [5,10).
    let edits = rename(source, "file:///r2.sha", (1, 7), "جمع", &[]).unwrap();
    let tuples: Vec<(u32, u32, u32, u32, String)> = edits
        .iter()
        .map(|e| {
            (
                e.range.start_line,
                e.range.start_character,
                e.range.end_line,
                e.range.end_character,
                e.new_text.clone(),
            )
        })
        .collect();
    assert_eq!(
        tuples,
        e7(&[
            (0, 5, 0, 10, "جمع"),
            (1, 5, 1, 10, "جمع"),
            (2, 5, 2, 10, "جمع"),
        ]),
        "decl + every call-site replaced"
    );
}

// ── 3: rename parameter ───────────────────────────────────────────────

#[test]
fn rename_parameter_decl_and_body_usages() {
    let source = "داله اضافه(س: عدد) -> عدد { ارجع س }\n";
    // Cursor on the body usage (line 0): `اطبع(` doesn't exist here.
    // Body usage س at [33,34).
    let edits = rename(source, "file:///r3.sha", (0, 33), "ع", &[]).unwrap();
    let tuples: Vec<(u32, u32, u32, u32, String)> = edits
        .iter()
        .map(|e| {
            (
                e.range.start_line,
                e.range.start_character,
                e.range.end_line,
                e.range.end_character,
                e.new_text.clone(),
            )
        })
        .collect();
    assert_eq!(
        tuples,
        e7(&[(0, 11, 0, 12, "ع"), (0, 33, 0, 34, "ع"),]),
        "param decl + body usage replaced"
    );
}

// ── 4: rename struct field ────────────────────────────────────────────

#[test]
fn rename_struct_field_decl_key_and_member_access() {
    let source =
        "هيكل شخص { الاسم: نص, العمر: عدد }\nمتغير ضيف = شخص { الاسم: \"م\" }\nاطبع(ضيف.الاسم)\n";
    // Cursor on the member access (line 2): `اطبع(ضيف.` = 9 units → الاسم [9,14).
    let edits = rename(source, "file:///r4.sha", (2, 12), "اللقب", &[]).unwrap();
    let tuples: Vec<(u32, u32, u32, u32, String)> = edits
        .iter()
        .map(|e| {
            (
                e.range.start_line,
                e.range.start_character,
                e.range.end_line,
                e.range.end_character,
                e.new_text.clone(),
            )
        })
        .collect();
    assert_eq!(
        tuples,
        e7(&[
            (0, 11, 0, 16, "اللقب"),
            (1, 18, 1, 23, "اللقب"),
            (2, 9, 2, 14, "اللقب"),
        ]),
        "field decl + literal key + member access"
    );
}

// ── 5: rename struct type ─────────────────────────────────────────────

#[test]
fn rename_struct_type_decl_and_usages() {
    let source =
        "هيكل شخص { الاسم: نص }\nمتغير ضيف = شخص { الاسم: \"م\" }\nمتغير اخر = شخص { الاسم: \"ب\" }\n";
    // Cursor on the type usage (line 1): `متغير ضيف = ` = 12 units → شخص [12,15).
    let edits = rename(source, "file:///r5.sha", (1, 13), "مخلوق", &[]).unwrap();
    let tuples: Vec<(u32, u32, u32, u32, String)> = edits
        .iter()
        .map(|e| {
            (
                e.range.start_line,
                e.range.start_character,
                e.range.end_line,
                e.range.end_character,
                e.new_text.clone(),
            )
        })
        .collect();
    assert_eq!(
        tuples,
        e7(&[
            (0, 5, 0, 8, "مخلوق"),
            (1, 12, 1, 15, "مخلوق"),
            (2, 12, 2, 15, "مخلوق"),
        ]),
        "struct type decl + two usages"
    );
}

// ── 6: shadowing — only the visible binding renamed ───────────────────

#[test]
fn rename_shadowed_inner_only_rewrites_inner_binding() {
    let source = "متغير س = 1\n\nداله د() {\n  متغير س = 2\n  اطبع(س)\n}\nاطبع(س)\n";
    // Cursor on the inner usage (line 4): `  اطبع(` = 7 units → س [7,8).
    let edits = rename(source, "file:///r6.sha", (4, 8), "ص", &[]).unwrap();
    let tuples: Vec<(u32, u32, u32, u32, String)> = edits
        .iter()
        .map(|e| {
            (
                e.range.start_line,
                e.range.start_character,
                e.range.end_line,
                e.range.end_character,
                e.new_text.clone(),
            )
        })
        .collect();
    assert_eq!(
        tuples,
        e7(&[(3, 8, 3, 9, "ص"), (4, 7, 4, 8, "ص"),]),
        "inner binding only: inner decl + inner usage"
    );
    // The outer declaration and outer usage must NOT appear.
    assert!(!tuples.iter().any(|t| t.0 == 0), "outer binding untouched");
    assert!(!tuples.iter().any(|t| t.0 == 6), "outer usage untouched");
}

#[test]
fn rename_shadowed_outer_only_rewrites_outer_binding() {
    let source = "متغير س = 1\n\nداله د() {\n  متغير س = 2\n  اطبع(س)\n}\nاطبع(س)\n";
    // Cursor on the outer usage (line 6): `اطبع(` = 5 units → س [5,6).
    let edits = rename(source, "file:///r6b.sha", (6, 6), "ص", &[]).unwrap();
    let tuples: Vec<(u32, u32, u32, u32, String)> = edits
        .iter()
        .map(|e| {
            (
                e.range.start_line,
                e.range.start_character,
                e.range.end_line,
                e.range.end_character,
                e.new_text.clone(),
            )
        })
        .collect();
    assert_eq!(
        tuples,
        e7(&[(0, 6, 0, 7, "ص"), (6, 5, 6, 6, "ص"),]),
        "outer binding only: outer decl + outer usage"
    );
    assert!(!tuples.iter().any(|t| t.0 == 3), "inner binding untouched");
    assert!(!tuples.iter().any(|t| t.0 == 4), "inner usage untouched");
}

// ── 7: cross-file rename ─────────────────────────────────────────────

#[test]
fn rename_cross_file_replaces_in_both_documents() {
    let source = "استورد \"utils\"\nاطبع(العمر)\nاطبع(العمر + 1)\n";
    let others = vec![(
        "file:///utils.sha".to_string(),
        "متغير العمر = 30\n".to_string(),
    )];
    // Cursor on the first usage in main (line 1): `اطبع(` = 5 → العمر [5,10).
    let edits = rename(source, "file:///main.sha", (1, 7), "العمر_الحقيقي", &others).unwrap();
    let tuples = edits_to_tuple(&edits);
    assert_eq!(tuples.len(), 3, "2 usages in main + 1 decl in utils");
    // All new_text must be the new name.
    for t in &tuples {
        assert_eq!(t.4, "العمر_الحقيقي");
    }
    // Check URIs: two in main, one in utils.
    let main_count = tuples.iter().filter(|t| t.5 == "file:///main.sha").count();
    let utils_count = tuples.iter().filter(|t| t.5 == "file:///utils.sha").count();
    assert_eq!(main_count, 2, "two occurrences in main");
    assert_eq!(utils_count, 1, "one declaration in utils");
}

// ── 8: UTF-16 + emoji before rename target ────────────────────────────

#[test]
fn rename_emoji_before_target_keeps_exact_utf16_columns() {
    let source = "اطبع(\"🚀\", ترحيب)\nاطبع(ترحيب)\nمتغير ترحيب = 5\n";
    // Line 0: `اطبع("🚀", ` = 11 units → ترحيب [11,16).
    let edits = rename(source, "file:///r8.sha", (0, 13), "تحية", &[]).unwrap();
    let tuples: Vec<(u32, u32, u32, u32, String)> = edits
        .iter()
        .map(|e| {
            (
                e.range.start_line,
                e.range.start_character,
                e.range.end_line,
                e.range.end_character,
                e.new_text.clone(),
            )
        })
        .collect();
    assert_eq!(
        tuples,
        e7(&[
            (0, 11, 0, 16, "تحية"),
            (1, 5, 1, 10, "تحية"),
            (2, 6, 2, 11, "تحية"),
        ]),
        "UTF-16 columns exact after surrogate-pair emoji"
    );
}

// ── 9: broken source — mid-typing ─────────────────────────────────────

#[test]
fn rename_broken_mid_typing_file_still_renames() {
    let source = "متغير العمر = 30\nاذا العمر > 18 { اطبع(\n";
    // Cursor on the usage (line 1): `اذا ` = 4 units → العمر [4,9).
    let edits = rename(source, "file:///r9.sha", (1, 6), "السن", &[]).unwrap();
    let tuples: Vec<(u32, u32, u32, u32, String)> = edits
        .iter()
        .map(|e| {
            (
                e.range.start_line,
                e.range.start_character,
                e.range.end_line,
                e.range.end_character,
                e.new_text.clone(),
            )
        })
        .collect();
    assert_eq!(
        tuples,
        e7(&[(0, 6, 0, 11, "السن"), (1, 4, 1, 9, "السن"),]),
        "broken file still produces correct rename edits"
    );
}

// ── 10: rename from the declaration itself ────────────────────────────

#[test]
fn rename_from_declaration_same_set_as_from_usage() {
    let source = "متغير سرعة = 100\nاطبع(سرعة)\nاطبع(سرعة + 1)\n";
    // From declaration (line 0, char 7 — inside the name token).
    let from_decl = rename(source, "file:///r10.sha", (0, 7), "جديد", &[]).unwrap();
    // From usage (line 1, char 7 — inside the name token).
    let from_usage = rename(source, "file:///r10.sha", (1, 7), "جديد", &[]).unwrap();
    // Both must produce the same edit ranges (just different order from
    // references — both include decl + usages).
    let decl_keys: Vec<(u32, u32, u32, u32)> = from_decl
        .iter()
        .map(|e| {
            (
                e.range.start_line,
                e.range.start_character,
                e.range.end_line,
                e.range.end_character,
            )
        })
        .collect();
    let usage_keys: Vec<(u32, u32, u32, u32)> = from_usage
        .iter()
        .map(|e| {
            (
                e.range.start_line,
                e.range.start_character,
                e.range.end_line,
                e.range.end_character,
            )
        })
        .collect();
    let mut sorted_decl = decl_keys.clone();
    sorted_decl.sort();
    let mut sorted_usage = usage_keys.clone();
    sorted_usage.sort();
    assert_eq!(
        sorted_decl, sorted_usage,
        "same rename set from decl or usage"
    );
}

// ── 11: undefined symbol → None ───────────────────────────────────────

#[test]
fn rename_undefined_symbol_returns_none() {
    let source = "اطبع(غيرموجود)\n";
    assert!(rename(source, "file:///r11.sha", (0, 10), "الجديد", &[]).is_none());
    // Even mid-word, undefined names never panic.
    assert!(rename(source, "file:///r11.sha", (0, 8), "الجديد", &[]).is_none());
}

// ── 12: prepare_rename valid → returns range ──────────────────────────

#[test]
fn prepare_rename_valid_returns_range() {
    let source = "متغير سرعة = 100\nاطبع(سرعة)\n";
    // Cursor on the usage (line 1, char 7).
    let result = prepare_rename(source, "file:///r12.sha", (1, 7), &[]);
    assert!(result.is_some(), "cursor on a valid symbol returns Some");
    let (range, name) = result.unwrap();
    assert_eq!(name, "سرعه", "normalized name");
    assert_eq!(range.start_line, 1);
    assert_eq!(range.start_character, 5);
    assert_eq!(range.end_line, 1);
    assert_eq!(range.end_character, 9);
}

// ── 13: prepare_rename undefined → None ───────────────────────────────

#[test]
fn prepare_rename_undefined_returns_none() {
    let source = "اطبع(غيرموجود)\n";
    assert!(prepare_rename(source, "file:///r13.sha", (0, 10), &[]).is_none());
}

// ── 14: rename sets of shadowed bindings are disjoint ──────────────────

#[test]
fn rename_sets_of_shadowed_bindings_are_disjoint() {
    let source = "متغير س = 1\n\nداله د() {\n  متغير س = 2\n  اطبع(س)\n}\nاطبع(س)\n";
    let inner = rename(source, "file:///r14.sha", (4, 8), "ص", &[]).unwrap();
    let outer = rename(source, "file:///r14.sha", (6, 6), "ص", &[]).unwrap();
    let inner_keys: Vec<(u32, u32, u32, u32)> = inner
        .iter()
        .map(|e| {
            (
                e.range.start_line,
                e.range.start_character,
                e.range.end_line,
                e.range.end_character,
            )
        })
        .collect();
    let outer_keys: Vec<(u32, u32, u32, u32)> = outer
        .iter()
        .map(|e| {
            (
                e.range.start_line,
                e.range.start_character,
                e.range.end_line,
                e.range.end_character,
            )
        })
        .collect();
    for key in &inner_keys {
        assert!(
            !outer_keys.contains(key),
            "inner edit {key:?} must not be part of the outer rename set"
        );
    }
    for key in &outer_keys {
        assert!(
            !inner_keys.contains(key),
            "outer edit {key:?} must not be part of the inner rename set"
        );
    }
}

// ── 15: Latin + Arabic isolated by name ───────────────────────────────

#[test]
fn rename_latin_and_arabic_bindings_are_isolated() {
    let source = "متغير اسم = \"احمد\"\nمتغير name = \"sam\"\nاطبع(اسم)\nاطبع(name)\n";
    // Rename the latin binding at usage (line 3): `اطبع(` = 5 → name [5,9).
    let latin = rename(source, "file:///r15.sha", (3, 7), "nom", &[]).unwrap();
    let latin_tuples: Vec<(u32, u32, u32, u32, String)> = latin
        .iter()
        .map(|e| {
            (
                e.range.start_line,
                e.range.start_character,
                e.range.end_line,
                e.range.end_character,
                e.new_text.clone(),
            )
        })
        .collect();
    assert_eq!(
        latin_tuples,
        e7(&[(1, 6, 1, 10, "nom"), (3, 5, 3, 9, "nom"),]),
        "only the latin binding renamed"
    );

    // Rename the arabic binding at usage (line 2): `اطبع(` = 5 → اسم [5,8).
    let arabic = rename(source, "file:///r15.sha", (2, 7), "كنية", &[]).unwrap();
    let arabic_tuples: Vec<(u32, u32, u32, u32, String)> = arabic
        .iter()
        .map(|e| {
            (
                e.range.start_line,
                e.range.start_character,
                e.range.end_line,
                e.range.end_character,
                e.new_text.clone(),
            )
        })
        .collect();
    assert_eq!(
        arabic_tuples,
        e7(&[(0, 6, 0, 9, "كنية"), (2, 5, 2, 8, "كنية"),]),
        "only the arabic binding renamed"
    );
}

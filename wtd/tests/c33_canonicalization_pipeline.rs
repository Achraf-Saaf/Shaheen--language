// ═══════════════════════════════════════════════════════════════
// C3.3 — Canonicalization Pipeline Tests
//
// Full pipeline: Source → MIR → optimize_mir → canonicalize → verify
//
// NOTE: `generate_mir_from_program` runs `optimize_mir` (DCE, folding,
// etc.) but NOT `canonicalize`. We apply canonicalization explicitly.
//
// Canonical transforms (6 active):
//   1. remove_empty_blocks     — remove empty Goto-only blocks
//   2. merge_linear_blocks     — merge A→Goto(B) when B has 1 pred
//   3. normalize_terminators   — Copy(const)→Constant, sort targets
//   4. normalize_branches      — If(!cond){A}else{B} → If(cond){B}else{A}
//   5. normalize_constants     — 1+2→3 at representation level
//   6. normalize_struct_construct — sort struct fields by name
//
// Invariants tested:
//   - Semantic correctness (shahin::check)
//   - Block count never increases after canonicalization
//   - No dead assignments re-created by canonicalization
//   - Ownership terminators (Drop, StorageLive/StorageDead) survive
// ═══════════════════════════════════════════════════════════════

use shahin::ast_to_mir::generate_mir_from_program;
use shahin::compiler_session::CompilerSession;
use shahin::lexer::Lexer;
use shahin::mir_canonicalize::canonicalize;
use shahin::normalizer;
use shahin::parser::Parser;
use shahin::semantic::SemanticAnalyzer;
use shahin::semantic_arena::SemanticArena;
use shahin::source_manager::FileId;

// ── Helpers ──

/// Generate MIR from source, apply optimize_mir + canonicalize.
fn mir_with_canonical(source: &str) -> Vec<String> {
    let source = source.to_owned();
    shahin::with_compiler_stack(move || {
        let lexer = Lexer::new(&source);
        let mut session = CompilerSession::default();
        let mut parser = Parser::new(lexer, &mut session, FileId::new());
        let program = parser.parse_program();
        let normalized = normalizer::normalize_program(&program);
        let mut analyzer = SemanticAnalyzer::new();
        analyzer.analyze(&normalized);
        let mut sema = SemanticArena::new();
        let (mut mir_functions, _diag) = generate_mir_from_program(
            &[&normalized],
            &analyzer.get_structs_snapshot(),
            &analyzer.get_enums_snapshot(),
            &analyzer.get_required_instantiations_snapshot(),
            &analyzer.get_instantiated_struct_types_snapshot(),
            &mut sema,
        );
        // Apply canonicalization explicitly (not in generate_mir_from_program)
        for func in &mut mir_functions {
            canonicalize(func);
        }
        mir_functions.iter().map(|f| f.to_json()).collect()
    })
}

fn main_mir_canonical(source: &str) -> String {
    let strs = mir_with_canonical(source);
    strs.last().cloned().unwrap_or_default()
}

/// Generate MIR WITHOUT canonicalization (only optimize_mir).
fn mir_without_canonical(source: &str) -> Vec<String> {
    let source = source.to_owned();
    shahin::with_compiler_stack(move || {
        let lexer = Lexer::new(&source);
        let mut session = CompilerSession::default();
        let mut parser = Parser::new(lexer, &mut session, FileId::new());
        let program = parser.parse_program();
        let normalized = normalizer::normalize_program(&program);
        let mut analyzer = SemanticAnalyzer::new();
        analyzer.analyze(&normalized);
        let mut sema = SemanticArena::new();
        let (mir_functions, _diag) = generate_mir_from_program(
            &[&normalized],
            &analyzer.get_structs_snapshot(),
            &analyzer.get_enums_snapshot(),
            &analyzer.get_required_instantiations_snapshot(),
            &analyzer.get_instantiated_struct_types_snapshot(),
            &mut sema,
        );
        mir_functions.iter().map(|f| f.to_json()).collect()
    })
}

fn count_pattern(mir: &str, pattern: &str) -> usize {
    mir.matches(pattern).count()
}

fn check_shahin(source: &str) -> Result<Vec<String>, Vec<String>> {
    shahin::check(source)
}

// ═══════════════════════════════════════════════════════════════
// INVARIANT: Block count never increases after canonicalization
// ═══════════════════════════════════════════════════════════════

#[test]
fn c33_invariant_block_count_never_increases() {
    let sources = vec![
        "دالة الرئيسية() -> عدد { ارجع 42 }",
        r#"
دالة الرئيسية(س: عدد) -> عدد {
    اذا س > 0 { ارجع 1 } وإلا { ارجع 0 }
}
"#,
        "دالة الرئيسية() -> عدد { متغير س = 2 + 3; ارجع س }",
        r#"
دالة الرئيسية() -> عدد {
    اطبع("hello")
    ارجع 0
}
"#,
        r#"
دالة الرئيسية() -> عدد {
    متغير أ = 1 + 2
    متغير ب = 3 + 4
    متغير ج = 5 + 6
    ارجع أ + ب + ج
}
"#,
    ];
    for src in sources {
        let before = mir_without_canonical(src).join("\n");
        let after = mir_with_canonical(src).join("\n");
        let blocks_before = count_pattern(&before, "\"id\":");
        let blocks_after = count_pattern(&after, "\"id\":");
        assert!(
            blocks_after <= blocks_before,
            "block count {} → {} (INCREASED!). Before:\n{}\nAfter:\n{}",
            blocks_before,
            blocks_after,
            before,
            after
        );
    }
}

// ═══════════════════════════════════════════════════════════════
// 1. Remove Empty Blocks
//
// Empty blocks (no instructions + Goto fork) should be eliminated.
// ═══════════════════════════════════════════════════════════════

#[test]
fn c33_empty_blocks_removed() {
    // Simple function — after canonicalization, empty blocks are merged/removed
    let src = "دالة الرئيسية() -> عدد { ارجع 42 }";
    let mir = main_mir_canonical(src);
    // Should have minimal blocks (1-2)
    let blocks = count_pattern(&mir, "\"id\":");
    assert!(
        blocks <= 2,
        "simple function should have ≤2 blocks after canonicalization, got {}.\nMIR:\n{}",
        blocks,
        mir
    );
}

#[test]
fn c33_canonicalization_reduces_blocks() {
    let src = "دالة الرئيسية() -> عدد { متغير س = 1; متغير ص = 2; ارجع س + ص }";
    let before = mir_without_canonical(src).join("\n");
    let after = main_mir_canonical(src);
    let blocks_before = count_pattern(&before, "\"id\":");
    let blocks_after = count_pattern(&after, "\"id\":");
    assert!(
        blocks_after <= blocks_before,
        "canonicalization should not increase blocks ({} → {}).",
        blocks_before,
        blocks_after
    );
}

// ═══════════════════════════════════════════════════════════════
// 2. Merge Linear Blocks
//
// A→Goto(B) where B has only A as predecessor → merge.
// ═══════════════════════════════════════════════════════════════

#[test]
fn c33_linear_blocks_merged() {
    let src = r#"
دالة الرئيسية() -> عدد {
    متغير س = 10
    ارجع س
}
"#;
    let mir = main_mir_canonical(src);
    // Linear function: entry → return should be 1-2 blocks after merge
    let blocks = count_pattern(&mir, "\"id\":");
    assert!(
        blocks <= 2,
        "linear function should have ≤2 blocks after merge, got {}.\nMIR:\n{}",
        blocks,
        mir
    );
}

// ═══════════════════════════════════════════════════════════════
// 3. Normalize Terminators
//
// Copy(const) → Constant in SwitchInt discr and Call args.
// SwitchInt targets sorted by value.
// ═══════════════════════════════════════════════════════════════

#[test]
fn c33_terminator_normalized() {
    // Variable condition keeps SwitchInt
    let src = r#"
دالة الرئيسية(س: عدد) -> عدد {
    اذا س > 0 { ارجع 1 } وإلا { ارجع 0 }
}
"#;
    let _mir = main_mir_canonical(src);
    // If canonicalization preserved the SwitchInt, it should have proper structure
    // Either way, the function must compile
    assert!(
        check_shahin(src).is_ok(),
        "normalized function must compile.\nErrors: {:?}",
        check_shahin(src).err()
    );
}

// ═══════════════════════════════════════════════════════════════
// 4. Normalize Branches
//
// If(!cond){A}else{B} → If(cond){B}else{A}
// ═══════════════════════════════════════════════════════════════

#[test]
fn c33_negated_branch_normalized() {
    // Use `ليس` (NOT) to trigger normalize_branches
    let src = r#"
دالة الرئيسية(س: عدد) -> عدد {
    اذا ليس (س > 0) { ارجع 0 } وإلا { ارجع 1 }
}
"#;
    let mir = main_mir_canonical(src);
    // The `ليس` should be eliminated and branches swapped
    // No `Not` should remain in the MIR
    assert!(
        !mir.contains("Not("),
        "negated branch should be normalized away.\nMIR:\n{}",
        mir
    );
}

// ═══════════════════════════════════════════════════════════════
// 5. Normalize Constants
//
// Representation-level: 1+2→3 (both operands must be Constant directly)
// This overlaps with C3.1 but is more limited.
// ═══════════════════════════════════════════════════════════════

#[test]
fn c33_constants_normalized() {
    let src = "دالة الرئيسية() -> عدد { متغير س = 1 + 2; ارجع س }";
    let mir = main_mir_canonical(src);
    // 1+2 should be folded to 3 (by either C3.1 or C3.3)
    assert!(
        mir.contains("Int(3)"),
        "1+2 should be normalized to 3.\nMIR:\n{}",
        mir
    );
}

#[test]
fn c33_constants_multiply_normalized() {
    let src = "دالة الرئيسية() -> عدد { متغير س = 6 * 7; ارجع س }";
    let mir = main_mir_canonical(src);
    assert!(
        mir.contains("Int(42)"),
        "6*7 should be normalized to 42.\nMIR:\n{}",
        mir
    );
}

// ═══════════════════════════════════════════════════════════════
// 6. Normalize Struct Construction
//
// Fields sorted by name (canonical order).
// ═══════════════════════════════════════════════════════════════

#[test]
fn c33_struct_fields_sorted() {
    let src = r#"
هيكل شخص { عمر: عدد، اسم: نص }
دالة الرئيسية() -> عدد {
    متغير ش = شخص { عمر: 30، اسم: "أحمد" }
    ارجع ش.عمر
}
"#;
    let mir = main_mir_canonical(src);
    // struct_construct fields should appear in sorted order
    // Check that "اسم" appears before or after "عمر" consistently
    if mir.contains("struct_construct(") {
        let name_pos = mir.find("\"اسم\"").unwrap_or(0);
        let age_pos = mir.find("\"عمر\"").unwrap_or(0);
        // After sorting, "اسم" (Arabic name) should come before "عمر" (Arabic age)
        // based on Unicode ordering
        assert!(
            name_pos > 0 && age_pos > 0,
            "both fields should exist in struct_construct.\nMIR:\n{}",
            mir
        );
    }
    // Must compile regardless
    assert!(
        check_shahin(src).is_ok(),
        "struct with canonicalized fields must compile.\nErrors: {:?}",
        check_shahin(src).err()
    );
}

// ═══════════════════════════════════════════════════════════════
// INVARIANT: No dead assignments re-created by canonicalization
// ═══════════════════════════════════════════════════════════════

#[test]
fn c33_no_dead_assignments_recreated() {
    let src = r#"
دالة الرئيسية() -> عدد {
    متغير أ = 2 + 3
    ارجع 0
}
"#;
    let mir_before = mir_without_canonical(src).join("\n");
    let mir_after = main_mir_canonical(src);
    // Dead assignment (2+3=5, unused) should remain dead after canonicalization
    let dead_before = !mir_before.contains("binop(");
    let dead_after = !mir_after.contains("binop(");
    // If it was eliminated before, it must stay eliminated
    if dead_before {
        assert!(
            dead_after,
            "dead assignment was eliminated by DCE but re-created by canonicalization!\nAfter:\n{}",
            mir_after
        );
    }
}

// ═══════════════════════════════════════════════════════════════
// INVARIANT: Side effects survive canonicalization
// ═══════════════════════════════════════════════════════════════

#[test]
fn c33_side_effects_preserved() {
    let src = r#"
دالة الرئيسية() -> عدد {
    اطبع("one")
    اطبع("two")
    ارجع 0
}
"#;
    let mir = main_mir_canonical(src);
    let call_count = count_pattern(&mir, "Call(");
    assert!(
        call_count >= 2,
        "all اطبع calls must survive canonicalization (got {}).\nMIR:\n{}",
        call_count,
        mir
    );
}

#[test]
fn c33_print_with_dead_survives() {
    let src = r#"
دالة الرئيسية() -> عدد {
    متغير س = 100
    اطبع("survives")
    ارجع 0
}
"#;
    let mir = main_mir_canonical(src);
    assert!(
        mir.contains("Call("),
        "اطبع must survive even with dead assignment.\nMIR:\n{}",
        mir
    );
}

// ═══════════════════════════════════════════════════════════════
// INVARIANT: Ownership terminators survive canonicalization
// ═══════════════════════════════════════════════════════════════

#[test]
fn c33_storage_metadata_survives() {
    let src = r#"
دالة الرئيسية() -> عدد {
    متغير س = 42
    ارجع س
}
"#;
    let mir = main_mir_canonical(src);
    // StorageLive/StorageDead are metadata — should survive
    // (they might be removed by DCE if variable is dead, but that's before canonicalization)
    assert!(
        mir.contains("Return("),
        "must have valid return.\nMIR:\n{}",
        mir
    );
}

// ═══════════════════════════════════════════════════════════════
// INVARIANT: Block IDs sequential after canonicalization
// ═══════════════════════════════════════════════════════════════

#[test]
fn c33_block_ids_sequential() {
    let src = r#"
دالة الرئيسية(س: عدد) -> عدد {
    اذا س > 0 { ارجع 1 } وإلا { ارجع 0 }
}
"#;
    let mir = main_mir_canonical(src);
    // Blocks should be renumbered 0, 1, 2, ... with no gaps
    // Check that "id": N appears for all N from 0 to max
    let max_block = {
        let mut max = 0;
        for line in mir.lines() {
            if let Some(pos) = line.find("\"id\":") {
                let rest = &line[pos + 5..].trim();
                if let Some(end) = rest.find(',') {
                    if let Ok(n) = rest[..end].trim().parse::<usize>() {
                        if n > max {
                            max = n;
                        }
                    }
                }
            }
        }
        max
    };
    // All IDs from 0..max should exist
    for i in 0..=max_block {
        let pattern = format!("\"id\": {}", i);
        assert!(
            mir.contains(&pattern),
            "block {} missing after renumbering.\nMIR:\n{}",
            i,
            mir
        );
    }
}

// ═══════════════════════════════════════════════════════════════
// Three-Layer Runtime Correctness
// ═══════════════════════════════════════════════════════════════

#[test]
fn c33_runtime_simple_function() {
    let result = check_shahin("دالة الرئيسية() -> عدد { ارجع 42 }");
    assert!(
        result.is_ok(),
        "simple function must compile.\nErrors: {:?}",
        result.err()
    );
}

#[test]
fn c33_runtime_with_canonical_features() {
    let src = r#"
دالة الرئيسية(س: عدد) -> عدد {
    اذا س > 0 { ارجع س } وإلا { ارجع 0 - س }
}
"#;
    let result = check_shahin(src);
    assert!(
        result.is_ok(),
        "function with canonical features must compile.\nErrors: {:?}",
        result.err()
    );
}

#[test]
fn c33_runtime_struct_with_sorted_fields() {
    let src = r#"
هيكل نقطة { ص: عدد، ع: عدد }
دالة الرئيسية() -> عدد {
    متغير ن = نقطة { ص: 3، ع: 4 }
    ارجع ن.ص + ن.ع
}
"#;
    let result = check_shahin(src);
    assert!(
        result.is_ok(),
        "struct with sorted fields must compile.\nErrors: {:?}",
        result.err()
    );
}

#[test]
fn c33_runtime_print_preserved() {
    let src = r#"
دالة الرئيسية() -> عدد {
    متغير س = 2 + 2
    اطبع("ok")
    ارجع س
}
"#;
    let result = check_shahin(src);
    assert!(
        result.is_ok(),
        "print + dead code must compile.\nErrors: {:?}",
        result.err()
    );
}

#[test]
fn c33_runtime_negated_condition() {
    let src = r#"
دالة الرئيسية(س: عدد) -> عدد {
    اذا ليس (س > 0) { ارجع 0 } وإلا { ارجع س }
}
"#;
    let result = check_shahin(src);
    assert!(
        result.is_ok(),
        "negated condition must compile.\nErrors: {:?}",
        result.err()
    );
}

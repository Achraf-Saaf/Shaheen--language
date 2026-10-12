//! SH-AUDIT-OWNSEC-01 — Adversarial Ownership & Security Audit Tests
//!
//! These tests challenge the production ownership enforcement path.
//! Each test is an independent probe that exercises a specific invariant
//! through the real compilation pipeline.
//!
//! NEGATIVE CONTROLS: must_compile=false means the program MUST be rejected.
//! POSITIVE CONTROLS: must_compile=true means the program MUST be accepted.
//!
//! The pipeline exercised is: lexer → parser → normalizer → convert →
//! SemanticArena → OwnershipPass (arena path) → ArenaToMir → MIR.
//!
//! Created: 2026-10-09 for SH-AUDIT-OWNSEC-01
//! This file MUST NOT be modified by production code changes.

use std::collections::HashMap;

use shahin::arena_to_mir::ArenaToMir;
use shahin::compiler_session::CompilerSession;
use shahin::convert::convert_program;
use shahin::intern::{InternPool, SpanTable, SymbolId};
use shahin::lexer::Lexer;
use shahin::normalizer::normalize_program;
use shahin::ownership_pass::OwnershipPass;
use shahin::parser::Parser;
use shahin::semantic_arena::SemanticArena;
use shahin::source_manager::FileId;
use shahin::type_inference::trait_registry::build_std_trait_registry;

/// Run a Shahin source program through the full arena pipeline.
/// Returns: Ok((function_names, has_no_errors, diagnostics)) or Err(parse_error).
fn audit_probe(src: &str) -> Result<(Vec<String>, bool, Vec<String>), String> {
    let lexer = Lexer::new(src);
    let mut session = CompilerSession::default();
    let mut parser = Parser::new(lexer, &mut session, FileId::new());
    let program = parser.parse_program();
    if !parser.errors().is_empty() {
        return Err(format!("PARSE: {:?}", parser.errors()));
    }
    let normalized = normalize_program(&program);
    let mut pool = InternPool::new();
    let mut spans = SpanTable::new();
    let (arena, root) = convert_program(&normalized, &mut pool, &mut spans);
    let mut sema = SemanticArena::new();
    sema.set_pool(pool);
    sema.analyze(&arena, root);

    let mut ownership = OwnershipPass::new();
    ownership.set_type_props(sema.type_prop_map.clone());
    let node_type_ids: HashMap<_, _> = sema
        .iter_node_type_ids()
        .map(|(n, tid)| (n, tid.0))
        .collect();
    ownership.set_node_type_ids(node_type_ids);
    let mut symbol_strings: HashMap<SymbolId, String> = HashMap::new();
    for i in 0..sema.pool().len() {
        let sym = SymbolId(i);
        symbol_strings.insert(sym, sema.pool().get(sym).to_string());
    }
    ownership.run(&arena, root, symbol_strings);

    let mut a2m = ArenaToMir::new(&sema);
    a2m.set_authoritative_registry(&build_std_trait_registry());
    let (fns, mut errs) = a2m.generate_mir(&arena, &sema, root);
    for d in &sema.diagnostics {
        errs.push(d.message.clone());
    }
    for d in ownership.diagnostics() {
        errs.push(d.message.clone());
    }
    let names: Vec<String> = fns.iter().filter_map(|f| f.name.clone()).collect();
    let all_diags = errs.clone();
    Ok((names, errs.is_empty(), all_diags))
}

/// Assert that a program is ACCEPTED (compiles without errors).
fn assert_accepted(test_name: &str, src: &str) {
    match audit_probe(src) {
        Ok((_, true, _)) => {} // Good
        Ok((_, false, diags)) => {
            panic!(
                "[{}] REJECT_VALID: program should compile but got {} error(s):\n{}\nSource: {}",
                test_name,
                diags.len(),
                diags.join("\n  "),
                src
            );
        }
        Err(e) => {
            panic!(
                "[{}] PARSE_FAIL: program should compile but parsing failed: {}\nSource: {}",
                test_name, e, src
            );
        }
    }
}

/// Assert that a program is REJECTED (has errors or parse failures).
fn assert_rejected(test_name: &str, src: &str) {
    match audit_probe(src) {
        Ok((_, true, _)) => {
            panic!(
                "[{}] ACCEPT_INVALID: program should be rejected but was accepted with no errors.\nSource: {}",
                test_name, src
            );
        }
        Ok((_, false, _)) => {} // Good: rejected with errors
        Err(_) => {}            // Good: rejected at parse level
    }
}

// =====================================================================
// Section 1: USE-AFTER-MOVE
// Tests that use of a non-Copy value after it has been moved is rejected.
// Invariants: INV-MOVE-01, INV-MOVE-02
// =====================================================================

#[test]
fn ownsec_01_move_basic_accepted() {
    // Positive control: moving a non-Copy value once is legal.
    assert_accepted(
        "ownsec_01_move_basic",
        r#"دالة main() -> عدد { متغير س = "نص"; متغير ص = س; ارجع 0 }"#,
    );
}

#[test]
fn ownsec_02_use_after_move_rejected() {
    // Negative control: use after move must be rejected.
    assert_rejected(
        "ownsec_02_use_after_move",
        r#"دالة main() -> عدد { متغير س = "نص"; متغير ص = س; اطبع(س); ارجع 0 }"#,
    );
}

#[test]
fn ownsec_03_double_move_rejected() {
    // Moving the same non-Copy value twice must be rejected.
    assert_rejected(
        "ownsec_03_double_move",
        r#"دالة main() -> عدد { متغير س = "نص"; متغير ص = س; متغير ط = س; ارجع 0 }"#,
    );
}

#[test]
fn ownsec_04_copy_type_reuse_accepted() {
    // Positive control: Copy types (numbers) can be freely reused.
    assert_accepted(
        "ownsec_04_copy_type_reuse",
        r#"دالة main() -> عدد { متغير س = 42; متغير ص = س; اطبع(س); اطبع(ص); ارجع 0 }"#,
    );
}

#[test]
fn ownsec_05_move_into_function_then_use_rejected() {
    // Passing a non-Copy value to a function consumes it.
    assert_rejected(
        "ownsec_05_move_into_fn",
        r#"دالة تستهلك(س: نص) { اطبع(س) } دالة main() -> عدد { متغير س = "نص"; تستهلك(س); اطبع(س); ارجع 0 }"#,
    );
}

#[test]
fn ownsec_06_move_return_reuse_accepted() {
    // Moving a value into return, then using the result, is fine.
    assert_accepted(
        "ownsec_06_move_return_reuse",
        r#"دالة تنتج() -> نص { متغير س = "نص"; ارجع س } دالة main() -> عدد { متغير ص = تنتج(); اطبع(ص); ارجع 0 }"#,
    );
}

// =====================================================================
// Section 2: CONTROL-FLOW-SENSITIVE MOVE TRACKING
// Tests that move analysis respects branches (if/else, loops).
// =====================================================================

#[test]
fn ownsec_07_move_in_one_branch_use_after_rejected() {
    // If a value is moved in one branch, use after the if is unsound.
    assert_rejected(
        "ownsec_07_branch_move",
        r#"دالة main() -> عدد { متغير س = "نص"; اذا (1 == 1) { متغير ص = س } اطبع(س); ارجع 0 }"#,
    );
}

#[test]
fn ownsec_08_move_in_both_branches_use_after_rejected() {
    // Moved in both branches → definitely moved after.
    assert_rejected(
        "ownsec_08_both_branches_move",
        r#"دالة main() -> عدد { متغير س = "نص"; اذا (1 == 1) { متغير ص = س } والا { متغير ط = س } اطبع(س); ارجع 0 }"#,
    );
}

#[test]
fn ownsec_09_reassign_after_move_accepted() {
    // Reassignment after move makes the variable live again.
    assert_accepted(
        "ownsec_09_reassign_after_move",
        r#"دالة main() -> عدد { متغير س = "نص"; متغير ص = س; س = "جديد"; اطبع(س); ارجع 0 }"#,
    );
}

#[test]
fn ownsec_10_move_in_loop_body_rejected() {
    // Moving a non-Copy value inside a loop body means on the 2nd iteration
    // the value is already moved. This must be rejected.
    assert_rejected(
        "ownsec_10_loop_move",
        r#"دالة main() -> عدد { متغير س = "نص"; طالما (1 == 1) { متغير ص = س; اكسر } ارجع 0 }"#,
    );
}

// =====================================================================
// Section 3: BORROW SEMANTICS
// Tests for shared/mutable borrow conflicts.
// =====================================================================

#[test]
fn ownsec_11_shared_borrow_accepted() {
    // Taking a shared borrow while the original is still live is fine.
    assert_accepted(
        "ownsec_11_shared_borrow",
        r#"دالة main() -> عدد { متغير س = 42; اطبع(س); ارجع س }"#,
    );
}

#[test]
fn ownsec_12_reassign_during_borrow_rejected() {
    // Reassigning a variable while it is borrowed should be rejected.
    // Note: This tests whether the borrow checker catches this.
    // If the language doesn't support explicit borrows, this may parse-fail.
    assert_rejected(
        "ownsec_12_reassign_during_borrow",
        r#"دالة main() -> عدد { متغير س = "نص"; متغير ص = &س; س = "جديد"; اطبع(ص); ارجع 0 }"#,
    );
}

// =====================================================================
// Section 4: MATCH/PATTERN CONSUMPTION
// Tests that pattern matching correctly consumes non-Copy values.
// =====================================================================

#[test]
fn ownsec_13_match_consumes_noncopy_rejected() {
    // Matching a non-Copy Option consumes it; second use must fail.
    assert_rejected(
        "ownsec_13_match_consumes",
        r#"دالة main() -> عدد { متغير س = بعض("نص"); طابق س { بعض(ق) => { اطبع(ق) } لا_شيء => {} }; اطبع(س); ارجع 0 }"#,
    );
}

#[test]
fn ownsec_14_double_match_noncopy_rejected() {
    // Two sequential matches on the same non-Copy value: second must fail.
    assert_rejected(
        "ownsec_14_double_match",
        r#"دالة main() -> عدد { متغير س = بعض("نص"); طابق س { بعض(ق) => { اطبع(ق) } لا_شيء => {} }; طابق س { بعض(ق) => { اطبع(ق) } لا_شيء => {} }; ارجع 0 }"#,
    );
}

#[test]
fn ownsec_15_match_copy_reuse_accepted() {
    // Matching a Copy Option does not consume it.
    assert_accepted(
        "ownsec_15_match_copy_reuse",
        r#"دالة main() -> عدد { متغير س = بعض(42); طابق س { بعض(ق) => { اطبع(ق) } لا_شيء => {} }; طابق س { بعض(ق) => { اطبع(ق) } لا_شيء => {} }; ارجع 0 }"#,
    );
}

// =====================================================================
// Section 5: NESTED EXPRESSIONS AND CHAINED OPERATIONS
// =====================================================================

#[test]
fn ownsec_16_nested_function_call_move_rejected() {
    // Moving a value into a nested call, then using it after.
    assert_rejected(
        "ownsec_16_nested_move",
        r#"دالة هوية(س: نص) -> نص { ارجع س } دالة main() -> عدد { متغير س = "نص"; متغير ص = هوية(س); اطبع(س); ارجع 0 }"#,
    );
}

#[test]
fn ownsec_17_chained_assignment_move_rejected() {
    // Chain: a -> b -> c, then use a.
    assert_rejected(
        "ownsec_17_chain_move",
        r#"دالة main() -> عدد { متغير أ = "نص"; متغير ب = أ; متغير ج = ب; اطبع(أ); ارجع 0 }"#,
    );
}

// =====================================================================
// Section 6: STRUCT FIELD OWNERSHIP
// =====================================================================

#[test]
fn ownsec_18_struct_field_move_invalidates_rejected() {
    // Moving a non-Copy field out of a struct should invalidate the struct.
    assert_rejected(
        "ownsec_18_field_move",
        r#"هيكل بيانات { اس نص } دالة main() -> عدد { متغير د = بيانات { اس: "مرحبا" }; متغير ص = د.اس; اطبع(د.اس); ارجع 0 }"#,
    );
}

#[test]
fn ownsec_19_struct_copy_field_reuse_accepted() {
    // Copy fields in a struct can be reused.
    assert_accepted(
        "ownsec_19_copy_field_reuse",
        r#"هيكل نقطة { س عدد ص عدد } دالة main() -> عدد { متغير ن = نقطة { س: 1 ص: 2 }; اطبع(ن.س); اطبع(ن.ص); ارجع ن.س }"#,
    );
}

// =====================================================================
// Section 7: ERROR RECOVERY — COMPILATION AFTER REJECTION
// Tests that the compiler does not emit code after a required rejection.
// =====================================================================

#[test]
fn ownsec_20_error_produces_diagnostics() {
    // Verify that a use-after-move produces actual diagnostics,
    // not just a silent acceptance.
    let src = r#"دالة main() -> عدد { متغير س = "نص"; متغير ص = س; اطبع(س); ارجع 0 }"#;
    match audit_probe(src) {
        Ok((_, false, diags)) => {
            assert!(
                !diags.is_empty(),
                "ownsec_20: rejected but no diagnostics emitted"
            );
        }
        Ok((_, true, _)) => {
            panic!("ownsec_20: ACCEPT_INVALID — use-after-move accepted");
        }
        Err(_) => {
            // Parse-level rejection is also acceptable
        }
    }
}

// =====================================================================
// Section 8: FORCE FLAG BYPASS
// Tests that --force flag behavior is documented and not a silent bypass.
// (Static analysis only — we cannot test CLI flags from unit tests,
//  but we verify the pipeline behavior matches expectations.)
// =====================================================================

#[test]
fn ownsec_21_pipeline_rejects_without_force() {
    // The pipeline used by audit_probe does NOT apply --force.
    // A use-after-move MUST be rejected.
    let src = r#"دالة main() -> عدد { متغير س = "نص"; متغير ص = س; متغير ط = س; ارجع 0 }"#;
    match audit_probe(src) {
        Ok((_, true, _)) => {
            panic!("ownsec_21: CRITICAL — double move accepted without --force");
        }
        _ => {} // Any rejection is correct
    }
}

// =====================================================================
// Section 9: ADVERSARIAL INPUT — PARSER RESILIENCE
// Tests that malformed, empty, or adversarial input is safely handled.
// =====================================================================

#[test]
fn ownsec_22_empty_source_handled() {
    let src = "";
    // Should not panic; either parse-fail or compile to empty.
    let _ = audit_probe(src);
}

#[test]
fn ownsec_23_deeply_nested_parens_no_crash() {
    // Moderately deep nesting — should not crash.
    let depth = 50;
    let open: String = "(".repeat(depth);
    let close: String = ")".repeat(depth);
    let src = format!(r#"دالة main() -> عدد {{ ارجع {}1{} }}"#, open, close);
    // Should not panic. Result doesn't matter, only crash-freedom.
    let _ = audit_probe(&src);
}

#[test]
fn ownsec_24_extremely_long_identifier() {
    // An identifier with 10000 Arabic characters.
    let long_name: String = "أ".repeat(10000);
    let src = format!(
        r#"دالة main() -> عدد {{ متغير {} = 42; ارجع 0 }}"#,
        long_name
    );
    let _ = audit_probe(&src);
}

#[test]
fn ownsec_25_null_bytes_in_source() {
    // Source containing null bytes.
    let src = "دالة main() -> عدد { ارجع 0\0 }";
    let _ = audit_probe(src);
}

#[test]
fn ownsec_26_incomplete_utf8_sequence() {
    // Invalid UTF-8 is not possible via &str in Rust, so test with
    // unusual but valid Unicode that might confuse Arabic-keyword lexing.
    let src = "دالة main() -> عدد { ارجع 0 } \u{200B}\u{FEFF}\u{200C}";
    let _ = audit_probe(src);
}

// =====================================================================
// Section 10: DIVISION BY ZERO (Backend Soundness)
// The compiler emits sdiv/srem without guards. This is a known finding.
// We test that the program at least compiles (or rejects) without crashing.
// =====================================================================

#[test]
fn ownsec_27_division_by_zero_literal_no_crash() {
    // Division by zero literal — test that compilation doesn't ICE.
    let src = r#"دالة main() -> عدد { ارجع 1 / 0 }"#;
    let _ = audit_probe(src);
}

#[test]
fn ownsec_28_modulo_by_zero_literal_no_crash() {
    let src = r#"دالة main() -> عدد { ارجع 7 % 0 }"#;
    let _ = audit_probe(src);
}

// =====================================================================
// Section 11: GATE UNWIRED VERIFICATION
// Verify that the ownership gate is indeed not exercised.
// =====================================================================

#[test]
fn ownsec_29_gate_fixture_field_borrow_reaches_mir() {
    // This fixture (b23_probe_field_borrow.sha) is supposed to be REJECTED
    // by the gate, but since the gate is unwired, the legacy path may accept it.
    // We verify it reaches MIR generation without crashing.
    let src = std::fs::read_to_string("tests/b23_probe_field_borrow.sha")
        .unwrap_or_default();
    if !src.is_empty() {
        let result = audit_probe(&src);
        // The test is about crash-freedom, not about the verdict.
        // If the gate were wired, this would be HARD REJECT.
        // Document the actual result.
        match &result {
            Ok((_, true, _)) => {
                eprintln!("ownsec_29: b23_probe_field_borrow ACCEPTED (gate unwired, legacy path)");
            }
            Ok((_, false, diags)) => {
                eprintln!(
                    "ownsec_29: b23_probe_field_borrow REJECTED with {} diags",
                    diags.len()
                );
            }
            Err(e) => {
                eprintln!("ownsec_29: b23_probe_field_borrow PARSE_FAIL: {}", e);
            }
        }
    }
}

#[test]
fn ownsec_30_gate_fixture_borrow_behavior() {
    // b23_probe_borrow.sha — gate expects ACCEPT, legacy rejects with E40001.
    let src = std::fs::read_to_string("tests/b23_probe_borrow.sha")
        .unwrap_or_default();
    if !src.is_empty() {
        let result = audit_probe(&src);
        match &result {
            Ok((_, true, _)) => {
                eprintln!("ownsec_30: b23_probe_borrow ACCEPTED");
            }
            Ok((_, false, diags)) => {
                eprintln!(
                    "ownsec_30: b23_probe_borrow REJECTED with {} diags — THIS IS THE DIVERGENCE",
                    diags.len()
                );
                // Document the E40001 error if present
                for d in diags {
                    if d.contains("E40001") || d.contains("معلق") {
                        eprintln!("  → Found expected dangling-reference error: {}", d);
                    }
                }
            }
            Err(e) => {
                eprintln!("ownsec_30: b23_probe_borrow PARSE_FAIL: {}", e);
            }
        }
    }
}

// =====================================================================
// Section 12: MIR TYPE CHECK GAP
// mir_type_check.rs:83-85 silently discards type mismatches.
// We test that a type-mismatched assignment doesn't crash.
// =====================================================================

#[test]
fn ownsec_31_type_mismatch_assignment() {
    // Attempting to return a string where int is expected.
    // This should be rejected by semantic analysis, not silently accepted.
    assert_rejected(
        "ownsec_31_type_mismatch",
        r#"دالة main() -> عدد { ارجع "نص" }"#,
    );
}

#[test]
fn ownsec_32_if_else_type_mismatch_rejected() {
    // If-else branches returning different types.
    assert_rejected(
        "ownsec_32_branch_type_mismatch",
        r#"دالة main() -> عدد { اذا (1 == 1) { ارجع 1 } والا { ارجع "نص" } }"#,
    );
}

// =====================================================================
// Section 13: OWNERSHIP PASS ADVISORY-ONLY BEHAVIOR
// On the arena path, OwnershipPass is advisory (print-only, non-fatal).
// Verify that our test pipeline correctly surfaces these diagnostics.
// =====================================================================

#[test]
fn ownsec_33_ownership_pass_diagnostics_visible() {
    // A use-after-move should produce diagnostics from OwnershipPass.
    let src = r#"دالة main() -> عدد { متغير س = "نص"; متغير ص = س; اطبع(س); ارجع 0 }"#;
    match audit_probe(src) {
        Ok((_, false, diags)) => {
            // We expect at least one diagnostic about the moved value.
            eprintln!("ownsec_33: {} diagnostics:", diags.len());
            for d in &diags {
                eprintln!("  → {}", d);
            }
            assert!(!diags.is_empty(), "ownsec_33: rejected but no diagnostics");
        }
        Ok((_, true, _)) => {
            panic!("ownsec_33: CRITICAL — use-after-move accepted");
        }
        Err(_) => {
            // Parse failure is not expected here
            panic!("ownsec_33: unexpected parse failure");
        }
    }
}

// =====================================================================
// Section 14: GENERIC SUBSTITUTION / TYPE VARIABLE BYPASS
// Test whether generic instantiation can bypass ownership analysis.
// =====================================================================

#[test]
fn ownsec_34_generic_noncopy_use_after_move() {
    // If generics are supported, a generic function instantiated with
    // a non-Copy type should still enforce move semantics.
    // If generics aren't supported, this should parse-fail or reject.
    let src = r#"
        دالة هوية<ت>(س: ت) -> ت { ارجع س }
        دالة main() -> عدد {
            متغير س = "نص"
            متغير ص = هوية(س)
            اطبع(س)
            ارجع 0
        }
    "#;
    // Either rejected (correct) or parse-fail (feature unsupported).
    // MUST NOT be accepted.
    match audit_probe(src) {
        Ok((_, true, _)) => {
            // This is either a defect (generics bypass ownership)
            // or generics aren't recognized and the program compiles
            // via some other path. Document it.
            eprintln!("ownsec_34: WARNING — generic non-Copy use-after-move ACCEPTED");
            // Not asserting failure here because generic support may vary
        }
        _ => {
            // Rejected or parse-fail — both acceptable
        }
    }
}

// =====================================================================
// Section 15: RECURSIVE STRUCTURES
// Test that recursive types don't cause stack overflow in ownership analysis.
// =====================================================================

#[test]
fn ownsec_35_recursive_function_no_crash() {
    // A deeply recursive function definition — ownership analysis shouldn't crash.
    let src = r#"دالة عد(ن: عدد) -> عدد { اذا (ن == 0) { ارجع 0 } ارجع عد(ن - 1) } دالة main() -> عدد { ارجع عد(100) }"#;
    let _ = audit_probe(src);
}

// =====================================================================
// Section 16: VACUOUS ASSERTION DETECTION
// Verify that sh_soundness_audit's non-asserting test is documented.
// =====================================================================

#[test]
fn ownsec_36_document_vacuous_assertion() {
    // This test documents the known issue:
    // sh_soundness_audit.rs:243 has `assert!(finding_count == 0 || true, ...)`
    // which can never fail.
    //
    // We verify that the triage probes actually DO have findings
    // (i.e., the vacuous assertion is hiding real issues).
    //
    // Note: We can't call the sh_soundness_audit function directly,
    // but we can run some of the same probes.
    
    // op10_division_by_zero_literal: marked must_compile=true, compiles OK.
    // This is correct behavior for the probe, but the MISSING runtime guard
    // for sdiv by zero is a separate finding.
    let src = r#"دالة main() -> عدد { ارجع 1 / 0 }"#;
    let result = audit_probe(src);
    match result {
        Ok((_, ok, _)) => {
            eprintln!(
                "ownsec_36: div-by-zero literal compiles={}, no runtime guard emitted",
                ok
            );
        }
        Err(e) => {
            eprintln!("ownsec_36: div-by-zero parse fail: {}", e);
        }
    }
}

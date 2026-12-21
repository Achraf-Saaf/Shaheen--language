//! Partial Move semantics tests.
//!
//! Verifies that moving a field out of a struct invalidates the whole struct
//! for whole-use, while still allowing untouched field reads.

use shahin::intern::{InternPool, SymbolId};
use shahin::ownership_pass::OwnershipPass;
use shahin::source_manager::FileId;
use std::collections::HashMap;

fn run_ownership_pass(source: &str) -> OwnershipPass {
    let lexer = shahin::lexer::Lexer::new(source);
    let mut _session = shahin::compiler_session::CompilerSession::default();
    let mut parser = shahin::parser::Parser::new(lexer, &mut _session, FileId::new());
    let program = parser.parse_program();
    let parse_errors = parser.errors().clone();
    let normalized = shahin::normalizer::normalize_program(&program);
    let mut pool = InternPool::new();
    let mut spans = shahin::intern::SpanTable::new();
    let (arena, root) = shahin::convert::convert_program(&normalized, &mut pool, &mut spans);

    let mut sema = shahin::semantic_arena::SemanticArena::new();
    sema.set_pool(pool);
    sema.analyze(&arena, root);
    pool = sema.take_pool();

    let mut pass = OwnershipPass::new();
    pass.set_type_props(sema.type_prop_map.clone());
    let node_type_ids: HashMap<_, _> = sema
        .node_type_ids
        .iter()
        .map(|(&n, &tid)| (n, tid.0))
        .collect();
    pass.set_node_type_ids(node_type_ids);

    let mut sym_strs: HashMap<SymbolId, String> = HashMap::new();
    for i in 0..pool.len() {
        let sym = SymbolId(i);
        let s = pool.get(sym).to_string();
        sym_strs.insert(sym, s);
    }

    pass.run(&arena, root, sym_strs);
    if !parse_errors.is_empty() {
        pass.ctx.valid = false;
    }
    pass
}

// ── D7.1: Move field then whole-use → ERROR ──────────────────

#[test]
fn pm01_move_field_then_whole_use_rejected() {
    let pass = run_ownership_pass(
        "دالة ف() {\
            هيكل ن { قيم: نص }\
            متغير س = ن { قيم: \"ا\" };\
            متغير ج = س.قيم;\
            اطبع(س);\
        }",
    );
    assert!(
        !pass.valid(),
        "PM01: whole-use after field move must be rejected"
    );
}

// ── D7.2: Move field then use untouched field → OK ───────────

#[test]
fn pm02_move_field_then_use_other_field_ok() {
    let pass = run_ownership_pass(
        "دالة ف() {\
            هيكل ن { أ: عدد, ب: عدد }\
            متغير س = ن { أ: 1, ب: 2 };\
            متغير ج = س.أ;\
            متغير ص = س.ب;\
        }",
    );
    assert!(
        pass.valid(),
        "PM02: using untouched field after sibling move should be valid, got: {:?}",
        pass.diagnostics()
    );
}

// ── D7.3: Move same field twice → ERROR ─────────────────────

#[test]
fn pm03_move_same_field_twice_rejected() {
    let pass = run_ownership_pass(
        "دالة ف() {\
            هيكل ن { قيم: نص }\
            متغير س = ن { قيم: \"ا\" };\
            متغير ج = س.قيم;\
            متغير ص = س.قيم;\
        }",
    );
    assert!(
        !pass.valid(),
        "PM03: moving same field twice must be rejected"
    );
}

// ── D7.4: Move all fields then whole-use → ERROR ────────────

#[test]
fn pm04_move_all_fields_then_whole_use_rejected() {
    let pass = run_ownership_pass(
        "دالة ف() {\
            هيكل ن { أ: نص, ب: نص }\
            متغير س = ن { أ: \"ا\", ب: \"ب\" };\
            متغير ج = س.أ;\
            متغير ص = س.ب;\
            اطبع(س);\
        }",
    );
    assert!(
        !pass.valid(),
        "PM04: whole-use after all fields moved must be rejected"
    );
}

// ── D7.5: Move field then reinitialize struct → OK ──────────

#[test]
fn pm05_move_field_then_reinitialize_ok() {
    let pass = run_ownership_pass(
        "دالة ف() {\
            هيكل ن { قيم: نص }\
            متغير س = ن { قيم: \"ا\" };\
            متغير ج = س.قيم;\
            س = ن { قيم: \"ب\" };\
        }",
    );
    assert!(
        pass.valid(),
        "PM05: reinitializing struct after partial move should be valid, got: {:?}",
        pass.diagnostics()
    );
}

// ── D7.6: Two independent structs → OK ──────────────────────

#[test]
fn pm06_two_independent_structs_ok() {
    let pass = run_ownership_pass(
        "دالة ف() {\
            هيكل ن { قيم: نص }\
            متغير س = ن { قيم: \"ا\" };\
            متغير ص = ن { قيم: \"ب\" };\
            متغير ج = س.قيم;\
            اطبع(ص);\
        }",
    );
    assert!(
        pass.valid(),
        "PM06: moving field of one struct should not affect another, got: {:?}",
        pass.diagnostics()
    );
}

// ── D7.7: Partial move then use as call argument → ERROR ────

#[test]
fn pm07_partial_move_as_call_arg_rejected() {
    let pass = run_ownership_pass(
        "دالة طبّ(ق) { اطبع(ق) }\
        دالة ف() {\
            هيكل ن { قيم: نص }\
            متغير س = ن { قيم: \"ا\" };\
            متغير ج = س.قيم;\
            طبّ(س);\
        }",
    );
    assert!(
        !pass.valid(),
        "PM07: passing partially-moved struct as call argument must be rejected"
    );
}

// ── D7.8: Partial move then return → ERROR ──────────────────

#[test]
fn pm08_partial_move_then_return_rejected() {
    let pass = run_ownership_pass(
        "دالة ف() {\
            هيكل ن { قيم: نص }\
            متغير س = ن { قيم: \"ا\" };\
            متغير ج = س.قيم;\
            ارجع س;\
        }",
    );
    assert!(
        !pass.valid(),
        "PM08: returning partially-moved struct must be rejected"
    );
}

// ── D7.9: Move field of Copy type → OK (Copy types exempt) ──

#[test]
fn pm09_number_field_copy_is_ok() {
    let pass = run_ownership_pass(
        "دالة ف() {\
            هيكل ن { أ: عدد, ب: عدد }\
            متغير س = ن { أ: 1, ب: 2 };\
            متغير ج = س.أ;\
            متغير ص = س.ب;\
        }",
    );
    assert!(
        pass.valid(),
        "PM09: Copy-type struct fields should still be trackable, got: {:?}",
        pass.diagnostics()
    );
}

// ── D7.10: Partial move inside inner scope → ERROR on use outside ──

#[test]
fn pm10_partial_move_cross_scope_rejected() {
    let pass = run_ownership_pass(
        "دالة ف() {\
            هيكل ن { قيم: نص }\
            متغير س = ن { قيم: \"ا\" };\
            {\
                متغير ج = س.قيم;\
            }\
            اطبع(س);\
        }",
    );
    assert!(
        !pass.valid(),
        "PM10: whole-use after cross-scope partial move must be rejected"
    );
}

// ── D7.11: Partial move, then use moved non-Copy field → ERROR ──

#[test]
fn pm11_read_moved_noncopy_field_rejected() {
    let pass = run_ownership_pass(
        "دالة ف() {\
            هيكل ن { اسم: نص, قيمة: عدد }\
            متغير س = ن { اسم: \"ا\", قيمة: 5 };\
            متغير ج = س.اسم;\
            اطبع(س.اسم);\
        }",
    );
    assert!(
        !pass.valid(),
        "PM11: reading moved non-Copy field must be rejected"
    );
}

// ── D7.12: Struct with 3 fields, move 1, use 2 → OK ────────

#[test]
fn pm12_three_fields_move_one_use_two_ok() {
    let pass = run_ownership_pass(
        "دالة ف() {\
            هيكل ن { أ: عدد, ب: عدد, ج: عدد }\
            متغير س = ن { أ: 1, ب: 2, ج: 3 };\
            متغير ص = س.أ;\
            متغير ع = س.ب;\
            متغير ح = س.ج;\
        }",
    );
    assert!(
        pass.valid(),
        "PM12: moving all three fields individually should be valid, got: {:?}",
        pass.diagnostics()
    );
}

// ── D7.13: Partial move, then use moved field in condition → ERROR ──

#[test]
fn pm13_partial_move_in_condition_rejected() {
    let pass = run_ownership_pass(
        "دالة ف() {\
            هيكل ن { اسم: نص }\
            متغير س = ن { اسم: \"ا\" };\
            متغير ج = س.اسم;\
            اذا س.اسم == \"ا\" {\
                اطبع(\"ايجابي\")\
            }\
        }",
    );
    assert!(
        !pass.valid(),
        "PM13: reading moved field in condition must be rejected"
    );
}

// ── D7.14: No partial move, struct used as whole → OK ───────

#[test]
fn pm14_whole_struct_use_without_move_ok() {
    let pass = run_ownership_pass(
        "دالة ف() {\
            هيكل ن { قيم: نص }\
            متغير س = ن { قيم: \"ا\" };\
            اطبع(س);\
        }",
    );
    assert!(
        pass.valid(),
        "PM14: whole struct use without field move should be valid, got: {:?}",
        pass.diagnostics()
    );
}

// ── D7.15: Two field moves from different structs → OK ──────

#[test]
fn pm15_two_structs_each_move_one_field_ok() {
    let pass = run_ownership_pass(
        "دالة ف() {\
            هيكل ن { أ: عدد, ب: عدد }\
            متغير س = ن { أ: 1, ب: 2 };\
            متغير ص = ن { أ: 3, ب: 4 };\
            متغير ج = س.أ;\
            متغير ع = ص.ب;\
        }",
    );
    assert!(
        pass.valid(),
        "PM15: moving one field from each of two structs should be valid, got: {:?}",
        pass.diagnostics()
    );
}

// ═══════════════════════════════════════════════════════════════════════
// WP-L2 — projection-aware partial moves on the DEFAULT (AST) path.
//
// `OwnershipPass` above is the arena path's authority; the shipping path's
// projection authority is the MIR/NLL channel, whose canonical report is
// `nll::validate_move_violations` (E30003). These cells drive the production
// lowering (analyze -> materialize canonical facts -> `generate_mir_from_program`)
// and assert what that channel answers for a partially moved aggregate.
// ═══════════════════════════════════════════════════════════════════════

use shahin::ast_to_mir::generate_mir_from_program;
use shahin::compiler_session::CompilerSession;
use shahin::diagnostic::{error_codes, Severity};
use shahin::lexer::Lexer;
use shahin::mir::MirFunction;
use shahin::nll::validate_move_violations;
use shahin::parser::Parser;
use shahin::semantic::SemanticAnalyzer;
use shahin::semantic_arena::SemanticArena;
use shahin::stdlib_loader;

/// The production lowering of the default path (same harness as
/// `tests/ownsec_copy_move_authority.rs`): analyze, materialize the canonical
/// move/borrow facts from the analyzed AST, then lower to MIR. The lowering
/// itself reports use-after-move under `E30003`, so those diagnostics are
/// returned separately; any other MIR error is a failure.
fn production_lowering(source: &str) -> (Vec<MirFunction>, Vec<String>) {
    let lexer = Lexer::new(source);
    let mut session = CompilerSession::default();
    let mut parser = Parser::new(lexer, &mut session, FileId::new());
    let program = parser.parse_program();
    assert!(
        parser.errors().is_empty(),
        "parse errors: {:?}",
        parser.errors()
    );
    let normalized = shahin::normalizer::normalize_program(&program);

    let mut analyzer = SemanticAnalyzer::with_stdlib(stdlib_loader::get_stdlib_header(None));
    let mut arena = SemanticArena::new();
    arena.set_pool(std::mem::replace(&mut session.interner, InternPool::new()));
    analyzer.analyze_with_arena(&normalized, &mut arena);

    let programs = [&program];
    let _ = arena.materialize_move_facts_ast(&programs[..]);
    arena.materialize_borrow_facts_ast(&programs[..]);

    let structs_view = arena.iter_structs_legacy().into_iter().collect();
    let enums_view = arena.iter_enums_legacy().into_iter().collect();
    let (mir, collector) = generate_mir_from_program(
        &programs[..],
        &structs_view,
        &enums_view,
        &analyzer.get_required_instantiations_snapshot(),
        &analyzer.get_instantiated_struct_types_snapshot(),
        &mut arena,
    );
    let mut uam = Vec::new();
    let mut other = Vec::new();
    for d in collector.diagnostics() {
        if d.severity != Severity::Error {
            continue;
        }
        if d.code == error_codes::OWN_USE_AFTER_MOVE {
            uam.push(d.message.clone());
        } else {
            other.push(d.message.clone());
        }
    }
    assert!(other.is_empty(), "MIR errors: {:?}", other);
    (mir, uam)
}

/// The use-after-move conditions the default path reports. The lowering's own
/// diagnostics and `nll::validate_move_violations` (the single E30003 channel,
/// which merges the whole-local fixpoint with the projection-aware Polonius
/// state) must agree — otherwise there would be two authorities.
fn default_path_violations(source: &str) -> Vec<String> {
    let (mir, reported) = production_lowering(source);
    let from_mir: Vec<String> = mir
        .iter()
        .flat_map(|f| validate_move_violations(f))
        .map(|v| v.message_ar())
        .collect();
    assert_eq!(
        reported, from_mir,
        "lowering diagnostics and validate_move_violations must be one channel"
    );
    from_mir
}

#[test]
fn wp_l2_read_of_moved_field_is_use_after_move() {
    let violations = default_path_violations(
        "هيكل ص { أ: نص, ب: نص }\
         دالة الرئيسية() {\
             متغير س = ص { أ: \"1\", ب: \"2\" };\
             متغير أ = س.أ;\
             متغير ب = س.أ;\
         }",
    );
    assert_eq!(
        violations.len(),
        1,
        "reading the moved field must be one use-after-move, got: {:?}",
        violations
    );
}

#[test]
fn wp_l2_call_argument_read_of_moved_field_is_use_after_move() {
    let violations = default_path_violations(
        "هيكل ص { أ: نص, ب: نص }\
         دالة الرئيسية() {\
             متغير س = ص { أ: \"1\", ب: \"2\" };\
             متغير أ = س.أ;\
             اطبع_نص(س.أ);\
         }",
    );
    assert_eq!(
        violations.len(),
        1,
        "reading the moved field through a call argument must be one use-after-move, got: {:?}",
        violations
    );
}

#[test]
fn wp_l2_read_of_sibling_field_is_not_a_use_after_move() {
    let violations = default_path_violations(
        "هيكل ص { أ: نص, ب: نص }\
         دالة الرئيسية() {\
             متغير س = ص { أ: \"1\", ب: \"2\" };\
             متغير أ = س.أ;\
             متغير ب = س.ب;\
         }",
    );
    assert!(
        violations.is_empty(),
        "a sibling-field read is legal, got: {:?}",
        violations
    );
}

#[test]
fn wp_l2_passing_a_partially_moved_struct_is_a_use_after_move() {
    let violations = default_path_violations(
        "هيكل ص { أ: نص, ب: نص }\
         دالة خذ(ق: ص) { }\
         دالة الرئيسية() {\
             متغير س = ص { أ: \"1\", ب: \"2\" };\
             متغير أ = س.أ;\
             خذ(س);\
         }",
    );
    assert_eq!(
        violations.len(),
        1,
        "passing the partially moved aggregate by value must be one use-after-move, got: {:?}",
        violations
    );
}

#[test]
fn wp_l2_returning_a_partially_moved_struct_is_a_use_after_move() {
    let violations = default_path_violations(
        "هيكل ص { أ: نص, ب: نص }\
         دالة ف() -> ص {\
             متغير س = ص { أ: \"1\", ب: \"2\" };\
             متغير أ = س.أ;\
             ارجع س;\
         }\
         دالة الرئيسية() { }",
    );
    assert_eq!(
        violations.len(),
        1,
        "returning the partially moved aggregate must be one use-after-move, got: {:?}",
        violations
    );
    assert!(
        violations[0].contains("أُعيد كقيمة إرجاع"),
        "the host must be named as a return value, got: {}",
        violations[0]
    );
}

#[test]
fn wp_l2_whole_move_after_field_move_is_a_use_after_move() {
    let violations = default_path_violations(
        "هيكل ص { أ: نص, ب: نص }\
         دالة الرئيسية() {\
             متغير س = ص { أ: \"1\", ب: \"2\" };\
             متغير أ = س.أ;\
             متغير ك = س;\
         }",
    );
    assert_eq!(
        violations.len(),
        1,
        "a whole move after a field move must be one use-after-move, got: {:?}",
        violations
    );
}

// ── Assignment partial move: dest = src.field then whole-use → ERROR ──

#[test]
fn pm_assign_field_then_whole_use_rejected() {
    let pass = run_ownership_pass(
        "دالة ف() {\
            هيكل ن { قيم: نص }\
            متغير س = ن { قيم: \\\"ا\\\" };\
            متغير ج: نص;\
            ج = س.قيم;\
            اطبع(س);\
        }",
    );
    assert!(
        !pass.valid(),
        "assignment partial move: whole-use after field move must be rejected"
    );
}

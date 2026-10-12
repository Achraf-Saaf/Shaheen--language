//! Partial Move semantics tests.
//!
//! Verifies that moving a field out of a struct invalidates the whole struct
//! for whole-use, while still allowing untouched field reads.

use std::collections::HashMap;
use shahin::intern::{InternPool, SymbolId};
use shahin::ownership_pass::OwnershipPass;
use shahin::source_manager::FileId;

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
    let node_type_ids: HashMap<_, _> = sema.node_type_ids.iter()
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
    assert!(!pass.valid(), "PM01: whole-use after field move must be rejected");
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
    assert!(pass.valid(), "PM02: using untouched field after sibling move should be valid, got: {:?}",
        pass.diagnostics());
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
    assert!(!pass.valid(), "PM03: moving same field twice must be rejected");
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
    assert!(!pass.valid(), "PM04: whole-use after all fields moved must be rejected");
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
    assert!(pass.valid(), "PM05: reinitializing struct after partial move should be valid, got: {:?}",
        pass.diagnostics());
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
    assert!(pass.valid(), "PM06: moving field of one struct should not affect another, got: {:?}",
        pass.diagnostics());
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
    assert!(!pass.valid(), "PM07: passing partially-moved struct as call argument must be rejected");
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
    assert!(!pass.valid(), "PM08: returning partially-moved struct must be rejected");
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
    assert!(pass.valid(), "PM09: Copy-type struct fields should still be trackable, got: {:?}",
        pass.diagnostics());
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
    assert!(!pass.valid(), "PM10: whole-use after cross-scope partial move must be rejected");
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
    assert!(!pass.valid(), "PM11: reading moved non-Copy field must be rejected");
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
    assert!(pass.valid(), "PM12: moving all three fields individually should be valid, got: {:?}",
        pass.diagnostics());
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
    assert!(!pass.valid(), "PM13: reading moved field in condition must be rejected");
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
    assert!(pass.valid(), "PM14: whole struct use without field move should be valid, got: {:?}",
        pass.diagnostics());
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
    assert!(pass.valid(), "PM15: moving one field from each of two structs should be valid, got: {:?}",
        pass.diagnostics());
}

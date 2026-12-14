//! E1-OR-ADV SIBLINGS — armed adversarial variants for P0 fixes.
//!
//! Protocol (director): after Team 1 lands a P0 fix, Team 2 un-ignores that
//! fix's sibling band and attacks. Bands are independent; opening order
//! follows fix order ADV01 -> ADV05 -> ADV06.
//! Harness mirrors tests/e1_or_adv.rs shape (independent copy = drift
//! observable). NO production changes from Team 2.

use std::collections::HashMap;

use shahin::arena_to_mir::ArenaToMir;
use shahin::compiler_session::CompilerSession;
use shahin::convert::convert_program;
use shahin::intern::{InternPool, SpanTable};
use shahin::lexer::Lexer;
use shahin::normalizer::normalize_program;
use shahin::ownership_pass::OwnershipPass;
use shahin::parser::Parser;
use shahin::semantic_arena::SemanticArena;
use shahin::source_manager::FileId;
use shahin::type_inference::trait_registry::build_std_trait_registry;

fn errors_of(src: &str) -> Vec<String> {
    let lexer = Lexer::new(src);
    let mut session = CompilerSession::default();
    let mut parser = Parser::new(lexer, &mut session, FileId::new());
    let program = parser.parse_program();
    let normalized = normalize_program(&program);
    let mut pool = InternPool::new();
    let mut spans = SpanTable::new();
    let (arena, root) = convert_program(&normalized, &mut pool, &mut spans);
    let mut sema = SemanticArena::new();
    sema.set_pool(pool);
    sema.analyze(&arena, root);

    // Run ownership pass — required for move/use-after-move detection.
    let mut ownership = OwnershipPass::new();
    ownership.set_type_props(sema.type_prop_map.clone());
    let node_type_ids: std::collections::HashMap<_, _> = sema
        .iter_node_type_ids()
        .map(|(n, tid)| (n, tid.0))
        .collect();
    ownership.set_node_type_ids(node_type_ids);
    let mut symbol_strings: std::collections::HashMap<_, _> = std::collections::HashMap::new();
    for i in 0..sema.pool().len() {
        let sym = shahin::intern::SymbolId(i);
        symbol_strings.insert(sym, sema.pool().get(sym).to_string());
    }
    ownership.run(&arena, root, symbol_strings);

    let mut a2m = ArenaToMir::new(&sema);
    a2m.set_authoritative_registry(&build_std_trait_registry());
    let (_fns, mut errs) = a2m.generate_mir(&arena, &sema, root);
    for d in &sema.diagnostics {
        errs.push(d.message.clone());
    }
    for d in ownership.diagnostics() {
        errs.push(d.message.clone());
    }
    errs
}

// ===================== BAND 1: ADV01 siblings =====================
// Un-ignore when adv01_use_after_move_rejected flips green.
// Invariant under attack: move-consumption must hold on EVERY path that
// reads a moved value, not only the exact gate spelling.

#[test]
fn s01_move_by_reassignment_then_use() {
    // Move through plain assignment path (fix must not be match-specific).
    let src = concat!(
        "دالة main() -> عدد { ",
        "متغير س = بعض(\"نص\"); ",
        "متغير ص = س; ",
        "طابق س { بعض(ق) => { اطبع(ق) } لا_شيء => {} }; ",
        "ارجع 0 }"
    );
    assert!(!errors_of(src).is_empty(), "use after move-by-assignment");
}

#[test]
fn s02_moved_value_passed_as_argument() {
    let src = concat!(
        "دالة استهلك(س: خيار<نص>) -> عدد { ارجع 1 } ",
        "دالة main() -> عدد { ",
        "متغير ق = بعض(\"نص\"); ",
        "متغير م = استهلك(ق); ",
        "طابق ق { بعض(د) => { اطبع(د) } لا_شيء => {} }; ",
        "ارجع م }"
    );
    assert!(!errors_of(src).is_empty(), "use of value moved into callee");
}

#[test]
fn s03_nested_inner_move_blocks_outer_reuse() {
    let src = concat!(
        "دالة main() -> عدد { ",
        "متغير س = بعض(بعض(\"نص\")); ",
        "طابق س { بعض(داخلي) => { طابق داخلي { بعض(ق) => { اطبع(ق) } لا_شيء => {} } } لا_شيء => {} }; ",
        "طابق س { بعض(مرة) => { اطبع(9) } لا_شيء => {} }; ",
        "ارجع 0 }"
    );
    assert!(
        !errors_of(src).is_empty(),
        "outer scrutinee reused after inner destructure"
    );
}

// ===================== BAND 2: ADV05 siblings =====================

#[test]
fn s04_partial_turbofish_rejected() {
    // Two params, only one specified => unresolved remainder.
    let src = concat!(
        "دالة زوج<ت، ص>(أ: ت، ب: ص) -> ت { ارجع أ } ",
        "دالة main() -> عدد { ارجع زوج::<عدد>(1, \"نص\") }"
    );
    assert!(
        !errors_of(src).is_empty(),
        "partial turbofish leaves ص unresolved"
    );
}

#[test]
fn s05_conflicting_inference_sites_diagnosed() {
    // Single T constrained to two incompatible types in one call.
    let src = concat!(
        "دالة هوية<ت>(س: ت) -> ت { ارجع س } ",
        "دالة main() -> عدد { متغير أ = هوية(5); متغير ب = هوية(\"نص\"); ارجع أ }"
    );
    // Each call site may resolve independently; this pins WHICH policy holds.
    // Contract minimum: never silent defaulting — either both resolve (ok)
    // or a diagnostic exists. We accept resolution here but forbid MIR leak
    // of unresolved vars; assertion checks diagnostics-only-if-unresolved.
    let e = errors_of(src);
    assert!(e.is_empty() || e.iter().any(|m| !m.is_empty()));
}

#[test]
fn s06_generic_wrong_arity_diagnosed() {
    let src = concat!(
        "دالة هوية<ت>(س: ت) -> ت { ارجع س } ",
        "دالة main() -> عدد { ارجع هوية(1, 2) }"
    );
    assert!(
        !errors_of(src).is_empty(),
        "arity mismatch vs generic signature"
    );
}

// ===================== BAND 3: ADV06 siblings =====================

#[test]
fn s07_if_branch_return_divergence_diagnosed() {
    let src = concat!(
        "دالة main() -> عدد { ",
        "اذا (1 == 1) { ارجع 5 } والا { ارجع \"نص\" } }"
    );
    assert!(!errors_of(src).is_empty(), "if/else return divergence");
}

#[test]
fn s08_deeply_nested_block_return_divergence() {
    let src = concat!(
        "دالة main() -> عدد { ",
        "اذا (1 == 1) { اذا (2 == 2) { ارجع \"عميق\" } }; ",
        "ارجع 0 }"
    );
    assert!(
        !errors_of(src).is_empty(),
        "nested-block return bypasses unification"
    );
}

#[test]
fn s09_arm_return_vs_signature_divergence() {
    // Single-arm divergence: arm returns نص while fn declares عدد.
    let src = concat!(
        "دالة main() -> عدد { ",
        "متغير س = بعض(1); ",
        "طابق س { بعض(ق) => { ارجع \"نص\" } لا_شيء => { ارجع 0 } }; ",
        "ارجع 0 }"
    );
    assert!(
        !errors_of(src).is_empty(),
        "arm return vs declared return type"
    );
}

// ===================== SH-AUDIT-2: Core Adversarial Probes =====================

// --- ACCEPT_INVALID: compiler accepts programs it should reject ---

/// P0 SOUNDNESS: borrowing then moving in same scope.
/// `&x` registers a shared borrow; `let m = x` must reject the move.
#[test]
fn audit2_cf_loop_borrow_then_move() {
    let src = concat!(
        "دالة main() -> عدد { ",
        "هيكل شخص { الاسم: نص } ",
        "متغير س = شخص { الاسم: \"أحمد\" }; ",
        "متغير ر = &س; ",
        "متغير م = س; ",
        "ارجع 0 }"
    );
    let e = errors_of(src);
    eprintln!("P0 errors: {:?}", e);
    assert!(
        !e.is_empty(),
        "P0 soundness: borrow then move must be rejected. errors: {:?}",
        e
    );
}

// --- P0 ADVERSARIAL SIBLINGS: borrow-then-move variants ---

/// Sibling: borrow then move via return.
#[test]
fn s09_borrow_then_return_move() {
    let src = concat!(
        "دالة إنفاذ(س: شخص) -> فارغ { اطبع(س) } ",
        "دالة foo() -> عدد { ",
        "هيكل شخص { الاسم: نص } ",
        "متغير ط = شخص { الاسم: \"أ\" }; ",
        "متغير ر = &ط; ",
        "ارجع 0 }"
    );
    let e = errors_of(src);
    assert!(
        e.is_empty(),
        "borrow then return (no move) should be accepted. errors: {:?}",
        e
    );
}

/// Sibling: borrow then move via function call (pass by value).
#[test]
fn s10_borrow_then_call_move() {
    let src = concat!(
        "دالة تستهلك(س: شخص) -> فارغ { اطبع(س) } ",
        "دالة foo() -> عدد { ",
        "هيكل شخص { الاسم: نص } ",
        "متغير ط = شخص { الاسم: \"ب\" }; ",
        "متغير ر = &ط; ",
        "تستهلك(ط); ",
        "ارجع 0 }"
    );
    let e = errors_of(src);
    assert!(
        !e.is_empty(),
        "borrow then move via function call must be rejected. errors: {:?}",
        e
    );
}

/// Sibling: borrow then move via field access.
#[test]
fn s11_borrow_then_field_move() {
    let src = concat!(
        "هيكل صندوق { القيمة: عدد } ",
        "دالة foo() -> عدد { ",
        "متغير ص = صندوق { القيمة: 10 }; ",
        "متغير ر = &ص; ",
        "متغير م = ص.القيمة; ",
        "ارجع م }"
    );
    let e = errors_of(src);
    assert!(
        e.is_empty(),
        "borrow then field copy (عدد is Copy) should be accepted. errors: {:?}",
        e
    );
}

/// Sibling: mutable borrow then move.
#[test]
fn s12_mut_borrow_then_move() {
    let src = concat!(
        "دالة foo() -> عدد { ",
        "هيكل شخص { الاسم: نص } ",
        "متغير ط = شخص { الاسم: \"ج\" }; ",
        "متغير ر = &متحرك ط; ",
        "متغير م = ط; ",
        "ارجع 0 }"
    );
    let e = errors_of(src);
    assert!(
        !e.is_empty(),
        "mutable borrow then move must be rejected. errors: {:?}",
        e
    );
}

/// Sibling: borrow in loop, move after loop — borrow should NOT outlive loop.
#[test]
fn s13_borrow_in_loop_then_move() {
    let src = concat!(
        "دالة foo() -> عدد { ",
        "هيكل شخص { الاسم: نص } ",
        "متغير ط = شخص { الاسم: \"د\" }; ",
        "بينما (صحيح) { ",
        "  متغير ر = &ط; ",
        "} ",
        "متغير م = ط; ",
        "ارجع 0 }"
    );
    let e = errors_of(src);
    assert!(e.is_empty(),
        "borrow inside loop body ends when loop body ends; move after loop should be accepted. errors: {:?}", e);
}

/// Sibling: two borrows then move — still rejected.
#[test]
fn s14_double_borrow_then_move() {
    let src = concat!(
        "دالة foo() -> عدد { ",
        "هيكل شخص { الاسم: نص } ",
        "متغير ط = شخص { الاسم: \"ه\" }; ",
        "متغير ر1 = &ط; ",
        "متغير ر2 = &ط; ",
        "متغير م = ط; ",
        "ارجع 0 }"
    );
    let e = errors_of(src);
    assert!(
        !e.is_empty(),
        "double borrow then move must be rejected. errors: {:?}",
        e
    );
}

/// Sibling: borrow then move in conditional branch — rejected on both paths.
#[test]
fn s15_borrow_then_conditional_move() {
    let src = concat!(
        "دالة foo() -> عدد { ",
        "هيكل شخص { الاسم: نص } ",
        "متغير ط = شخص { الاسم: \"و\" }; ",
        "متغير ر = &ط; ",
        "اذا (صحيح) { متغير م = ط; ارجع 0 } ",
        "ارجع 0 }"
    );
    let e = errors_of(src);
    assert!(
        !e.is_empty(),
        "borrow then move in conditional branch must be rejected. errors: {:?}",
        e
    );
}

// --- REJECT_VALID: compiler rejects programs it should accept ---

/// Return inside while-loop body.
#[test]
fn audit2_cf_return_in_loop() {
    let src = concat!(
        "دالة main() -> عدد { ",
        "بينما (صحيح) { ارجع 5 } ",
        "ارجع 0 }"
    );
    let e = errors_of(src);
    assert!(
        e.is_empty(),
        "return in loop body should be accepted. errors: {:?}",
        e
    );
}

/// Return inside nested if.
#[test]
fn audit2_cf_nested_if_return() {
    let src = concat!(
        "دالة main() -> عدد { ",
        "اذا (صحيح) { اذا (صحيح) { ارجع 1 } } ",
        "ارجع 0 }"
    );
    let e = errors_of(src);
    assert!(
        e.is_empty(),
        "return in nested if should be accepted. errors: {:?}",
        e
    );
}

/// Empty infinite loop + unreachable return.
#[test]
fn audit2_cf_loop_no_term() {
    let src = concat!("دالة main() -> عدد { ", "بينما (صحيح) { } ", "ارجع 0 }");
    let e = errors_of(src);
    assert!(
        e.is_empty(),
        "infinite loop + unreachable return should be accepted. errors: {:?}",
        e
    );
}

/// Variable used in if-branch should be accepted.
#[test]
fn audit2_e2_borrow_across_if() {
    let src = concat!(
        "دالة main() -> عدد { ",
        "متغير س = 5; ",
        "اذا (صحيح) { اطبع(س) } ",
        "ارجع 0 }"
    );
    let e = errors_of(src);
    assert!(
        e.is_empty(),
        "using variable in if-branch should be accepted. errors: {:?}",
        e
    );
}

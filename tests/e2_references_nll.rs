//! E2 References / NLL Hardening — adversarial test matrix.
//!
//! Scope: full chain Reference creation → Borrow state → Place →
//! NLL / lifetime reasoning → Ownership state → MIR.
//!
//! Each probe answers: "Who decides?" — Borrow checker, Semantic, MIR.
//! E2 does NOT aim to rebuild Polonius. It proves Shahin's Place + Ownership
//! + NLL model is consistent with no conflicting authorities.
//!
//! HARNESS-INTEGRITY-1: These tests run SemanticArena + OwnershipPass +
//! ArenaToMir. Full OwnershipPass × MIR integration coverage gap tracked
//! in INVARIANTS.md.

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

/// Run the full chain: SemanticArena → OwnershipPass → ArenaToMir.
/// Returns ownership + semantic + MIR diagnostics.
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
    ownership.set_spans(spans.clone());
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

// ═══════════════════════════════════════════════════════════════════
// CATEGORY 1: Shared borrow — multiple reads allowed
// Who decides: Borrow checker
// ═══════════════════════════════════════════════════════════════════

/// Shared borrow then read original — should be accepted.
#[test]
fn e2_c1_shared_borrow_then_read() {
    let src = concat!(
        "دالة main() -> عدد { ",
        "هيكل شخص { الاسم: نص } ",
        "متغير س = شخص { الاسم: \"أحمد\" }; ",
        "متغير ر = &س; ",
        "اطبع(س.الاسم); ",
        "ارجع 0 }"
    );
    let e = errors_of(src);
    assert!(
        e.is_empty(),
        "C1: shared borrow then read original should be accepted. errors: {:?}",
        e
    );
}

/// Two shared borrows — should be accepted.
#[test]
fn e2_c1_two_shared_borrows() {
    let src = concat!(
        "دالة main() -> عدد { ",
        "هيكل شخص { الاسم: نص } ",
        "متغير س = شخص { الاسم: \"أحمد\" }; ",
        "متغير ر1 = &س; ",
        "متغير ر2 = &س; ",
        "اطبع(ر1.الاسم); ",
        "اطبع(ر2.الاسم); ",
        "ارجع 0 }"
    );
    let e = errors_of(src);
    assert!(
        e.is_empty(),
        "C1: two shared borrows should be accepted. errors: {:?}",
        e
    );
}

/// Shared borrow, use through borrow, then use original — should be accepted.
#[test]
fn e2_c1_borrow_use_original() {
    let src = concat!(
        "دالة main() -> عدد { ",
        "هيكل شخص { الاسم: نص } ",
        "متغير س = شخص { الاسم: \"أحمد\" }; ",
        "متغير ر = &س; ",
        "اطبع(ر.الاسم); ",
        "اطبع(س.الاسم); ",
        "ارجع 0 }"
    );
    let e = errors_of(src);
    assert!(
        e.is_empty(),
        "C1: shared borrow, use through borrow, then use original should be accepted. errors: {:?}",
        e
    );
}

// ═══════════════════════════════════════════════════════════════════
// CATEGORY 2: Mutable borrow — exclusive access
// Who decides: Borrow checker
// ═══════════════════════════════════════════════════════════════════

/// Mutable borrow then use through borrow — should be accepted.
#[test]
fn e2_c2_mut_borrow_use_through() {
    let src = concat!(
        "دالة main() -> عدد { ",
        "هيكل شخص { الاسم: نص } ",
        "متغير س = شخص { الاسم: \"أحمد\" }; ",
        "متغير ر = &متحرك س; ",
        "اطبع(ر.الاسم); ",
        "ارجع 0 }"
    );
    let e = errors_of(src);
    assert!(
        e.is_empty(),
        "C2: mutable borrow then use through borrow should be accepted. errors: {:?}",
        e
    );
}

/// Mutable borrow then use original — should be REJECTED.
#[test]
fn e2_c2_mut_borrow_then_read_original() {
    let src = concat!(
        "دالة main() -> عدد { ",
        "هيكل شخص { الاسم: نص } ",
        "متغير س = شخص { الاسم: \"أحمد\" }; ",
        "متغير ر = &متحرك س; ",
        "اطبع(س.الاسم); ",
        "ارجع 0 }"
    );
    let e = errors_of(src);
    assert!(
        !e.is_empty(),
        "C2: mutable borrow then read original must be rejected. errors: {:?}",
        e
    );
}

/// Mutable borrow then write original — should be REJECTED.
#[test]
fn e2_c2_mut_borrow_then_write_original() {
    let src = concat!(
        "دالة main() -> عدد { ",
        "هيكل شخص { الاسم: نص } ",
        "متغير س = شخص { الاسم: \"أحمد\" }; ",
        "متغير ر = &متحرك س; ",
        "س.الاسم = \"آخر\"; ",
        "ارجع 0 }"
    );
    let e = errors_of(src);
    assert!(
        !e.is_empty(),
        "C2: mutable borrow then write original must be rejected. errors: {:?}",
        e
    );
}

/// Mutable borrow ends at last use — use original after should be accepted.
#[test]
fn e2_c2_mut_borrow_ends_at_last_use() {
    let src = concat!(
        "دالة main() -> عدد { ",
        "هيكل شخص { الاسم: نص } ",
        "متغير س = شخص { الاسم: \"أحمد\" }; ",
        "متغير ر = &متحرك س; ",
        "اطبع(ر.الاسم); ",
        "اطبع(س.الاسم); ",
        "ارجع 0 }"
    );
    let e = errors_of(src);
    assert!(
        e.is_empty(),
        "C2: mutable borrow ends at last use, original accessible after. errors: {:?}",
        e
    );
}

// ═══════════════════════════════════════════════════════════════════
// CATEGORY 3: Borrow then move
// Who decides: Borrow checker (MoveWhileBorrowed)
// ═══════════════════════════════════════════════════════════════════

/// Shared borrow then move — should be REJECTED.
#[test]
fn e2_c3_shared_borrow_then_move() {
    let src = concat!(
        "دالة تستهلك(س: شخص) -> فارغ { اطبع(س) } ",
        "دالة main() -> عدد { ",
        "هيكل شخص { الاسم: نص } ",
        "متغير س = شخص { الاسم: \"أحمد\" }; ",
        "متغير ر = &س; ",
        "تستهلك(س); ",
        "ارجع 0 }"
    );
    let e = errors_of(src);
    assert!(
        !e.is_empty(),
        "C3: shared borrow then move must be rejected. errors: {:?}",
        e
    );
}

/// Mutable borrow then move — should be REJECTED.
#[test]
fn e2_c3_mut_borrow_then_move() {
    let src = concat!(
        "دالة تستهلك(س: شخص) -> فارغ { اطبع(س) } ",
        "دالة main() -> عدد { ",
        "هيكل شخص { الاسم: نص } ",
        "متغير س = شخص { الاسم: \"أحمد\" }; ",
        "متغير ر = &متحرك س; ",
        "تستهلك(س); ",
        "ارجع 0 }"
    );
    let e = errors_of(src);
    assert!(
        !e.is_empty(),
        "C3: mutable borrow then move must be rejected. errors: {:?}",
        e
    );
}

/// Borrow then move after borrow ends — should be accepted.
#[test]
fn e2_c3_borrow_ends_then_move() {
    let src = concat!(
        "دالة تستهلك(س: شخص) -> فارغ { اطبع(س) } ",
        "دالة main() -> عدد { ",
        "هيكل شخص { الاسم: نص } ",
        "متغير س = شخص { الاسم: \"أحمد\" }; ",
        "متغير ر = &س; ",
        "اطبع(ر.الاسم); ",
        "تستهلك(س); ",
        "ارجع 0 }"
    );
    let e = errors_of(src);
    assert!(
        e.is_empty(),
        "C3: borrow ends before move — should be accepted. errors: {:?}",
        e
    );
}

// ═══════════════════════════════════════════════════════════════════
// CATEGORY 4: Mutable aliasing — two &mut
// Who decides: Borrow checker (BorrowConflict)
// ═══════════════════════════════════════════════════════════════════

/// Two mutable borrows on same variable — should be REJECTED.
#[test]
fn e2_c4_two_mut_borrows_same() {
    let src = concat!(
        "دالة main() -> عدد { ",
        "هيكل شخص { الاسم: نص } ",
        "متغير س = شخص { الاسم: \"أحمد\" }; ",
        "متغير ر1 = &متحرك س; ",
        "متغير ر2 = &متحرك س; ",
        "ارجع 0 }"
    );
    let e = errors_of(src);
    assert!(
        !e.is_empty(),
        "C4: two mutable borrows on same variable must be rejected. errors: {:?}",
        e
    );
}

/// Mutable borrow, use first, then create second — should be REJECTED (first still live).
#[test]
fn e2_c4_sequential_mut_borrows() {
    let src = concat!(
        "دالة main() -> عدد { ",
        "هيكل شخص { الاسم: نص } ",
        "متغير س = شخص { الاسم: \"أحمد\" }; ",
        "متغير ر1 = &متحرك س; ",
        "اطبع(ر1.الاسم); ",
        "متغير ر2 = &متحرك س; ",
        "ارجع 0 }"
    );
    let e = errors_of(src);
    assert!(
        !e.is_empty(),
        "C4: sequential mutable borrows (first still live) must be rejected. errors: {:?}",
        e
    );
}

// ═══════════════════════════════════════════════════════════════════
// CATEGORY 5: Shared + mutable conflict
// Who decides: Borrow checker
// ═══════════════════════════════════════════════════════════════════

/// Shared borrow then create mutable — should be REJECTED.
#[test]
fn e2_c5_shared_then_mut() {
    let src = concat!(
        "دالة main() -> عدد { ",
        "هيكل شخص { الاسم: نص } ",
        "متغير س = شخص { الاسم: \"أحمد\" }; ",
        "متغير ر = &س; ",
        "متغير م = &متحرك س; ",
        "ارجع 0 }"
    );
    let e = errors_of(src);
    assert!(
        !e.is_empty(),
        "C5: shared borrow then create mutable must be rejected. errors: {:?}",
        e
    );
}

/// Mutable borrow then create shared — should be REJECTED.
#[test]
fn e2_c5_mut_then_shared() {
    let src = concat!(
        "دالة main() -> عدد { ",
        "هيكل شخص { الاسم: نص } ",
        "متغير س = شخص { الاسم: \"أحمد\" }; ",
        "متغير م = &متحرك س; ",
        "متغير ر = &س; ",
        "ارجع 0 }"
    );
    let e = errors_of(src);
    assert!(
        !e.is_empty(),
        "C5: mutable borrow then create shared must be rejected. errors: {:?}",
        e
    );
}

// ═══════════════════════════════════════════════════════════════════
// CATEGORY 6: Lifetime across branches
// Who decides: Borrow checker + path-sensitive ownership
// Requires: snapshot/restore/merge for if_statement
// ═══════════════════════════════════════════════════════════════════

/// Borrow before if — borrow should survive into both branches.
#[test]
fn e2_c6_borrow_survives_into_branches() {
    let src = concat!(
        "دالة main() -> عدد { ",
        "هيكل شخص { الاسم: نص } ",
        "متغير س = شخص { الاسم: \"أحمد\" }; ",
        "متغير ر = &س; ",
        "اذا (صحيح) { اطبع(ر.الاسم) } ",
        "اذا (خطأ) { اطبع(ر.الاسم) } ",
        "ارجع 0 }"
    );
    let e = errors_of(src);
    assert!(
        e.is_empty(),
        "C6: borrow should survive into both branches. errors: {:?}",
        e
    );
}

/// Borrow in if-branch only — should not leak outside.
#[test]
fn e2_c6_borrow_scoped_to_branch() {
    let src = concat!(
        "دالة main() -> عدد { ",
        "هيكل شخص { الاسم: نص } ",
        "متغير س = شخص { الاسم: \"أحمد\" }; ",
        "اذا (صحيح) { ",
        "  متغير ر = &س; ",
        "  اطبع(ر.الاسم); ",
        "} ",
        "اطبع(س.الاسم); ",
        "ارجع 0 }"
    );
    let e = errors_of(src);
    assert!(
        e.is_empty(),
        "C6: borrow scoped to branch should not leak. errors: {:?}",
        e
    );
}

/// Move in one branch — other branch and after-if should see moved.
#[test]
fn e2_c6_move_in_if_branch() {
    let src = concat!(
        "دالة تستهلك(س: شخص) -> فارغ { اطبع(س) } ",
        "دالة main() -> عدد { ",
        "هيكل شخص { الاسم: نص } ",
        "متغير س = شخص { الاسم: \"أحمد\" }; ",
        "اذا (صحيح) { تستهلك(س); } ",
        "ارجع 0 }"
    );
    let e = errors_of(src);
    assert!(
        e.is_empty(),
        "C6: move in if-branch — after-if sees moved, but function ends. errors: {:?}",
        e
    );
}

/// Move in both branches — should be accepted (definitely moved).
#[test]
fn e2_c6_move_in_both_branches() {
    let src = concat!(
        "دالة تستهلك(س: شخص) -> فارغ { اطبع(س) } ",
        "دالة main() -> عدد { ",
        "هيكل شخص { الاسم: نص } ",
        "متغير س = شخص { الاسم: \"أحمد\" }; ",
        "اذا (صحيح) { تستهلك(س); } ",
        "وإلا { تستهلك(س); } ",
        "ارجع 0 }"
    );
    let e = errors_of(src);
    assert!(
        e.is_empty(),
        "C6: move in both branches — definitely moved after. errors: {:?}",
        e
    );
}

/// Mutable borrow in if-branch, use original after — borrow ended at branch exit.
#[test]
fn e2_c6_mut_borrow_in_branch_only() {
    let src = concat!(
        "دالة main() -> عدد { ",
        "هيكل شخص { الاسم: نص } ",
        "متغير س = شخص { الاسم: \"أحمد\" }; ",
        "اذا (صحيح) { ",
        "  متغير ر = &متحرك س; ",
        "  اطبع(ر.الاسم); ",
        "} ",
        "اطبع(س.الاسم); ",
        "ارجع 0 }"
    );
    let e = errors_of(src);
    assert!(
        e.is_empty(),
        "C6: mutable borrow scoped to branch, original accessible after. errors: {:?}",
        e
    );
}

// ═══════════════════════════════════════════════════════════════════
// CATEGORY 7: Loop lifetime
// Who decides: Borrow checker + loop scoping
// ═══════════════════════════════════════════════════════════════════

/// Borrow inside loop body — should not leak outside.
#[test]
fn e2_c7_borrow_scoped_to_loop() {
    let src = concat!(
        "دالة main() -> عدد { ",
        "هيكل شخص { الاسم: نص } ",
        "متغير س = شخص { الاسم: \"أحمد\" }; ",
        "بينما (صحيح) { ",
        "  متغير ر = &س; ",
        "  اطبع(ر.الاسم); ",
        "} ",
        "اطبع(س.الاسم); ",
        "ارجع 0 }"
    );
    let e = errors_of(src);
    assert!(
        e.is_empty(),
        "C7: borrow scoped to loop body, original accessible after. errors: {:?}",
        e
    );
}

/// Mutable borrow inside loop body — original accessible after loop.
#[test]
fn e2_c7_mut_borrow_scoped_to_loop() {
    let src = concat!(
        "دالة main() -> عدد { ",
        "هيكل شخص { الاسم: نص } ",
        "متغير س = شخص { الاسم: \"أحمد\" }; ",
        "بينما (صحيح) { ",
        "  متغير ر = &متحرك س; ",
        "  اطبع(ر.الاسم); ",
        "} ",
        "اطبع(س.الاسم); ",
        "ارجع 0 }"
    );
    let e = errors_of(src);
    assert!(
        e.is_empty(),
        "C7: mutable borrow scoped to loop body, original accessible after. errors: {:?}",
        e
    );
}

/// Move inside loop body — after loop, variable is moved.
#[test]
fn e2_c7_move_inside_loop() {
    let src = concat!(
        "دالة تستهلك(س: شخص) -> فارغ { اطبع(س) } ",
        "دالة main() -> عدد { ",
        "هيكل شخص { الاسم: نص } ",
        "متغير س = شخص { الاسم: \"أحمد\" }; ",
        "بينما (صحيح) { ",
        "  تستهلك(س); ",
        "} ",
        "ارجع 0 }"
    );
    let e = errors_of(src);
    assert!(
        e.is_empty(),
        "C7: move inside loop — after loop, function ends. errors: {:?}",
        e
    );
}

// ═══════════════════════════════════════════════════════════════════
// CATEGORY 8: Partial borrows — field-level independence
// Who decides: Borrow checker (places_conflict)
// ═══════════════════════════════════════════════════════════════════

/// Mutable borrow field A, read field B — should be accepted (disjoint).
#[test]
fn e2_c8_partial_borrow_disjoint() {
    let src = concat!(
        "دالة main() -> عدد { ",
        "هيكل شخص { الاسم: نص, العمر: عدد } ",
        "متغير س = شخص { الاسم: \"أحمد\", العمر: 30 }; ",
        "متغير ر = &متحرك س.الاسم; ",
        "اطبع(س.العمر); ",
        "ارجع 0 }"
    );
    let e = errors_of(src);
    assert!(
        e.is_empty(),
        "C8: mutable borrow field A, read field B — disjoint, should be accepted. errors: {:?}",
        e
    );
}

/// Shared borrow field A, mutable borrow field B — should be accepted.
#[test]
fn e2_c8_shared_mutable_different_fields() {
    let src = concat!(
        "دالة main() -> عدد { ",
        "هيكل شخص { الاسم: نص, العمر: عدد } ",
        "متغير س = شخص { الاسم: \"أحمد\", العمر: 30 }; ",
        "متغير ر1 = &س.الاسم; ",
        "متغير ر2 = &متحرك س.العمر; ",
        "اطبع(ر1); ",
        "ارجع 0 }"
    );
    let e = errors_of(src);
    assert!(
        e.is_empty(),
        "C8: shared borrow field A, mutable borrow field B — disjoint. errors: {:?}",
        e
    );
}

/// Mutable borrow field A, mutable borrow field A — should be REJECTED.
#[test]
fn e2_c8_partial_borrow_same_field() {
    let src = concat!(
        "دالة main() -> عدد { ",
        "هيكل شخص { الاسم: نص, العمر: عدد } ",
        "متغير س = شخص { الاسم: \"أحمد\", العمر: 30 }; ",
        "متغير ر1 = &متحرك س.الاسم; ",
        "متغير ر2 = &متحرك س.الاسم; ",
        "ارجع 0 }"
    );
    let e = errors_of(src);
    assert!(
        !e.is_empty(),
        "C8: two mutable borrows on same field must be rejected. errors: {:?}",
        e
    );
}

/// Mutable borrow field A, move whole struct — should be REJECTED.
#[test]
fn e2_c8_borrow_field_then_move_whole() {
    let src = concat!(
        "دالة تستهلك(س: شخص) -> فارغ { اطبع(س) } ",
        "دالة main() -> عدد { ",
        "هيكل شخص { الاسم: نص, العمر: عدد } ",
        "متغير س = شخص { الاسم: \"أحمد\", العمر: 30 }; ",
        "متغير ر = &متحرك س.الاسم; ",
        "تستهلك(س); ",
        "ارجع 0 }"
    );
    let e = errors_of(src);
    assert!(
        !e.is_empty(),
        "C8: borrow field then move whole struct must be rejected. errors: {:?}",
        e
    );
}

/// Move field A, then read field B — should be accepted (partial move).
#[test]
fn e2_c8_move_field_a_read_field_b() {
    let src = concat!(
        "دالة main() -> عدد { ",
        "هيكل شخص { الاسم: نص, العمر: عدد } ",
        "متغير س = شخص { الاسم: \"أحمد\", العمر: 30 }; ",
        "متغير ن = س.الاسم; ",
        "اطبع(س.العمر); ",
        "ارجع 0 }"
    );
    let e = errors_of(src);
    assert!(
        e.is_empty(),
        "C8: move field A, read field B — partial move, should be accepted. errors: {:?}",
        e
    );
}

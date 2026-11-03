//! R8 — Enum Copy Derivation gates (بند §3.9).
//!
//! Frozen contract spec/04_ownership.md §3.9:
//!   Enum — "Move if any variant move; Copy if all copy".
//!
//! Probes written BEFORE any implementation (2026-08-15). RED/CONTROL discipline:
//!   - Test 1 (enum_all_copy_is_copy):              all-Copy payload → Copy  → RED now
//!   - Test 4 (enum_copy_affects_ownership_checking): derivation must affect
//!     ownership checking, not just metadata                                        → RED now
//!   - Test 2 (enum_move_payload_is_move):          نص payload → Move             → CONTROL (green now)
//!   - Test 3 (enum_mixed_is_move):                 any Move variant → Move       → CONTROL (green now)
//!
//! The negative cases must stay INVALID after the fix; the positive cases must flip GREEN.

use shahin::intern::{InternPool, SymbolId};
use shahin::ownership_pass::OwnershipPass;
use shahin::source_manager::FileId;
use std::collections::HashMap;

fn run_ownership_pass(source: &str) -> OwnershipPass {
    let lexer = shahin::lexer::Lexer::new(source);
    let mut _session = shahin::compiler_session::CompilerSession::default();
    let mut parser = shahin::parser::Parser::new(lexer, &mut _session, FileId::new());
    let program = parser.parse_program();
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
    pass
}

// Test 1 — all-Copy enum (عدد payload) must be Copy.
#[test]
fn enum_all_copy_is_copy() {
    // §3.9: Enum is Copy if ALL variant payloads are Copy.
    let source = r#"
    نوع خيار { ب(عدد) }
    
    دالة foo() {
        متغير س = خيار::ب(5);
        متغير س2 = س;        // Copy — س stays usable
        طابق س {
            خيار::ب(ع) => { }
        }
    }
    "#;
    let pass = run_ownership_pass(source);
    assert!(
        pass.valid(),
        "All-Copy enum should be Copy (§3.9): {:?}",
        pass.diagnostics()
    );
}

// Test 2 — CONTROL: enum with a Move payload (نص) must be Move.
#[test]
fn enum_move_payload_is_move() {
    // §3.9: Enum with a Move payload is Move — no automatic Copy.
    let source = r#"
    نوع خيار { ب(نص) }
    
    دالة foo() {
        متغير س = خيار::ب("مرحبا");
        متغير س2 = س;        // Move — س becomes invalid
        طابق س {
            خيار::ب(ع) => { }
        }
    }
    "#;
    let pass = run_ownership_pass(source);
    assert!(!pass.valid(), "Enum with Move payload must be Move (§3.9)");
}

// Test 3 — CONTROL: enum with ANY Move variant payload must be Move.
#[test]
fn enum_mixed_is_move() {
    // §3.9: Copy requires ALL variants Copy; a single Move variant makes it Move.
    let source = r#"
    نوع خيار { أ(عدد) ب(نص) }
    
    دالة foo() {
        متغير س = خيار::أ(5);
        متغير س2 = س;        // Move — س becomes invalid
        طابق س {
            خيار::أ(ع) => { }
            خيار::ب(ن) => { }
        }
    }
    "#;
    let pass = run_ownership_pass(source);
    assert!(
        !pass.valid(),
        "Enum with any Move payload must be Move (§3.9)"
    );
}

// Test 4 — the derivation must affect ownership checking, not just metadata.
#[test]
fn enum_copy_affects_ownership_checking() {
    // Multiple copies of the SAME variable — each must be a copy, not a move,
    // so the source stays usable (proves the derivation reaches ownership checks).
    let source = r#"
    نوع خيار { ب(عدد) }
    
    دالة foo() {
        متغير س = خيار::ب(1);
        متغير أ = س;        // Copy — س stays live
        متغير ب = س;        // Copy — س still live (would be UseAfterMove if moved)
        متغير ج = س;        // Copy
        طابق س {
            خيار::ب(ع) => { }
        }
    }
    "#;
    let pass = run_ownership_pass(source);
    assert!(
        pass.valid(),
        "Copy enum source stays usable after multiple copies: {:?}",
        pass.diagnostics()
    );
}

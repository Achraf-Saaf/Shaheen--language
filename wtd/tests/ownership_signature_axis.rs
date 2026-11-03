//! AO-OWNERSHIP-SIGNATURE-AXIS-01 — the arena's call-effects axis.
//!
//! The legacy analyzer has always classified a call's arguments from the
//! callee's `ParamOwnership` signature (Borrow / MutBorrow → a call-scoped
//! borrow, Move / Copy → nothing: a by-value argument is a READ of caller
//! memory, ADR-OWNERSHIP-ARGUMENT-TRANSFER-01). The arena owned no such axis,
//! so `OwnershipPass` moved every non-Copy argument and rejected programs the
//! legacy pipeline accepted (p8: `مصفوفة_عين(أ, 0, 7)` consumed `أ`).
//!
//! These cells pin the wired production path (CLI + LSP both call
//! `OwnershipPass::set_ownership_signatures`) and, separately, the
//! compatibility path used by harnesses that never wire the axis.

use std::collections::HashMap;

use shahin::compiler_session::CompilerSession;
use shahin::convert::convert_program;
use shahin::intern::{InternPool, SpanTable, SymbolId};
use shahin::lexer::Lexer;
use shahin::normalizer::normalize_program;
use shahin::ownership_pass::OwnershipPass;
use shahin::parser::Parser;
use shahin::semantic_arena::SemanticArena;
use shahin::source_manager::FileId;

struct Run {
    ownership_errors: Vec<String>,
    arena_errors: Vec<String>,
    declared_fn_missing_signature: Vec<String>,
    ownership_valid: bool,
}

/// Run SemanticArena → OwnershipPass. `wire_signatures` mirrors production
/// (main.rs / lsp::lint): the call axis is fed from the arena.
fn run(src: &str, wire_signatures: bool) -> Run {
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
    let node_type_ids: HashMap<_, _> = sema
        .iter_node_type_ids()
        .map(|(n, tid)| (n, tid.0))
        .collect();
    ownership.set_node_type_ids(node_type_ids);
    if wire_signatures {
        ownership.set_ownership_signatures(sema.ownership_signatures.clone());
    }

    // The axis must cover every declared function; a miss is E30010.
    let declared_fn_missing_signature: Vec<String> = sema
        .diagnostics
        .iter()
        .filter(|d| {
            d.code
                == Some(shahin::diagnostic::error_codes::OWN_MISSING_SIGNATURE)
        })
        .map(|d| d.message.clone())
        .collect();

    let mut symbol_strings: HashMap<SymbolId, String> = HashMap::new();
    for i in 0..sema.pool().len() {
        let sym = SymbolId(i);
        symbol_strings.insert(sym, sema.pool().get(sym).to_string());
    }
    ownership.run(&arena, root, symbol_strings);

    let arena_errors = sema
        .diagnostics
        .iter()
        .filter(|d| {
            d.code
                != Some(shahin::diagnostic::error_codes::OWN_MISSING_SIGNATURE)
        })
        .map(|d| d.message.clone())
        .collect();

    Run {
        ownership_errors: ownership.diagnostics().iter().map(|d| d.message.clone()).collect(),
        arena_errors,
        declared_fn_missing_signature,
        ownership_valid: ownership.valid(),
    }
}

const P8: &str = r#"
دالة رئيسية() -> عدد {
    متغير أ: مصفوفة<عدد>
    أ = مصفوفة_جديدة(4)
    مصفوفة_عين(أ, 0, 7)
    متغير ب = مصفوفة_احصل(أ, 0)
    رجع ب
}
"#;

/// p8, the concrete false positive: `مصفوفة_عين` is `[MutBorrow, Copy, Copy]`
/// in the shared registry, so the call borrows `أ` mutably for the call only.
/// The later `مصفوفة_احصل(أ, 0)` is therefore a normal read, not a use after
/// move.
#[test]
fn p8_mut_borrow_builtin_does_not_move_the_array() {
    let r = run(P8, true);
    assert!(
        r.arena_errors.is_empty(),
        "arena must accept p8: {:?}",
        r.arena_errors
    );
    assert!(
        r.ownership_errors.is_empty(),
        "wired axis: no ownership error expected, got {:?}",
        r.ownership_errors
    );
    assert!(r.ownership_valid);
}

/// Sensitivity guard: without the axis the pass still models a non-Copy call
/// argument as a move. This is the pre-axis behaviour, kept deliberately for
/// harnesses that never wire signatures — if p8 stops failing here, the axis
/// check is no longer testing anything on this path.
#[test]
fn p8_unwired_axis_keeps_the_historical_move() {
    let r = run(P8, false);
    assert!(
        r.ownership_errors.iter().any(|e| e.contains("UseAfterMove")),
        "unwired axis must still demonstrate the historical false positive: {:?}",
        r.ownership_errors
    );
}

/// The legacy by-value contract (ADR-OWNERSHIP-ARGUMENT-TRANSFER-01) holds on
/// the arena path too: a struct passed to a `Move` parameter is a read, so the
/// caller may keep using its local.
#[test]
fn by_value_struct_argument_is_a_read_on_the_arena_path() {
    let src = r#"
هيكل شخصيه { اسم: نص }
دالة ك_عن(س: شخصيه) { اطبع(س.اسم); }
دالة رئيسية() {
    متغير س = شخصيه { اسم: "أ" };
    ك_عن(س);
    اطبع(س.اسم);
}
"#;
    let r = run(src, true);
    assert!(
        r.ownership_errors.is_empty(),
        "by-value call argument must not consume the caller local: {:?}",
        r.ownership_errors
    );
}

/// MutBorrow keeps its meaning: calling a `&متحرك` parameter while a shared
/// borrow of the same local is still live must be rejected. This proves the
/// axis creates a real borrow, not just silence.
#[test]
fn mut_borrow_parameter_conflicts_with_a_live_shared_borrow() {
    let src = r#"
دالة تعديل(س: &متحرك عدد) { اطبع_عدد(س); }
دالة رئيسية() {
    متغير أ = 1;
    متغير ر = &أ;
    تعديل(أ);
    اطبع_عدد(ر);
}
"#;
    let r = run(src, true);
    assert!(
        r.ownership_errors.iter().any(|e| e.contains("استعارة")),
        "expected a borrow conflict, got {:?}",
        r.ownership_errors
    );
}

/// A `&` parameter creates a shared borrow, which coexists with another live
/// shared borrow. No error, and the call-scoped borrow must end with the call
/// (the later read of the original is unaffected).
#[test]
fn shared_borrow_parameter_coexists_with_a_live_shared_borrow() {
    let src = r#"
دالة عرض(س: &عدد) { اطبع_عدد(س); }
دالة رئيسية() {
    متغير أ = 1;
    متغير ر = &أ;
    عرض(أ);
    اطبع_عدد(ر);
    اطبع_عدد(أ);
}
"#;
    let r = run(src, true);
    assert!(
        r.ownership_errors.is_empty(),
        "shared borrow at a call must not conflict: {:?}",
        r.ownership_errors
    );
}

/// The borrow a call creates lasts exactly for the call: a later mutable
/// borrow of the same local must not conflict with a shared borrow that the
/// previous call already ended. This kills a borrow leak in the axis.
#[test]
fn call_scoped_borrow_ends_at_the_call() {
    let src = r#"
دالة عرض(س: &عدد) { اطبع_عدد(س); }
دالة تعديل(س: &متحرك عدد) { اطبع_عدد(س); }
دالة رئيسية() {
    متغير أ = 1;
    عرض(أ);
    تعديل(أ);
    اطبع_عدد(أ);
}
"#;
    let r = run(src, true);
    assert!(
        r.ownership_errors.is_empty(),
        "the shared borrow must end with its call: {:?}",
        r.ownership_errors
    );
}

/// A by-value argument is a read, not a transfer, so the caller may still move
/// the same local afterwards; the real move then takes effect.
#[test]
fn by_value_argument_does_not_block_a_later_real_move() {
    let src = r#"
هيكل شخصيه { اسم: نص }
دالة ك_عن(س: شخصيه) { اطبع(س.اسم); }
دالة رئيسية() {
    متغير س = شخصيه { اسم: "أ" };
    ك_عن(س);
    متغير ت = س;
    اطبع(ت.اسم);
}
"#;
    let r = run(src, true);
    assert!(
        r.ownership_errors.is_empty(),
        "call read then assignment transfer must both be legal: {:?}",
        r.ownership_errors
    );
}

/// Every declared function carries a signature after analysis, so the
/// whole-program registration check (E30010) is silent for a valid program.
#[test]
fn declared_functions_are_all_registered() {
    let src = r#"
دالة اول(س: عدد) -> عدد { رجع س; }
دالة ثاني(س: &مصفوفة<عدد>) { اطبع_عدد(س[0]); }
دالة رئيسية() { متغير أ = [1]; ثاني(أ); }
"#;
    let r = run(src, true);
    assert!(
        r.declared_fn_missing_signature.is_empty(),
        "E30010 must not fire for declared functions: {:?}",
        r.declared_fn_missing_signature
    );
}

/// The builtin table and the ownership table are one SSOT: every registered
/// builtin necessarily has a mode list (otherwise `all_builtins` could expose
/// a callable with no signature).
#[test]
fn every_builtin_has_an_ownership_signature() {
    let modes: HashMap<&'static str, _> =
        shahin::builtin_registry::builtin_ownership_signatures()
            .into_iter()
            .collect();
    let missing: Vec<String> = shahin::builtin_registry::all_builtins()
        .into_iter()
        .filter(|def| !modes.contains_key(def.name))
        .map(|def| def.name.to_string())
        .collect();
    assert!(
        missing.is_empty(),
        "builtins without an ownership signature: {:?}",
        missing
    );
}

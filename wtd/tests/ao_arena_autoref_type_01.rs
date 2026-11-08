//! AO-ARENA-AUTOREF-TYPE-01 — a `&T` parameter fed a *place*, and a `Ref` pair
//! compared by identity.
//!
//! Measured 2026-11-05 (probe `.temp/probe122/rc4_ref_autoref_probe.rs`): four
//! lib-suite cells were red and all four printed the arena's
//! `عدم تطابق النوع: توقع Ref(…) ولكن وجد …`. The probe split them into two
//! distinct facts, neither of which is a property of the programs:
//!
//! 1. **No auto-borrow on the type axis.** `src/semantic/mod.rs:7571-7594` is
//!    the ratified rule: when a `&T` parameter receives an argument that is a
//!    place, the compiler records a *Borrow* fact — the program never wrote
//!    `&`. The arena's `check_type_compatible` instead compared `Ref(T)` with
//!    the place's own type and rejected the call. Witnesses:
//!    `مصفوفة_عين(س, 0, 10)` against `م: &مصفوفة<عدد>` (both sides are
//!    `Array(عدد)`; only the wrapper differs) and `طول_نص(س.المدخل)` against
//!    `ن: &نص` (12 sites in `compiler/lexer.sha`).
//! 2. **A `Ref` pair was identity-only**, so `&Unknown` against `&حالة_محلل`
//!    failed while the same `Unknown` is compatible at top level. All 12
//!    self-host mismatches are that pair, caused by a struct declared *after*
//!    the function that annotates it (`هيكل محلل` at
//!    `compiler/combined_self_host.sha:1992`, used at `:1329`) — the resolution
//!    half is the already-filed `AO-ARENA-FORWARD-STRUCT-TYPE-IDENTITY-01` (#96).
//!
//! The witness cells for both facts live in the lib suite
//! (`src/lib.rs::test_array_with_loop`,
//! `src/lib.rs::test_arena_accepts_typed_raw_array_access`,
//! `src/lib.rs::test_compiler_lexer_sha`,
//! `src/semantic_arena.rs::rc4_locate_type_mismatches`). What is pinned HERE is
//! the other half of the contract — that the repair is narrow: places only,
//! argument positions only, and the pointee still has to match.

use shahin::compiler_session::CompilerSession;
use shahin::convert::convert_program;
use shahin::intern::InternPool;
use shahin::lexer::Lexer;
use shahin::normalizer::normalize_program;
use shahin::parser::Parser;
use shahin::semantic_arena::SemanticArena;
use shahin::source_manager::FileId;

/// The arena analyzer ALONE — so a verdict here can never be mistaken for the
/// legacy pass agreeing with itself.
fn arena_check(source: &str) -> (Vec<String>, bool) {
    let lexer = Lexer::new(source);
    let mut session = CompilerSession::default();
    let mut parser = Parser::new(lexer, &mut session, FileId::new());
    let program = parser.parse_program();
    let normalized = normalize_program(&program);
    let mut pool = InternPool::new();
    let mut spans = shahin::intern::SpanTable::new();
    let (arena, root) = convert_program(&normalized, &mut pool, &mut spans);
    let mut sema = SemanticArena::new();
    sema.set_pool(pool);
    sema.analyze(&arena, root);
    (
        sema.diagnostics.iter().map(|d| d.message.clone()).collect(),
        sema.valid,
    )
}

const ARRAY_EXTERN_HEADER: &str = r#"
    خارجي دالة مصفوفة_جديدة(سعة: عدد) -> مصفوفة<عدد>
    خارجي دالة مصفوفة_عين(م: &مصفوفة<عدد>, مؤشر: عدد, قيمة: عدد)
"#;

const TEXT_EXTERN_HEADER: &str = r#"
    خارجي دالة طول_نص(ن: &نص) -> عدد
"#;

// ── The measured false rejects ───────────────────────────────────────────

/// `مصفوفة_عين(س, 0, 10)` — `س` is a place of type `مصفوفة<عدد>`, the parameter
/// is `&مصفوفة<عدد>`. Same type, wrapper only: the call is legal.
#[test]
fn ao_autoref_extern_array_place_is_accepted() {
    let (messages, valid) = arena_check(&format!(
        r#"{}
        دالة اختبار() {{ غير_آمن {{
            متغير س = مصفوفة_جديدة(3)
            مصفوفة_عين(س, 0, 10)
        }} }}
        "#,
        ARRAY_EXTERN_HEADER
    ));
    assert!(
        valid,
        "a place argument must satisfy the `&مصفوفة<عدد>` parameter it is auto-borrowed into: {:?}",
        messages
    );
}

/// `طول_نص(ح.المدخل)` — a *projected* place (`س.المدخل` in
/// `compiler/lexer.sha:128`) against `ن: &نص`. The auto-borrow is not limited
/// to a bare identifier.
#[test]
fn ao_autoref_extern_field_place_is_accepted() {
    let (messages, valid) = arena_check(&format!(
        r#"{}
        هيكل ح {{ المدخل: نص }}
        دالة اختبار() {{ غير_آمن {{
            متغير س = ح {{ المدخل: "أه" }}
            متغير ط = طول_نص(س.المدخل)
        }} }}
        "#,
        TEXT_EXTERN_HEADER
    ));
    assert!(
        valid,
        "`طول_نص(س.المدخل)` is the spelling `compiler/lexer.sha` uses 12 times: {:?}",
        messages
    );
}

// ── The guards: the repair must not become a blanket accept ──────────────

/// The spelling `compiler/lexer_state.sha:38`/`:67` actually use:
/// `طول_نص((*س).المدخل)` where `س: &حالة_محلل`. Measured (probe `.temp/probe122`
/// probe C): a source `*` converts to `Node::PrefixExpression` with the interned
/// `*` operator — `Node::DereferenceExpression` is only minted synthetically by
/// `src/ownership_pass.rs` — so an operator-unaware place walker left these two
/// sites red after everything else went green.
#[test]
fn ao_autoref_extern_deref_projection_place_is_accepted() {
    let (messages, valid) = arena_check(&format!(
        r#"{}
        هيكل حالة_محلل {{ المدخل: نص }}
        دالة اختبار(س: &حالة_محلل) {{ غير_آمن {{
            متغير ط = طول_نص((*س).المدخل)
        }} }}
        "#,
        TEXT_EXTERN_HEADER
    ));
    assert!(
        valid,
        "`(*س).المدخل` is a place: {:?}",
        messages
    );
}

/// The `*` arm is a *place* rule, not a type rule. `(*س).العمر` is exactly as
/// much a place as `(*س).المدخل` — so if the repair were anything other than
/// "recognise the projection, then still compare the pointee", this call would
/// sail through. Without this cell a walker that returns `true` for every
/// projection chain is indistinguishable from the correct one.
#[test]
fn ao_autoref_deref_projection_still_checks_the_field_type() {
    let (messages, valid) = arena_check(&format!(
        r#"{}
        هيكل حالة_محلل {{ العمر: عدد }}
        دالة اختبار(س: &حالة_محلل) {{ غير_آمن {{
            متغير ط = طول_نص((*س).العمر)
        }} }}
        "#,
        TEXT_EXTERN_HEADER
    ));
    assert!(
        !valid,
        "a `عدد` place reached through `(*س).` must not satisfy `ن: &نص`: {:?}",
        messages
    );
    assert!(
        messages.iter().any(|m| m.contains("عدم تطابق النوع")),
        "the refusal must be the type-mismatch fact, reported through the whole projection chain: {:?}",
        messages
    );
}

/// A place projection ends at the first node that is NOT a projection. `!س` is
/// an operator applied to a place, and the result is a value — borrowing it is
/// the temporary case, not the auto-borrow case. This cell is the guard that the
/// `*` arm was added by operator, not by node kind: an operator-blind walker
/// would accept the call.
#[test]
fn ao_autoref_does_not_borrow_a_negation() {
    let (messages, valid) = arena_check(
        r#"
        خارجي دالة علم(ب: &منطقي) -> عدد
        دالة اختبار() { غير_آمن {
            متغير س = صحيح
            متغير ط = علم(ليس(س))
        } }
        "#,
    );
    assert!(
        !valid,
        "`!س` is a value, not a place, and must not be auto-borrowed: {:?}",
        messages
    );
}

/// A string literal is not a place. Borrowing it means borrowing a temporary
/// that dies with the statement — the boundary `AO-TEMPORARY-BORROW-REGION-01`
/// already holds — so the auto-borrow rule must NOT reach it.
#[test]
fn ao_autoref_does_not_borrow_a_temporary() {
    let (messages, valid) = arena_check(&format!(
        r#"{}
        دالة اختبار() {{ غير_آمن {{
            متغير ط = طول_نص("مباشر")
        }} }}
        "#,
        TEXT_EXTERN_HEADER
    ));
    assert!(
        !valid,
        "a literal argument is not a place and must not be auto-borrowed: {:?}",
        messages
    );
    assert!(
        messages
            .iter()
            .any(|m| m.contains("عدم تطابق النوع") && m.contains("توقع Ref(")),
        "the refusal must be the type-mismatch fact, not a silent drop: {:?}",
        messages
    );
}

/// Unwrapping the `Ref` keeps the pointee check: a `&نص` parameter given a
/// place of type `عدد` is still a type error.
#[test]
fn ao_autoref_still_checks_the_pointee() {
    let (messages, valid) = arena_check(&format!(
        r#"{}
        دالة اختبار() {{ غير_آمن {{
            متغير ن = 5
            متغير ط = طول_نص(ن)
        }} }}
        "#,
        TEXT_EXTERN_HEADER
    ));
    assert!(
        !valid,
        "auto-borrow cannot make a `عدد` place satisfy `&نص`: {:?}",
        messages
    );
    assert!(
        messages.iter().any(|m| m.contains("عدم تطابق النوع")),
        "the mismatch must still be reported: {:?}",
        messages
    );
}

/// The rule is an ARGUMENT-position rule. A binding annotated `&نص` fed a place
/// of type `نص` is not a call, and the language requires the program to write
/// the `&` there.
#[test]
fn ao_autoref_is_argument_position_only() {
    let (messages, valid) = arena_check(&format!(
        r#"{}
        دالة اختبار() {{ غير_آمن {{
            متغير س = "نص"
            متغير ب = &س
            اطبع(طول_نص(س))
        }} }}
        "#,
        TEXT_EXTERN_HEADER
    ));
    // This program is legal and must stay legal — it is the explicit spelling.
    assert!(
        valid,
        "the explicit `&` spelling must be unaffected: {:?}",
        messages
    );

    let (messages2, valid2) = arena_check(&format!(
        r#"{}
        دالة اختبار() {{ غير_آمن {{
            متغير س = "نص"
            متغير ب: &نص = س
        }} }}
        "#,
        TEXT_EXTERN_HEADER
    ));
    assert!(
        !valid2,
        "a non-argument position must still require the written `&`: {:?}",
        messages2
    );
}

//! MFC-A3 — the [M-3] unresolved-generic-inference barrier (Phase MFC-3).
//!
//! Approved contract (Director, MFC-A3): every generic-call resolution path
//! must land on EXACTLY ONE of two terminals —
//!   ACCEPT → RESOLVED → MIR
//!   UNRESOLVED → E20018 (coded SEMANTIC diagnostic) → STOP
//! with NO third path (`UNRESOLVED → Unknown → MIR`) and NO unresolved/partial
//! mapping ever reaching ArenaToMir monomorphization (no E0.3.1 ICE, no
//! fabricated `__unk` specialization, no legacy English "Could not resolve
//! concrete types" leaking from the lowering path).
//!
//! Diagnostic: `SEM_GENERIC_INFERENCE = ErrorCode::semantic(18)` → renders
//! **E20018**. Choice pinned after auditing the full ErrorCode table: 18 is
//! the first number unused in the E2xxxx render space (used: semantic 1-13,
//! 20-23; type_error 1-17, 100-164). It is a SEMANTIC-category code, NOT the
//! colliding E20001 (SEM_UNDEFINED_VARIABLE == trait TRAIT_NOT_IMPLEMENTED).
//!
//! Baseline: 3b2e018 (MFC-1: 3434d3c; MFC-2: cb1818a).

use shahin::arena_to_mir::ArenaToMir;
use shahin::compiler_session::CompilerSession;
use shahin::convert::convert_program;
use shahin::diagnostic::{error_codes, ErrorCode};
use shahin::intern::{InternPool, SpanTable};
use shahin::lexer::Lexer;
use shahin::normalizer::normalize_program;
use shahin::parser::Parser;
use shahin::semantic_arena::SemanticArena;
use shahin::source_manager::FileId;

struct Output {
    mir_names: Vec<String>,
    sema_codes: Vec<Option<ErrorCode>>,
    sema_messages: Vec<String>,
    mir_errors: Vec<String>,
    iced: bool,
}

fn normalize_name(n: &str) -> String {
    n.chars()
        .map(|c| match c {
            'أ' | 'إ' | 'آ' => 'ا',
            'ة' => 'ه',
            'ى' => 'ي',
            other => other,
        })
        .collect()
}

fn count_specializations(names: &[String], fn_name: &str) -> usize {
    let prefix = format!("{}__", normalize_name(fn_name));
    names
        .iter()
        .filter(|n| normalize_name(n).starts_with(&prefix))
        .count()
}

fn compile(source: &str) -> Output {
    let lexer = Lexer::new(source);
    let mut session = CompilerSession::default();
    let mut parser = Parser::new(lexer, &mut session, FileId::new());
    let program = parser.parse_program();
    assert!(
        parser.errors().is_empty(),
        "A3 programs must parse cleanly, got {:?}",
        parser.errors()
    );
    let normalized = normalize_program(&program);
    let mut pool = InternPool::new();
    let mut spans = SpanTable::new();
    let (arena, root) = convert_program(&normalized, &mut pool, &mut spans);
    let mut sema = SemanticArena::new();
    sema.set_pool(pool);
    sema.analyze(&arena, root);
    let sema_codes: Vec<Option<ErrorCode>> = sema.diagnostics.iter().map(|d| d.code).collect();
    let sema_messages: Vec<String> = sema.diagnostics.iter().map(|d| d.message.clone()).collect();
    let mut a2m = ArenaToMir::new(&sema);
    // A3 hard gate: generate_mir must NEVER panic on any of these inputs.
    let hook = std::panic::take_hook();
    std::panic::set_hook(Box::new(|_| {}));
    let r = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| {
        a2m.generate_mir(&arena, &sema, root)
    }));
    std::panic::set_hook(hook);
    let (fns, mir_errors, iced) = match r {
        Ok((fns, errs)) => (fns, errs, false),
        Err(_) => (Vec::new(), Vec::new(), true),
    };
    let mir_names: Vec<String> = fns.iter().filter_map(|f| f.name.clone()).collect();
    Output {
        mir_names,
        sema_codes,
        sema_messages,
        mir_errors,
        iced,
    }
}

/// Presence of the coded E20018 semantic diagnostic (provider-agnostic helper).
fn has_e20018(out: &Output) -> bool {
    out.sema_codes
        .iter()
        .any(|c| *c == Some(error_codes::SEM_GENERIC_INFERENCE))
}

// ---------------------------------------------------------------------------
// 1. Fully unresolved (0 args) — top level
// ---------------------------------------------------------------------------

#[test]
fn a3_01_fully_unresolved_stops_with_e20018_no_ice() {
    let out = compile(
        "دالة هوية<ت>(س: ت) -> ت { ارجع س }
         دالة main() -> عدد { متغير م = هوية(); ارجع 0 }",
    );
    assert!(!out.iced, "no ICE on fully-unresolved call");
    assert!(
        has_e20018(&out),
        "E20018 must fire: {:?}",
        out.sema_messages
    );
    assert_eq!(
        count_specializations(&out.mir_names, "هوية"),
        0,
        "{:?}",
        out.mir_names
    );
    assert!(out.mir_names.iter().all(|n| !n.contains("__unk")));
}

// ---------------------------------------------------------------------------
// 2. Partially inferred (زوج(42)) on the SECOND declared param — top level.
//    This is the Director's sharpest case: inference that is incomplete, not
//    fully-unknown, must not become a silent omission NOR reach MIR.
// ---------------------------------------------------------------------------

#[test]
fn a3_02_partial_inference_zog_top_level_e20018_no_ice() {
    let out = compile(
        "دالة زوج<a, ب>(س: أ, ص: ب) -> أ { ارجع س }
         دالة main() -> عدد { ارجع زوج(42) }",
    );
    assert!(!out.iced, "no ICE on partial inference");
    assert!(
        has_e20018(&out),
        "partial inference must be E20018: {:?}",
        out.sema_messages
    );
    assert_eq!(
        count_specializations(&out.mir_names, "زوج"),
        0,
        "{:?}",
        out.mir_names
    );
    assert!(out.mir_names.iter().all(|n| !n.contains("__unk")));
}

// ---------------------------------------------------------------------------
// 3. THE partial case INSIDE a generic body: خارج<ت>{ زوج(42) }. Before A3
//    this PANICKED (E0.3.1 ICE at arena_to_mir.rs:303). A3 must produce the
//    coded semantic diagnostic and STOP with NO specialization and NO ICE.
// ---------------------------------------------------------------------------

#[test]
fn a3_03_partial_inference_inside_generic_body_no_ice_e20018() {
    let out = compile(
        "دالة زوج<a, ب>(س: أ, ص: ب) -> أ { ارجع س }
         دالة خارج<ت>(س: ت) -> ت { متغير أ = زوج(42); ارجع أ }
         دالة main() -> عدد { متغير م = خارج(5); ارجع 0 }",
    );
    assert!(!out.iced, "the former E0.3.1 ICE must be gone");
    assert!(
        has_e20018(&out),
        "partial-in-generic must be E20018: {:?}",
        out.sema_messages
    );
    assert_eq!(
        count_specializations(&out.mir_names, "زوج"),
        0,
        "{:?}",
        out.mir_names
    );
    assert!(out.mir_names.iter().all(|n| !n.contains("__unk")));
}

// ---------------------------------------------------------------------------
// 4. Turbofish primitive: هوية::<عدد>(5) — the primitive type arg must resolve
//    (ACCEPT → RESOLVED → MIR), NOT spuriously report "متغير غير معرّف: عدد".
// ---------------------------------------------------------------------------

#[test]
fn a3_04_turbofish_primitive_resolves() {
    let out = compile(
        "دالة هوية<ت>(س: ت) -> ت { ارجع س }
         دالة main() -> عدد { متغير م = هوية::<عدد>(5); ارجع 0 }",
    );
    assert!(!out.iced, "no ICE on turbofish primitive");
    assert!(
        !has_e20018(&out),
        "resolved turbofish must not be E20018: {:?}",
        out.sema_messages
    );
    assert!(
        !out.sema_messages
            .iter()
            .any(|m| m.contains("غير معرّف: عدد")),
        "primitive type arg must not report undefined variable: {:?}",
        out.sema_messages
    );
    assert_eq!(
        count_specializations(&out.mir_names, "هوية"),
        1,
        "{:?}",
        out.mir_names
    );
}

// ---------------------------------------------------------------------------
// 5. Nested generic calls — ACCEPT → RESOLVED → MIR (both instances exist).
// ---------------------------------------------------------------------------

#[test]
fn a3_05_nested_generic_calls_resolve() {
    let out = compile(
        "دالة أولا<ت>(س: ت) -> ت { ارجع س }
         دالة ثانية<ت>(س: ت) -> ت { ارجع أولا(س) }
         دالة main() -> عدد { متغير م = ثانية(5); ارجع 0 }",
    );
    assert!(!out.iced);
    assert_eq!(
        count_specializations(&out.mir_names, "ثانية"),
        1,
        "{:?}",
        out.mir_names
    );
    assert_eq!(
        count_specializations(&out.mir_names, "أولا"),
        1,
        "{:?}",
        out.mir_names
    );
}

// ---------------------------------------------------------------------------
// 6. Generic inside generic body (fully deferred via TypeVar arg) — resolves.
// ---------------------------------------------------------------------------

#[test]
fn a3_06_generic_inside_generic_body_resolves() {
    let out = compile(
        "دالة داخل<ت>(س: ت) -> ت { ارجع س }
         دالة خارج<ت>(س: ت) -> ت { متغير أ = داخل(س); ارجع أ }
         دالة main() -> عدد { متغير م = خارج(5); ارجع 0 }",
    );
    assert!(!out.iced);
    assert!(
        !has_e20018(&out),
        "deferred TypeVar-arg call must resolve: {:?}",
        out.sema_messages
    );
    assert_eq!(
        count_specializations(&out.mir_names, "داخل"),
        1,
        "{:?}",
        out.mir_names
    );
    assert_eq!(
        count_specializations(&out.mir_names, "خارج"),
        1,
        "{:?}",
        out.mir_names
    );
}

// ---------------------------------------------------------------------------
// 7. Void-valued argument — an invalid mapping value must be E20018, never a
//    legacy English "Could not resolve concrete types" MIR error, never a spec.
// ---------------------------------------------------------------------------

#[test]
fn a3_07_void_arg_is_e20018_not_mir_error() {
    let out = compile(
        "دالة هوية<ت>(س: ت) -> ت { ارجع س }
         دالة فرغ() -> خلاء { }
         دالة main() -> عدد { متغير م = هوية(فرغ()); ارجع 0 }",
    );
    assert!(!out.iced);
    assert!(
        has_e20018(&out),
        "Void arg must be E20018: {:?}",
        out.sema_messages
    );
    assert!(
        out.mir_errors
            .iter()
            .all(|e| !e.contains("Could not resolve concrete types")),
        "legacy English MIR error must not leak: {:?}",
        out.mir_errors
    );
    assert_eq!(
        count_specializations(&out.mir_names, "هوية"),
        0,
        "{:?}",
        out.mir_names
    );
}

// ---------------------------------------------------------------------------
// 8. Normal valid generic call — unaffected, ACCEPT → RESOLVED → MIR.
// ---------------------------------------------------------------------------

#[test]
fn a3_08_valid_call_unaffected() {
    let out = compile(
        "دالة هوية<ت>(س: ت) -> ت { ارجع س }
         دالة main() -> عدد { متغير م = هوية(5); ارجع 0 }",
    );
    assert!(!out.iced);
    assert!(!has_e20018(&out), "{:?}", out.sema_messages);
    assert_eq!(
        count_specializations(&out.mir_names, "هوية"),
        1,
        "{:?}",
        out.mir_names
    );
}

// ---------------------------------------------------------------------------
// 9. Diagnostic code uniqueness sanity — E20018 must NOT be the colliding
//    E20001 (SEM_UNDEFINED_VARIABLE) nor trait TRAIT_NOT_IMPLEMENTED.
// ---------------------------------------------------------------------------

#[test]
fn a3_09_e20018_is_distinct_from_colliding_e20001() {
    assert_eq!(error_codes::SEM_GENERIC_INFERENCE.as_str(), "E20018");
    assert_ne!(
        error_codes::SEM_GENERIC_INFERENCE,
        error_codes::SEM_UNDEFINED_VARIABLE
    );
    // F-A3.1: SEM_UNDEFINED_VARIABLE == semantic(1) and TRAIT_NOT_IMPLEMENTED ==
    // type_error(1) BOTH render E20001 — the collision that makes E20001 unusable
    // for inference. SEM_GENERIC_INFERENCE == semantic(18) must render E20018,
    // distinct from the colliding pair.
    assert_eq!(error_codes::SEM_UNDEFINED_VARIABLE.as_str(), "E20001");
}

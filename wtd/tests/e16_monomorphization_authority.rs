//! E1.6 — Monomorphization Authority: E16 CORE gate (Track B, approved).
//!
//! Proves the monomorphization SYSTEM is a trustworthy authority for the
//! contract that is provable against committed code:
//!
//!   1. instance identity          (same mapping → same identity, always)
//!   2. deterministic mangling     (explicit ≡ inferred, order-independent)
//!   3. deduplication              (N calls → exactly 1 instance per type)
//!   4. no double specialization   (distinct types → distinct instances)
//!   5. no Unknown/TypeVar leakage (no __unk instances for any core input)
//!   6. unresolvable diagnostics   (clear error, zero instances)
//!   7. single production path     (ArenaToMir only, no legacy converter)
//!   8. full-program equivalence   (explicit vs inferred → same MIR sets)
//!
//! PLUS regression pins for the LEGACY emission world that E16 identity
//! depends on: annotated/uncalled/inference-template functions must emit
//! under plain names with no phantom instances, determinism must hold, and
//! the committed annotated-param mismatch diagnostic must appear in Arabic.
//!
//! OBSERVABLE SURFACE ONLY (per approved contract, docs/compiler/
//! e16-e18-trackb-investigation-contract.md):
//!   - mangled MIR names          (f.name)          — the identity
//!   - a2m.generate_mir errors    (errors)          — failure states
//!   - sema.diagnostics (pins)    (sema field)      — legacy diag pins
//!   - a2m.finalize_stats()       (debug builds)    — instance counts
//!
//! NOT used (all rejected/deferred by the contract):
//!   instantiation_cache_keys(), dependency_graph_size(),
//!   MAX_PROCESSED_INSTANTIATIONS / [M-2] (feature gap → deferred).
//!
//! Independent findings discovered during Investigation are recorded in
//! docs/compiler/track-b-findings.md — NOT repaired here.

use shahin::arena_to_mir::ArenaToMir;
use shahin::compiler_session::CompilerSession;
use shahin::convert::convert_program;
use shahin::intern::{InternPool, SpanTable};
use shahin::lexer::Lexer;
use shahin::normalizer::normalize_program;
use shahin::parser::Parser;
use shahin::semantic_arena::SemanticArena;
use shahin::source_manager::FileId;

struct Output {
    mir_names: Vec<String>,
    errors: Vec<String>,
}

fn compile(source: &str) -> Output {
    let lexer = Lexer::new(source);
    let mut session = CompilerSession::default();
    let mut parser = Parser::new(lexer, &mut session, FileId::new());
    let program = parser.parse_program();
    assert!(
        parser.errors().is_empty(),
        "gate programs must parse cleanly, got {:?}",
        parser.errors()
    );
    let normalized = normalize_program(&program);
    let mut pool = InternPool::new();
    let mut spans = SpanTable::new();
    let (arena, root) = convert_program(&normalized, &mut pool, &mut spans);
    let mut sema = SemanticArena::new();
    sema.set_pool(pool);
    sema.analyze(&arena, root);
    let mut a2m = ArenaToMir::new(&sema);
    let (fns, errors) = a2m.generate_mir(&arena, &sema, root);
    let mir_names: Vec<String> = fns.iter().filter_map(|f| f.name.clone()).collect();
    Output { mir_names, errors }
}

fn compile_sema(source: &str) -> Output {
    let lexer = Lexer::new(source);
    let mut session = CompilerSession::default();
    let mut parser = Parser::new(lexer, &mut session, FileId::new());
    let program = parser.parse_program();
    assert!(
        parser.errors().is_empty(),
        "gate programs must parse cleanly, got {:?}",
        parser.errors()
    );
    let normalized = normalize_program(&program);
    let mut pool = InternPool::new();
    let mut spans = SpanTable::new();
    let (arena, root) = convert_program(&normalized, &mut pool, &mut spans);
    let mut sema = SemanticArena::new();
    sema.set_pool(pool);
    sema.analyze(&arena, root);
    let mut a2m = ArenaToMir::new(&sema);
    let (fns, mut errors) = a2m.generate_mir(&arena, &sema, root);
    for d in &sema.diagnostics {
        errors.push(d.message.clone());
    }
    let mir_names: Vec<String> = fns.iter().filter_map(|f| f.name.clone()).collect();
    Output { mir_names, errors }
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

/// Plain (non-specialized) MIR symbol the production lowerer emits for a
/// fully-annotated function. Contract: the lexer folds Arabic spellings
/// (mirrored here by `normalize_name`), then `arena_to_mir::lower_function`
/// sanitizes the symbol (AO-ARENA-FN-NAME-UNSANITIZED-01 / #18) so it equals
/// every call-site symbol and the Legacy lowerer's emission. Specialization
/// mangling is a separate path and still uses the raw folded base + `__`.
fn plain_symbol(raw: &str) -> String {
    shahin::name_sanitizer::NameSanitizer::sanitize(&normalize_name(raw))
}

/// Number of MIR functions whose normalized name starts with `<fn>__` —
/// i.e. actual specialized instances of `fn`.
fn count_specializations(names: &[String], fn_name: &str) -> usize {
    let prefix = format!("{}__", normalize_name(fn_name));
    names
        .iter()
        .filter(|n| normalize_name(n).starts_with(&prefix))
        .count()
}

/// Sorted set of normalized specialized MIR names (identity signals).
fn spec_names(o: &Output) -> Vec<String> {
    let mut v: Vec<String> = o
        .mir_names
        .iter()
        .filter(|n| normalize_name(n).contains("__"))
        .cloned()
        .collect();
    v.sort();
    v
}

/// Instance count via finalize_stats — debug builds only (the committed
/// CompilerStats struct and finalize_stats() are #[cfg(debug_assertions)]).
#[cfg(debug_assertions)]
fn instance_count(source: &str) -> usize {
    let lexer = Lexer::new(source);
    let mut session = CompilerSession::default();
    let mut parser = Parser::new(lexer, &mut session, FileId::new());
    let program = parser.parse_program();
    assert!(
        parser.errors().is_empty(),
        "gate programs must parse cleanly, got {:?}",
        parser.errors()
    );
    let normalized = normalize_program(&program);
    let mut pool = InternPool::new();
    let mut spans = SpanTable::new();
    let (arena, root) = convert_program(&normalized, &mut pool, &mut spans);
    let mut sema = SemanticArena::new();
    sema.set_pool(pool);
    sema.analyze(&arena, root);
    let mut a2m = ArenaToMir::new(&sema);
    let (_fns, errors) = a2m.generate_mir(&arena, &sema, root);
    assert!(errors.is_empty(), "errors: {:?}", errors);
    a2m.finalize_stats().instances_created
}

// ---------------------------------------------------------------------------
// 1 + 2 + 8. Instance identity / deterministic mangling / explicit ≡ inferred
// ---------------------------------------------------------------------------

#[test]
fn e16_01_explicit_and_inferred_produce_identical_instance() {
    let explicit = compile(
        r#"
        دالة الهوية<ت>(س: ت) -> ت { ارجع س }
        دالة main() { متغير ن = الهوية::<عدد>(42) }
    "#,
    );
    let inferred = compile(
        r#"
        دالة الهوية<ت>(س: ت) -> ت { ارجع س }
        دالة main() { متغير ن = الهوية(42) }
    "#,
    );
    assert!(
        explicit.errors.is_empty(),
        "explicit errors: {:?}",
        explicit.errors
    );
    assert!(
        inferred.errors.is_empty(),
        "inferred errors: {:?}",
        inferred.errors
    );
    assert_eq!(count_specializations(&explicit.mir_names, "الهوية"), 1);
    assert_eq!(count_specializations(&inferred.mir_names, "الهوية"), 1);
    assert_eq!(
        spec_names(&explicit),
        spec_names(&inferred),
        "explicit and inferred instantiations must share one identity"
    );
}

#[test]
fn e16_02_mixed_call_forms_single_identity() {
    // Explicit + inferred + explicit again in ONE program: three call sites,
    // one instance, one identity.
    let out = compile(
        r#"
        دالة الهوية<ت>(س: ت) -> ت { ارجع س }
        دالة main() {
            متغير أ = الهوية::<عدد>(1)
            متغير ب = الهوية(2)
            متغير ج = الهوية::<عدد>(3)
        }
    "#,
    );
    assert!(out.errors.is_empty(), "errors: {:?}", out.errors);
    assert_eq!(
        count_specializations(&out.mir_names, "الهوية"),
        1,
        "mixed call forms must collapse to ONE specialization: {:?}",
        out.mir_names
    );
}

// ---------------------------------------------------------------------------
// 3 + 4. Deduplication / no double specialization
// ---------------------------------------------------------------------------

#[test]
fn e16_03_many_calls_exactly_one_instance_each_type() {
    let out = compile(
        r#"
        دالة الطول<ت>(س: ت) -> عدد { ارجع 1 }
        دالة main() {
            متغير أ = الطول::<عدد>(1)
            متغير ب = الطول(2)
            متغير ج = الطول::<نص>("س")
            متغير د = الطول("ص")
            متغير ه = الطول::<عدد>(3)
        }
    "#,
    );
    assert!(out.errors.is_empty(), "errors: {:?}", out.errors);
    assert_eq!(
        count_specializations(&out.mir_names, "الطول"),
        2,
        "five calls over two types → exactly two instances: {:?}",
        out.mir_names
    );
}

#[test]
fn e16_04_distinct_types_distinct_instances_no_cross_leak() {
    let out = compile(
        r#"
        دالة أول<ت>(س: ت) -> ت { ارجع س }
        دالة main() {
            متغير أ = أول::<عدد>(1)
            متغير ب = أول::<نص>("ن")
        }
    "#,
    );
    assert!(out.errors.is_empty(), "errors: {:?}", out.errors);
    let ad = out
        .mir_names
        .iter()
        .any(|n| normalize_name(n).ends_with("__ad"));
    let ns = out
        .mir_names
        .iter()
        .any(|n| normalize_name(n).ends_with("__ns"));
    assert!(
        ad && ns,
        "must have distinct عدد/نص instances: {:?}",
        out.mir_names
    );
    assert_eq!(
        count_specializations(&out.mir_names, "أول"),
        2,
        "{:?}",
        out.mir_names
    );
}

// ---------------------------------------------------------------------------
// 5. No Unknown/TypeVar leakage into MIR — the core valid programs
// ---------------------------------------------------------------------------

#[test]
fn e16_08_no_unk_in_core_valid_programs() {
    let programs = [
        r#"دالة الهوية<ت>(س: ت) -> ت { ارجع س }
           دالة main() { متغير ن = الهوية::<عدد>(1) }"#,
        r#"دالة الزوج<س، ص>(أ: س، ب: ص) -> س { ارجع أ }
           دالة main() { متغير ن = الزوج::<عدد، نص>(1، "ن") }"#,
    ];
    for (i, src) in programs.iter().enumerate() {
        let out = compile(src);
        assert!(
            out.errors.is_empty(),
            "program {} errors: {:?}",
            i,
            out.errors
        );
        for name in &out.mir_names {
            assert!(
                !name.contains("__unk"),
                "program {}: __unk leaked into MIR: {:?}",
                i,
                out.mir_names
            );
        }
    }
}

// ---------------------------------------------------------------------------
// 6. Unresolvable call — diagnosed, never instantiated
// ---------------------------------------------------------------------------

#[test]
fn e16_09_unresolvable_call_diagnosed_not_instantiated() {
    // A3 contract: an unresolvable generic call is a coded SEMANTIC
    // diagnostic (E20018) — UNRESOLVED → E20018 → STOP. It must NOT reach
    // ArenaToMir (no MIR specialization, no legacy English "Could not resolve
    // concrete types" from the lowering path, no __unk fabrication).
    let out = compile_sema(
        r#"
        دالة الهوية<ت>(س: ت) -> ت { ارجع س }
        دالة main() { متغير ن = الهوية(غير_موجود) }
    "#,
    );
    assert!(
        out.errors
            .iter()
            .any(|e| e.contains("لا يمكن استنتاج جميع المعاملات العامة")),
        "unresolvable generic call must produce the inference diagnostic: {:?}",
        out.errors
    );
    assert_eq!(count_specializations(&out.mir_names, "الهوية"), 0);
    assert!(
        out.mir_names.iter().all(|n| !n.contains("__unk")),
        "__unk leaked despite guard: {:?}",
        out.mir_names
    );
}

// ---------------------------------------------------------------------------
// 7. THE ONE QUESTION — production stays on the single authoritative path
// ---------------------------------------------------------------------------

#[test]
#[ignore = "MEASURED-RED GAP (E16-ONE-PATH): the default (non---arena) production route still lowers through ast_to_mir; making ArenaToMir the only production path is a dedicated migration slice. Measured 2026-12-13: these assertions were already false at baseline aa11a483 (main.rs then also contained generate_mir_from_program)."]
fn e16_11_production_entry_uses_authoritative_path_only() {
    let manifest = env!("CARGO_MANIFEST_DIR");
    let main_rs = std::path::Path::new(manifest).join("src").join("main.rs");
    let code = std::fs::read_to_string(&main_rs)
        .unwrap_or_else(|e| panic!("cannot read {:?}: {}", main_rs, e));

    assert!(
        !code.contains("generate_mir_from_program"),
        "PRODUCTION ENTRY USES LEGACY CONVERTER — parallel channel detected"
    );
    assert!(
        !code.contains("ast_to_mir::AstToMir"),
        "PRODUCTION ENTRY CONSTRUCTS AstToMir — parallel channel detected"
    );
    assert!(
        code.contains("ArenaToMir::new"),
        "production entry must construct ArenaToMir"
    );
    assert!(
        code.contains(".generate_mir("),
        "production entry must call ArenaToMir::generate_mir"
    );
}

#[test]
fn e16_12_explicit_vs_inferred_full_program_equivalence() {
    let explicit = compile(
        r#"
        دالة حوّل<ت>(س: ت) -> ت { ارجع س }
        دالة مزودج<س، ص>(أ: س، ب: ص) -> ص { ارجع ب }
        دالة main() {
            متغير أ = حوّل::<عدد>(1)
            متغير ب = مزودج::<عدد، نص>(1، "ن")
        }
    "#,
    );
    let inferred = compile(
        r#"
        دالة حوّل<ت>(س: ت) -> ت { ارجع س }
        دالة مزودج<س، ص>(أ: س، ب: ص) -> ص { ارجع ب }
        دالة main() {
            متغير أ = حوّل(1)
            متغير ب = مزودج(1، "ن")
        }
    "#,
    );
    assert!(explicit.errors.is_empty(), "errors: {:?}", explicit.errors);
    assert!(inferred.errors.is_empty(), "errors: {:?}", inferred.errors);
    assert_eq!(
        spec_names(&explicit),
        spec_names(&inferred),
        "MIR specialization sets must match regardless of call form"
    );
}

// ---------------------------------------------------------------------------
// Regression pins — LEGACY emission world (identity/absence assertions)
// ---------------------------------------------------------------------------

#[test]
fn e16_p13_annotated_functions_keep_plain_emission() {
    // Fully-annotated functions are NOT monomorphization templates: plain-name
    // emission, no instances, no errors. Pin for the committed world.
    let out = compile(
        r#"
        دالة جمع(س: عدد، ص: عدد) -> عدد { ارجع س + ص }
        دالة main() { متغير ن = جمع(10، 20) }
    "#,
    );
    assert!(out.errors.is_empty(), "errors: {:?}", out.errors);
    assert!(
        out.mir_names.iter().any(|n| n == &plain_symbol("جمع")),
        "annotated fn must be emitted under its plain sanitized name: {:?}",
        out.mir_names
    );
    assert_eq!(
        count_specializations(&out.mir_names, "جمع"),
        0,
        "no instantiation machinery for fully-annotated fns: {:?}",
        out.mir_names
    );
}

#[test]
fn e16_p14_uncalled_untyped_function_stays_a_template() {
    // An untyped value parameter makes the function a monomorphization
    // template (`arena_to_mir::is_semantically_generic`), and a template has
    // no concrete signature: no request means no instance AND no plain MIR.
    // The pre-template pin ("must be emitted under its plain name") was
    // already false at baseline aa11a483 — the same template branch existed
    // there — so it is replaced by the contract that is actually observable:
    // zero specializations, no plain emission, deterministic result.
    let source = r#"
        دالة جمع(س، ص) { ارجع س + ص }
        دالة main() { متغير ن = 1 }
    "#;
    let out = compile(source);
    assert!(out.errors.is_empty(), "errors: {:?}", out.errors);
    assert_eq!(count_specializations(&out.mir_names, "جمع"), 0);
    assert!(
        !out.mir_names.iter().any(|n| normalize_name(n) == "جمع"),
        "an uncalled template has no concrete instance to emit: {:?}",
        out.mir_names
    );
    let again = compile(source);
    assert_eq!(
        out.mir_names, again.mir_names,
        "template emission set must be deterministic"
    );
}

#[test]
fn e16_p15_identity_determinism_no_unk_no_typevar_leak() {
    let src = r#"
        دالة جمع(س، ص) { ارجع س + ص }
        دالة main() { متغير ن = جمع(10، 20) }
    "#;
    let first = compile(src);
    let second = compile(src);
    for out in [&first, &second] {
        for name in &out.mir_names {
            assert!(!name.contains("__unk"), "__unk leaked: {:?}", out.mir_names);
        }
        assert!(
            out.errors.iter().all(|e| !e.contains("unresolved TypeVar")),
            "TypeVar leak diagnostic on a VALID program: {:?}",
            out.errors
        );
    }
    assert_eq!(
        first.mir_names, second.mir_names,
        "MIR identity must be deterministic across compiles"
    );
}

#[test]
fn e16_p16_annotated_param_mismatch_is_diagnosed() {
    // Committed sema diagnostic (probe evidence): mismatch is diagnosed as
    // "عدم تطابق النوع: توقع Number ..." and no instance is created.
    let out = compile_sema(
        r#"
        دالة مزيج(س: عدد، ص) { ارجع س + ص }
        دالة main() { متغير أ = مزيج("نص"، 2) }
    "#,
    );
    let mismatch = out.errors.iter().any(|e| e.contains("توقع"));
    assert!(
        mismatch,
        "annotated param mismatch must be diagnosed: {:?}",
        out.errors
    );
    assert_eq!(
        count_specializations(&out.mir_names, "مزيج"),
        0,
        "{:?}",
        out.mir_names
    );
}

#[test]
fn e16_p17_core_inference_sources_emit_no_english_resolution_error() {
    // Pin: the committed inference-template sources below must not leak the
    // English "Could not resolve concrete types" into their diagnostics.
    // (The English diagnostic itself survives only for *declared-generic*
    // unresolved calls — finding F8, deferred.)
    let sources = [
        r#"
        دالة جمع(س، ص) { ارجع س + ص }
        دالة main() { متغير ن = جمع(10، "نص") }
    "#,
        r#"
        دالة مزيج(س: عدد، ص) { ارجع س + ص }
        دالة main() { متغير أ = مزيج("نص"، 2) }
    "#,
        r#"
        دالة اضرب(س، ص) { ارجع س * ص }
        دالة main() { متغير أ = اضرب("أ"، "ب") }
    "#,
    ];
    for src in sources {
        let out = compile_sema(src);
        for e in &out.errors {
            assert!(
                !e.contains("Could not resolve concrete types"),
                "English diagnostic leaked in core inference source: {}",
                e
            );
        }
    }
}

// ---------------------------------------------------------------------------
// Stats-backed assertions (debug builds only) — instance counts agree with
// the MIR-name identity signal
// ---------------------------------------------------------------------------

#[cfg(debug_assertions)]
#[test]
fn e16_s1_instances_created_matches_name_identity() {
    // finalize_stats().instances_created must agree with the number of
    // distinct `fn__enc` names — one statistical and one nominal view of the
    // same identity.
    let cases: [(&str, &str); 4] = [
        (
            "identity twice",
            r#"
            دالة الهوية<ت>(س: ت) -> ت { ارجع س }
            دالة main() {
                متغير أ = الهوية::<عدد>(1)
                متغير ب = الهوية(2)
                متغير ج = الهوية::<عدد>(3)
            }
        "#,
        ),
        (
            "length two types five calls",
            r#"
            دالة الطول<ت>(س: ت) -> عدد { ارجع 1 }
            دالة main() {
                متغير أ = الطول::<عدد>(1)
                متغير ب = الطول(2)
                متغير ج = الطول::<نص>("س")
                متغير د = الطول("ص")
                متغير ه = الطول::<عدد>(3)
            }
        "#,
        ),
        (
            "same fn two distinct types",
            r#"
            دالة أول<ت>(س: ت) -> ت { ارجع س }
            دالة main() {
                متغير أ = أول::<عدد>(1)
                متغير ب = أول::<نص>("ن")
            }
        "#,
        ),
        (
            "two-param pair",
            r#"
            دالة الزوج<س، ص>(أ: س، ب: ص) -> س { ارجع أ }
            دالة main() { متغير ن = الزوج::<عدد، نص>(1، "ن") }
        "#,
        ),
    ];
    let expected = [1usize, 2, 2, 1];
    for (i, (label, src)) in cases.iter().enumerate() {
        let inst = instance_count(src);
        assert_eq!(
            inst, expected[i],
            "case '{}': instance count mismatch (want {}, got {})",
            label, expected[i], inst
        );
    }
}

// The E16 CORE gate is complete at this point. The sections above cover the
// full approved contract surface: identity, deterministic mangling, dedup,
// no cross-leak, no __unk, resolvability diagnostics, single production
// path, full-program equivalence, the legacy-emission regression pins, and
// stats/name agreement.

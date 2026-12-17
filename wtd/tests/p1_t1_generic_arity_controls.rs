//! P1/T1 — generic call arity / cranelift-free monomorphization controls.
//!
//! Every control measures the Legacy analyzer and the Arena analyzer
//! independently (no parity inferred from one combined result), and the Arena
//! side additionally runs ArenaToMir so "diagnosed" is not confused with
//! "still instantiated".
//!
//! Scope pinned here:
//!   * value-argument arity mismatch in BOTH directions (shortfall + overflow)
//!     on generic functions, diagnosed with E20005 in both routes;
//!   * a missing value argument must never infer a substitution and enqueue an
//!     instantiation (`foo(42)` on `foo<ت>(x: ت, y: ت)` used to print 42);
//!   * conflicting call-site bindings for one type parameter are rejected
//!     with no specialization (previously produced an unlowerable symbol);
//!   * explicit turbofish type-arity mismatch is a hard soundness failure;
//!   * valid monomorphization: dedup per concrete type, distinct instances for
//!     distinct types, explicit ≡ inferred identity, no `__unk` leak, and an
//!     uncalled template emits zero specializations.

use std::collections::BTreeMap;

use shahin::arena_to_mir::ArenaToMir;
use shahin::compiler_session::CompilerSession;
use shahin::convert::convert_program;
use shahin::diagnostic::{error_codes, ErrorCode};
use shahin::intern::{InternPool, SpanTable};
use shahin::lexer::Lexer;
use shahin::normalizer::normalize_program;
use shahin::parser::Parser;
use shahin::semantic::SemanticAnalyzer;
use shahin::semantic_arena::{InstantiationTarget, SemanticArena};
use shahin::source_manager::FileId;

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

struct Both {
    arena_ok: bool,
    legacy_ok: bool,
    arena_msgs: Vec<String>,
    arena_codes: Vec<Option<ErrorCode>>,
    legacy_msgs: Vec<String>,
    arena_soundness_failed: bool,
    legacy_soundness_failed: bool,
    arena_function_instantiations: usize,
    arena_iced: bool,
    arena_mir_names: Vec<String>,
    legacy_instances: BTreeMap<String, Vec<String>>,
}

impl Both {
    fn arena_e20005(&self) -> bool {
        self.arena_codes
            .iter()
            .any(|c| *c == Some(ErrorCode::type_error(5)))
    }

    fn arena_e20018(&self) -> bool {
        self.arena_codes
            .iter()
            .any(|c| *c == Some(error_codes::SEM_GENERIC_INFERENCE))
    }

    fn arena_has(&self, needle: &str) -> bool {
        self.arena_msgs.iter().any(|m| m.contains(needle))
    }

    fn legacy_has(&self, needle: &str) -> bool {
        self.legacy_msgs.iter().any(|m| m.contains(needle))
    }

    fn spec_count(&self, base: &str) -> usize {
        let prefix = format!("{}__", normalize_name(base));
        self.arena_mir_names
            .iter()
            .filter(|n| normalize_name(n).starts_with(&prefix))
            .count()
    }

    fn spec_names(&self, base: &str) -> Vec<String> {
        let prefix = format!("{}__", normalize_name(base));
        let mut v: Vec<String> = self
            .arena_mir_names
            .iter()
            .filter(|n| normalize_name(n).starts_with(&prefix))
            .map(|n| normalize_name(n))
            .collect();
        v.sort();
        v
    }

    fn unk_leak(&self) -> bool {
        self.arena_mir_names.iter().any(|n| n.contains("__unk"))
    }

    fn legacy_instances_of(&self, base: &str) -> Vec<String> {
        let key = normalize_name(base).to_lowercase();
        let mut out = Vec::new();
        for (name, types) in &self.legacy_instances {
            if normalize_name(name).to_lowercase() == key {
                out.extend(types.iter().cloned());
            }
        }
        out.sort();
        out
    }
}

fn run_both(src: &str) -> Both {
    let lexer = Lexer::new(src);
    let mut session = CompilerSession::default();
    let mut parser = Parser::new(lexer, &mut session, FileId::new());
    let program = parser.parse_program();
    assert!(
        parser.errors().is_empty(),
        "T1 control programs must parse cleanly, got {:?}",
        parser.errors()
    );
    let normalized = normalize_program(&program);

    // ── Legacy analyzer (independent) ────────────────────────────────────
    let mut legacy = SemanticAnalyzer::new();
    legacy.analyze(&normalized);
    let legacy_msgs = legacy.errors();
    let legacy_ok = legacy_msgs.is_empty();
    let legacy_soundness_failed = legacy.has_generic_soundness_errors();
    let mut legacy_instances: BTreeMap<String, Vec<String>> = BTreeMap::new();
    for (name, instances) in legacy.get_required_instantiations_snapshot() {
        let mut list: Vec<String> = instances
            .iter()
            .map(|types| {
                types
                    .iter()
                    .map(|t| t.to_string())
                    .collect::<Vec<_>>()
                    .join(",")
            })
            .collect();
        list.sort();
        legacy_instances.insert(name, list);
    }

    // ── Arena analyzer (independent) ─────────────────────────────────────
    let mut pool = InternPool::new();
    let mut spans = SpanTable::new();
    let (arena, root) = convert_program(&normalized, &mut pool, &mut spans);
    let mut sema = SemanticArena::new();
    sema.set_pool(pool);
    sema.analyze(&arena, root);

    let arena_msgs: Vec<String> = sema.diagnostics.iter().map(|d| d.message.clone()).collect();
    let arena_codes: Vec<Option<ErrorCode>> = sema.diagnostics.iter().map(|d| d.code).collect();
    let arena_ok = sema.valid && arena_msgs.is_empty();
    let arena_soundness_failed = sema.has_generic_soundness_errors();
    let arena_function_instantiations = sema
        .instantiation_requests
        .iter()
        .filter(|(target, _)| matches!(target, InstantiationTarget::Function(_)))
        .count();

    // ── ArenaToMir: does "rejected" really stop before an instance exists? ─
    let hook = std::panic::take_hook();
    std::panic::set_hook(Box::new(|_| {}));
    let mir_result = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| {
        let mut a2m = ArenaToMir::new(&sema);
        let (fns, _errs) = a2m.generate_mir(&arena, &sema, root);
        fns.iter()
            .filter_map(|f| f.name.clone())
            .collect::<Vec<String>>()
    }));
    std::panic::set_hook(hook);
    let (arena_mir_names, arena_iced) = match mir_result {
        Ok(names) => (names, false),
        Err(_) => (Vec::new(), true),
    };

    Both {
        arena_ok,
        legacy_ok,
        arena_msgs,
        arena_codes,
        legacy_msgs,
        arena_soundness_failed,
        legacy_soundness_failed,
        arena_function_instantiations,
        arena_iced,
        arena_mir_names,
        legacy_instances,
    }
}

// ─────────────────────────────────────────────────────────────────────────
// 1–2. Missing value argument on a generic function, per route
// ─────────────────────────────────────────────────────────────────────────

const FEW_ARGS: &str = "دالة foo<ت>(x: ت, y: ت) -> ت { ارجع x } \
دالة main() -> عدد { متغير ن = foo(42); ارجع 0 }";

#[test]
fn t1_arena_generic_missing_value_arg_is_e20005_no_instantiation() {
    let r = run_both(FEW_ARGS);
    assert!(!r.arena_ok, "Arena must reject foo(42): {:?}", r.arena_msgs);
    assert!(
        r.arena_e20005(),
        "Arena must carry E20005: codes={:?} msgs={:?}",
        r.arena_codes,
        r.arena_msgs
    );
    assert!(
        r.arena_has("تتوقع 2 معاملات، لكن تم تمرير 1"),
        "Arena arity message must match the Legacy fact: {:?}",
        r.arena_msgs
    );
    assert!(
        r.arena_soundness_failed,
        "generic soundness barrier must be set for value-arity shortfall"
    );
    assert_eq!(
        r.arena_function_instantiations, 0,
        "arity-rejected call must not enqueue an instantiation"
    );
    assert_eq!(
        r.spec_count("foo"),
        0,
        "arity-rejected call must not emit a specialization: {:?}",
        r.arena_mir_names
    );
    assert!(!r.arena_iced, "no ICE on arity mismatch");
    assert!(!r.unk_leak(), "__unk leaked: {:?}", r.arena_mir_names);
    assert!(shahin::check(FEW_ARGS).is_err());
}

#[test]
fn t1_legacy_generic_missing_value_arg_is_e20005() {
    let r = run_both(FEW_ARGS);
    assert!(!r.legacy_ok, "Legacy must reject foo(42)");
    assert!(
        r.legacy_has("الدالة 'foo' تتوقع 2 معاملات، لكن تم تمرير 1"),
        "Legacy arity diagnostic missing: {:?}",
        r.legacy_msgs
    );
    assert!(r.legacy_soundness_failed);
    assert!(
        r.legacy_instances_of("foo").is_empty(),
        "Legacy must not record an instantiation: {:?}",
        r.legacy_instances_of("foo")
    );
}

// ─────────────────────────────────────────────────────────────────────────
// 3. Zero-arg inference shortfall: E20005 + E20018 barrier, both routes
// ─────────────────────────────────────────────────────────────────────────

#[test]
fn t1_generic_zero_args_diagnosed_both_routes() {
    let src = "دالة foo<ت>(x: ت) -> ت { ارجع x } \
دالة main() -> عدد { متغير ن = foo(); ارجع 0 }";
    let r = run_both(src);
    assert!(!r.arena_ok, "Arena must reject foo()");
    assert!(
        r.arena_e20005() && r.arena_has("تتوقع 1 معاملات، لكن تم تمرير 0"),
        "Arena must report E20005 arity shortfall: {:?} {:?}",
        r.arena_codes,
        r.arena_msgs
    );
    assert!(
        r.arena_e20018(),
        "Arena must still report the A3 inference barrier: {:?}",
        r.arena_msgs
    );
    assert!(r.arena_soundness_failed);
    assert_eq!(r.arena_function_instantiations, 0);
    assert_eq!(r.spec_count("foo"), 0, "{:?}", r.arena_mir_names);
    assert!(!r.arena_iced);
    assert!(!r.unk_leak());

    assert!(!r.legacy_ok, "Legacy must reject foo()");
    assert!(
        r.legacy_has("الدالة 'foo' تتوقع 1 معاملات، لكن تم تمرير 0"),
        "Legacy arity diagnostic missing: {:?}",
        r.legacy_msgs
    );
    assert!(r.legacy_soundness_failed);
    assert!(r.legacy_instances_of("foo").is_empty());
    assert!(shahin::check(src).is_err());
}

// ─────────────────────────────────────────────────────────────────────────
// 4. Overflow still diagnosed and blocked (no regression on s06)
// ─────────────────────────────────────────────────────────────────────────

#[test]
fn t1_generic_overflow_value_args_is_e20005_no_instantiation() {
    let src = "دالة هوية<ت>(س: ت) -> ت { ارجع س } \
دالة main() -> عدد { متغير ن = هوية(1, 2); ارجع 0 }";
    let r = run_both(src);
    assert!(!r.arena_ok);
    assert!(
        r.arena_e20005() && r.arena_has("تتوقع 1 معاملات، لكن تم تمرير 2"),
        "Arena overflow diagnostic: {:?} {:?}",
        r.arena_codes,
        r.arena_msgs
    );
    assert!(r.arena_soundness_failed);
    assert_eq!(r.arena_function_instantiations, 0);
    assert_eq!(r.spec_count("هوية"), 0, "{:?}", r.arena_mir_names);
    assert!(!r.arena_iced);
    assert!(!r.unk_leak());

    assert!(!r.legacy_ok);
    assert!(
        r.legacy_has("تتوقع 1 معاملات، لكن تم تمرير 2"),
        "Legacy overflow diagnostic: {:?}",
        r.legacy_msgs
    );
    assert!(r.legacy_soundness_failed);
    assert!(r.legacy_instances_of("هوية").is_empty());
}

// ─────────────────────────────────────────────────────────────────────────
// 5. Exact arity: valid two-argument generic call in both routes
// ─────────────────────────────────────────────────────────────────────────

#[test]
fn t1_generic_valid_two_param_call_both_routes() {
    let src = "دالة foo<ت>(x: ت, y: ت) -> ت { ارجع x } \
دالة main() -> عدد { متغير ن = foo(42, 7); ارجع ن }";
    let r = run_both(src);
    assert!(
        r.arena_ok && r.legacy_ok,
        "valid call rejected: arena={:?} legacy={:?}",
        r.arena_msgs,
        r.legacy_msgs
    );
    assert!(!r.arena_soundness_failed && !r.legacy_soundness_failed);
    assert_eq!(r.arena_function_instantiations, 1);
    assert_eq!(r.spec_count("foo"), 1, "{:?}", r.arena_mir_names);
    assert!(!r.unk_leak());
    assert_eq!(
        r.legacy_instances_of("foo"),
        vec!["عدد".to_string()],
        "Legacy must record one concrete substitution"
    );
    assert!(shahin::check(src).is_ok());
}

// ─────────────────────────────────────────────────────────────────────────
// 6. Conflicting call-site bindings for the SAME type parameter
// ─────────────────────────────────────────────────────────────────────────

#[test]
fn t1_generic_conflicting_call_bindings_rejected_no_specialization() {
    let src = "دالة foo<ت>(x: ت, y: ت) -> ت { ارجع x } \
دالة main() -> عدد { متغير ن = foo(42, \"نص\"); ارجع 0 }";
    let r = run_both(src);
    assert!(
        !r.arena_ok,
        "Arena must reject foo(42, \"نص\") — one T cannot be عدد and نص"
    );
    assert!(
        r.arena_has("تعارض أنواع"),
        "Arena conflict diagnostic expected: {:?}",
        r.arena_msgs
    );
    assert!(r.arena_soundness_failed);
    assert_eq!(
        r.arena_function_instantiations, 0,
        "conflicting bindings must not enqueue an instantiation"
    );
    assert_eq!(r.spec_count("foo"), 0, "{:?}", r.arena_mir_names);
    assert!(!r.arena_iced);
    assert!(!r.unk_leak());

    assert!(!r.legacy_ok, "Legacy must reject conflicting bindings");
    assert!(
        r.legacy_has("تضارب") || r.legacy_has("يتوقع نوع"),
        "Legacy conflict diagnostic expected: {:?}",
        r.legacy_msgs
    );
    assert!(r.legacy_soundness_failed);
    assert!(r.legacy_instances_of("foo").is_empty());
    assert!(shahin::check(src).is_err());
}

// ─────────────────────────────────────────────────────────────────────────
// 7–8. Monomorphization facts: two types → two instances; same type → one
// ─────────────────────────────────────────────────────────────────────────

#[test]
fn t1_generic_monomorphization_two_concrete_types_distinct_instances() {
    let src = "دالة هوية<ت>(س: ت) -> ت { ارجع س } \
دالة main() -> عدد { \
  متغير أ = هوية(42); \
  متغير ب = هوية(\"نص\"); \
  ارجع 0 \
}";
    let r = run_both(src);
    assert!(
        r.arena_ok && r.legacy_ok,
        "valid two-type program rejected: arena={:?} legacy={:?}",
        r.arena_msgs,
        r.legacy_msgs
    );
    assert_eq!(r.arena_function_instantiations, 2);
    assert_eq!(
        r.spec_count("هوية"),
        2,
        "distinct concrete types must produce two instances: {:?}",
        r.arena_mir_names
    );
    let specs = r.spec_names("هوية");
    assert_ne!(specs[0], specs[1], "two instances must have distinct names");
    assert!(!r.unk_leak(), "__unk leaked: {:?}", r.arena_mir_names);

    let legacy = r.legacy_instances_of("هوية");
    assert_eq!(legacy.len(), 2, "legacy instances: {:?}", legacy);
    assert_ne!(legacy[0], legacy[1]);
    assert!(shahin::check(src).is_ok());
}

#[test]
fn t1_generic_monomorphization_dedups_repeated_same_type() {
    let src = "دالة هوية<ت>(س: ت) -> ت { ارجع س } \
دالة main() -> عدد { \
  متغير أ = هوية(1); \
  متغير ب = هوية(2); \
  متغير ج = هوية(3); \
  ارجع 0 \
}";
    let r = run_both(src);
    assert!(
        r.arena_ok && r.legacy_ok,
        "valid dedup program rejected: arena={:?} legacy={:?}",
        r.arena_msgs,
        r.legacy_msgs
    );
    assert_eq!(
        r.spec_count("هوية"),
        1,
        "three عدد calls must collapse to one instance: {:?}",
        r.arena_mir_names
    );
    assert!(!r.unk_leak());
    assert_eq!(
        r.legacy_instances_of("هوية"),
        vec!["عدد".to_string()],
        "Legacy required_instantiations must hold one substitution"
    );
    assert!(shahin::check(src).is_ok());
}

// ─────────────────────────────────────────────────────────────────────────
// 9. Explicit turbofish valid; explicit ≡ inferred identity
// ─────────────────────────────────────────────────────────────────────────

#[test]
fn t1_generic_explicit_and_inferred_share_one_identity() {
    let explicit_src = "دالة هوية<ت>(س: ت) -> ت { ارجع س } \
دالة main() -> عدد { متغير أ = هوية::<عدد>(42); اطبع(أ); ارجع 0 }";
    let inferred_src = "دالة هوية<ت>(س: ت) -> ت { ارجع س } \
دالة main() -> عدد { متغير أ = هوية(42); اطبع(أ); ارجع 0 }";
    let explicit = run_both(explicit_src);
    let inferred = run_both(inferred_src);
    assert!(
        explicit.arena_ok && explicit.legacy_ok,
        "explicit call rejected: arena={:?} legacy={:?}",
        explicit.arena_msgs,
        explicit.legacy_msgs
    );
    assert!(
        inferred.arena_ok && inferred.legacy_ok,
        "inferred call rejected: arena={:?} legacy={:?}",
        inferred.arena_msgs,
        inferred.legacy_msgs
    );
    assert_eq!(explicit.spec_count("هوية"), 1, "{:?}", explicit.arena_mir_names);
    assert_eq!(inferred.spec_count("هوية"), 1, "{:?}", inferred.arena_mir_names);
    assert_eq!(
        explicit.spec_names("هوية"),
        inferred.spec_names("هوية"),
        "explicit and inferred substitutions must share one mangled identity"
    );
    assert_eq!(
        explicit.legacy_instances_of("هوية"),
        vec!["عدد".to_string()]
    );
    assert_eq!(
        inferred.legacy_instances_of("هوية"),
        vec!["عدد".to_string()]
    );
    assert!(!explicit.unk_leak() && !inferred.unk_leak());
}

// ─────────────────────────────────────────────────────────────────────────
// 10–11. Turbofish arity: type-argument count and value-argument count
// ─────────────────────────────────────────────────────────────────────────

#[test]
fn t1_generic_turbofish_type_arity_mismatch_rejected_both() {
    let src = "دالة هوية<ت>(س: ت) -> ت { ارجع س } \
دالة main() -> عدد { متغير ن = هوية::<عدد, نص>(42); ارجع 0 }";
    let r = run_both(src);
    assert!(!r.arena_ok, "Arena must reject too many explicit type args");
    assert!(
        r.arena_has("لا يطابق عدد المعاملات النوعية الصريحة"),
        "Arena turbofish arity diagnostic: {:?}",
        r.arena_msgs
    );
    assert!(
        r.arena_soundness_failed,
        "explicit type-arity mismatch is a generic soundness failure"
    );
    assert_eq!(r.arena_function_instantiations, 0);
    assert_eq!(r.spec_count("هوية"), 0, "{:?}", r.arena_mir_names);
    assert!(!r.arena_iced);
    assert!(!r.unk_leak());

    assert!(!r.legacy_ok);
    assert!(
        r.legacy_has("لا يطابق عدد المعاملات النوعية الصريحة"),
        "Legacy turbofish arity diagnostic: {:?}",
        r.legacy_msgs
    );
    assert!(r.legacy_soundness_failed);
    assert!(r.legacy_instances_of("هوية").is_empty());
    assert!(shahin::check(src).is_err());
}

#[test]
fn t1_generic_explicit_value_arity_mismatch_rejected_both() {
    let src = "دالة foo<ت>(x: ت, y: ت) -> ت { ارجع x } \
دالة main() -> عدد { متغير ن = foo::<عدد>(42); ارجع 0 }";
    let r = run_both(src);
    assert!(!r.arena_ok);
    assert!(
        r.arena_e20005() && r.arena_has("تتوقع 2 معاملات، لكن تم تمرير 1"),
        "Arena explicit value arity diagnostic: {:?} {:?}",
        r.arena_codes,
        r.arena_msgs
    );
    assert!(r.arena_soundness_failed);
    assert_eq!(r.arena_function_instantiations, 0);
    assert_eq!(r.spec_count("foo"), 0, "{:?}", r.arena_mir_names);
    assert!(!r.arena_iced);
    assert!(!r.unk_leak());

    assert!(!r.legacy_ok);
    assert!(
        r.legacy_has("الدالة 'foo' تتوقع 2 معاملات، لكن تم تمرير 1"),
        "Legacy explicit value arity diagnostic: {:?}",
        r.legacy_msgs
    );
    assert!(r.legacy_soundness_failed);
    assert!(r.legacy_instances_of("foo").is_empty());
}

// ─────────────────────────────────────────────────────────────────────────
// 12. Partial inference across two type parameters with one value argument
// ─────────────────────────────────────────────────────────────────────────

#[test]
fn t1_generic_partial_inference_two_type_params_rejected_both() {
    let src = "دالة زوج<أ, ب>(م: أ, ن: ب) -> أ { ارجع م } \
دالة main() -> عدد { متغير ن = زوج(42); ارجع 0 }";
    let r = run_both(src);
    assert!(!r.arena_ok, "Arena must reject partial inference + arity shortfall");
    assert!(
        r.arena_e20005() && r.arena_has("تتوقع 2 معاملات، لكن تم تمرير 1"),
        "Arena must carry E20005: {:?} {:?}",
        r.arena_codes,
        r.arena_msgs
    );
    assert!(
        r.arena_e20018(),
        "Arena must also carry E20018 for the unresolved type param: {:?}",
        r.arena_msgs
    );
    assert!(r.arena_soundness_failed);
    assert_eq!(r.arena_function_instantiations, 0);
    assert_eq!(r.spec_count("زوج"), 0, "{:?}", r.arena_mir_names);
    assert!(!r.arena_iced);
    assert!(!r.unk_leak());

    assert!(!r.legacy_ok);
    assert!(
        r.legacy_has("الدالة 'زوج' تتوقع 2 معاملات، لكن تم تمرير 1"),
        "Legacy partial inference diagnostic: {:?}",
        r.legacy_msgs
    );
    assert!(r.legacy_soundness_failed);
    assert!(r.legacy_instances_of("زوج").is_empty());
    assert!(shahin::check(src).is_err());
}

// ─────────────────────────────────────────────────────────────────────────
// 13. Non-generic arity mismatch: same E20005 surface on both routes
// ─────────────────────────────────────────────────────────────────────────

#[test]
fn t1_nongeneric_wrong_arity_rejected_both() {
    let src = "دالة bar(x: عدد, y: عدد) -> عدد { ارجع x } \
دالة main() -> عدد { متغير ن = bar(1); ارجع 0 }";
    let r = run_both(src);
    assert!(!r.arena_ok, "Arena must reject bar(1)");
    assert!(
        r.arena_e20005() && r.arena_has("تتوقع 2 معاملات، لكن تم تمرير 1"),
        "Arena non-generic arity diagnostic: {:?} {:?}",
        r.arena_codes,
        r.arena_msgs
    );
    assert!(!r.arena_iced);
    assert!(!r.unk_leak());

    assert!(!r.legacy_ok, "Legacy must reject bar(1)");
    assert!(
        r.legacy_has("الدالة 'bar' تتوقع 2 معاملات، لكن تم تمرير 1"),
        "Legacy non-generic arity diagnostic: {:?}",
        r.legacy_msgs
    );
    assert!(shahin::check(src).is_err());
}

// ─────────────────────────────────────────────────────────────────────────
// 14. Inferred generic return type is the concrete substitution in callers
// ─────────────────────────────────────────────────────────────────────────

#[test]
fn t1_generic_call_return_type_is_concrete_for_callers() {
    let good = "دالة هوية<ت>(س: ت) -> ت { ارجع س } \
دالة main() -> عدد { متغير ن: عدد = هوية(42); ارجع ن }";
    let r = run_both(good);
    assert!(
        r.arena_ok && r.legacy_ok,
        "concrete return type must satisfy عدد annotation: arena={:?} legacy={:?}",
        r.arena_msgs,
        r.legacy_msgs
    );
    assert_eq!(r.spec_count("هوية"), 1, "{:?}", r.arena_mir_names);
    assert!(!r.unk_leak());
    assert!(shahin::check(good).is_ok());

    let bad = "دالة هوية<ت>(س: ت) -> ت { ارجع س } \
دالة main() -> عدد { متغير ن: نص = هوية(42); ارجع 0 }";
    let rb = run_both(bad);
    assert!(
        !rb.arena_ok && !rb.legacy_ok,
        "نص annotation on concrete عدد result must be rejected: arena={:?} legacy={:?}",
        rb.arena_msgs,
        rb.legacy_msgs
    );
    assert!(!rb.unk_leak());
}

// ─────────────────────────────────────────────────────────────────────────
// 15. Uncalled generic template produces zero specializations
// ─────────────────────────────────────────────────────────────────────────

#[test]
fn t1_generic_uncalled_template_emits_no_specialization() {
    let src = "دالة هوية<ت>(س: ت) -> ت { ارجع س } \
دالة main() -> عدد { ارجع 0 }";
    let r = run_both(src);
    assert!(
        r.arena_ok && r.legacy_ok,
        "template-only program rejected: arena={:?} legacy={:?}",
        r.arena_msgs,
        r.legacy_msgs
    );
    assert_eq!(r.arena_function_instantiations, 0);
    assert_eq!(r.spec_count("هوية"), 0, "{:?}", r.arena_mir_names);
    assert!(r.legacy_instances_of("هوية").is_empty());
    assert!(!r.unk_leak());
}

//! E1.7 — Type Inference Authority gates.
//!
//! The historical E0.3 failure:
//!   دالة جمع(س، ص) { ارجع س + ص }   →  Unresolved TypeVar → ICE
//! must now be:
//!   untyped params → InferenceVars → body constraints (α0 = α1)
//!   → per-call-site solve → concrete type → specialized MIR.
//!
//! No new solver: the semantic layer records the inference problem
//! (param vars + equality constraints + result var) and every solved call
//! flows through the SAME monomorphization chain as declared generics.

use shahin::arena_to_mir::ArenaToMir;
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
    cache_keys: Vec<String>,
}

fn compile(source: &str) -> Output {
    let lexer = Lexer::new(source);
    let mut session = shahin::compiler_session::CompilerSession::default();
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
    let cache_keys = a2m.instantiation_cache_keys();
    Output {
        mir_names,
        errors,
        cache_keys,
    }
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
/// every call-site symbol and the Legacy lowerer's emission.
fn plain_symbol(raw: &str) -> String {
    shahin::name_sanitizer::NameSanitizer::sanitize(&normalize_name(raw))
}

// ---------------------------------------------------------------------------
// THE gate
// ---------------------------------------------------------------------------

#[test]
fn e17_01_the_e03_program_compiles_to_specialized_mir() {
    // THE historical failing program. It must compile cleanly and emit an
    // ACTUAL specialization — not panic, not leak TypeVars.
    let out = compile(
        r#"
        دالة جمع(س، ص) { ارجع س + ص }
        دالة main() { متغير ن = جمع(10، 20) }
    "#,
    );
    assert!(
        out.errors.is_empty(),
        "the E0.3 target must compile without diagnostics (and never ICE): {:?}",
        out.errors
    );
    let specs: Vec<&String> = out
        .mir_names
        .iter()
        .filter(|n| normalize_name(n).starts_with("جمع__"))
        .collect();
    assert_eq!(
        specs.len(),
        1,
        "exactly one specialization expected: {:?}",
        out.mir_names
    );
    assert!(
        normalize_name(specs[0]).contains("__ad"),
        "solved type must be عدد (encoded __ad): {:?}",
        specs[0]
    );
}

#[test]
fn e17_02_inference_chain_reaches_monomorphization_cache() {
    // The solved call must flow through the SAME instance-cache authority as
    // declared generics — one path, no parallel channel.
    let out = compile(
        r#"
        دالة مضاعف(س، ص) { ارجع س * ص }
        دالة main() { متغير ن = مضاعف(3، 4) }
    "#,
    );
    assert!(out.errors.is_empty(), "errors: {:?}", out.errors);
    assert_eq!(
        out.cache_keys.len(),
        1,
        "one implicit instantiation in cache: {:?}",
        out.cache_keys
    );
    let key = &out.cache_keys[0];
    assert!(
        key.starts_with("مضاعف") && key.contains("Number"),
        "cache key must record the solved concrete types: {}",
        key
    );
}

// ---------------------------------------------------------------------------
// Polymorphism + constraints
// ---------------------------------------------------------------------------

#[test]
fn e17_03_polymorphic_calls_two_solutions() {
    // Same function, two call sites, two solutions → two instances.
    let out = compile(
        r#"
        دالة اقترن(أ، ب) { ارجع أ + ب }
        دالة main() {
            متغير ن = اقترن(1، 2)
            متغير ت = اقترن("س"، "ص")
        }
    "#,
    );
    assert!(out.errors.is_empty(), "errors: {:?}", out.errors);
    let ad = out
        .mir_names
        .iter()
        .any(|n| normalize_name(n).contains("اقترن__ad"));
    let ns = out
        .mir_names
        .iter()
        .any(|n| normalize_name(n).contains("اقترن__ns"));
    assert!(
        ad && ns,
        "عدد and نص solutions both required: {:?}",
        out.mir_names
    );
    assert_eq!(out.cache_keys.len(), 2, "{:?}", out.cache_keys);
}

#[test]
fn e17_04_conflicting_solution_is_diagnosed_never_specialized() {
    // جمع(10، "نص"): the body forces α0 = α1, but the args solve them to
    // different types. This is a user-facing type error — diagnosed in the
    // semantic phase, no instance emitted, no ICE.
    let out = compile(
        r#"
        دالة جمع(س، ص) { ارجع س + ص }
        دالة main() { متغير ن = جمع(10، "نص") }
    "#,
    );
    let conflict = out.errors.iter().any(|e| e.contains("تعارض"));
    assert!(
        conflict,
        "conflicting inference must produce the تعارض diagnostic: {:?}",
        out.errors
    );
    assert!(
        !out.cache_keys.iter().any(|k| k.starts_with("جمع")),
        "no instance may be created from a conflicting solution: {:?}",
        out.cache_keys
    );
}

#[test]
fn e17_05_solved_return_type_propagates() {
    // The call's result must be KNOWN to be عدد: assigning it to a نص
    // variable is a type error; assigning to عدد is clean.
    let good = compile(
        r#"
        دالة جمع(س، ص) { ارجع س + ص }
        دالة main() { متغير ن: عدد = جمع(10، 20) }
    "#,
    );
    assert!(
        good.errors.is_empty(),
        "عدd annotation must accept: {:?}",
        good.errors
    );

    let bad = compile(
        r#"
        دالة جمع(س، ص) { ارجع س + ص }
        دالة main() { متغير ن: نص = جمع(10، 20) }
    "#,
    );
    assert!(
        !bad.errors.is_empty(),
        "نص annotation must REJECT a solved-عدد result (return type was inferred)"
    );
}

// ---------------------------------------------------------------------------
// Identity & regression pins
// ---------------------------------------------------------------------------

#[test]
fn e17_06_single_param_identity_matches_declared_generic_shape() {
    // الهوية(س) inferred at عدد and الهوية<ت>(س) declared, called ::<عدد>
    // must land on the same mangled identity shape (__ad).
    let inferred = compile(
        r#"
        دالة الهوية(س) { ارجع س }
        دالة main() { متغير ن = الهوية(42) }
    "#,
    );
    let declared = compile(
        r#"
        دالة الهوية<ت>(س: ت) -> ت { ارجع س }
        دالة main() { متغير ن = الهوية::<عدد>(42) }
    "#,
    );
    assert!(inferred.errors.is_empty(), "{:?}", inferred.errors);
    assert!(declared.errors.is_empty(), "{:?}", declared.errors);
    let name_of = |o: &Output| -> String {
        o.mir_names
            .iter()
            .find(|n| normalize_name(n).starts_with("الهويه__"))
            .cloned()
            .unwrap_or_default()
    };
    assert!(
        !name_of(&inferred).is_empty(),
        "inferred form missing: {:?}",
        inferred.mir_names
    );
    assert_eq!(
        name_of(&inferred),
        name_of(&declared),
        "same solution must share identity across inferred/declared forms"
    );
}

#[test]
fn e17_07_same_fn_two_types_two_instances() {
    let out = compile(
        r#"
        دالة الهوية(س) { ارجع س }
        دالة main() {
            متغير أ = الهوية(1)
            متغير ب = الهوية("ن")
        }
    "#,
    );
    assert!(out.errors.is_empty(), "errors: {:?}", out.errors);
    assert_eq!(out.cache_keys.len(), 2, "{:?}", out.cache_keys);
    let ad = out
        .mir_names
        .iter()
        .any(|n| normalize_name(n).ends_with("__ad"));
    let ns = out
        .mir_names
        .iter()
        .any(|n| normalize_name(n).ends_with("__ns"));
    assert!(ad && ns, "{:?}", out.mir_names);
}

#[test]
fn e17_08_annotated_functions_keep_legacy_emission() {
    // Fully-annotated functions are NOT inference templates — plain emission
    // unchanged (regression pin for the pre-E1.7 world).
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
    assert!(
        out.cache_keys.is_empty(),
        "no instantiation machinery involved: {:?}",
        out.cache_keys
    );
}

#[test]
fn e17_09_uncalled_untyped_function_unchanged() {
    // No call ⇒ no request ⇒ legacy raw emission, no specializations.
    let out = compile(
        r#"
        دالة جمع(س، ص) { ارجع س + ص }
        دالة main() { متغير ن = 1 }
    "#,
    );
    assert!(out.errors.is_empty(), "errors: {:?}", out.errors);
    assert!(out.cache_keys.is_empty(), "{:?}", out.cache_keys);
}

#[test]
fn e17_10_no_typevar_leak_and_determinism() {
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
        "inference→monomorphization identity must be deterministic"
    );
    assert_eq!(first.cache_keys, second.cache_keys);
}

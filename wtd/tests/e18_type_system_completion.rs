//! E1.8 — Type System Completion gates.
//!
//! Short, bounded phase closing what E1.7 made visible:
//!   1. Recursion (self + mutual) terminates through the work-list fixpoint
//!      (cache dedup + dependency discovery) — no new algorithm.
//!   2. Trait-aware solution checking via the EXISTING authority
//!      (`type_implements_trait` / `check_standard_trait`), not a new solver.
//!   3. Mixed annotated/untyped signatures: positional alignment, annotated
//!      params participate, body-imposed unary bindings enforced.
//!   4. Diagnostics normalized to unified Arabic phrasing.

use shahin::arena_to_mir::ArenaToMir;
use shahin::convert::convert_program;
use shahin::intern::{InternPool, SpanTable};
use shahin::lexer::Lexer;
use shahin::normalizer::normalize_program;
use shahin::parser::Parser;
use shahin::semantic_arena::SemanticArena;
use shahin::source_manager::FileId;
use shahin::type_inference::trait_registry::build_std_trait_registry;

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
    // Production parity: main.rs always attaches the authoritative registry.
    let registry = build_std_trait_registry();
    a2m.set_authoritative_registry(&registry);
    let (fns, mut errors) = a2m.generate_mir(&arena, &sema, root);
    for d in &sema.diagnostics {
        errors.push(d.message.clone());
    }
    Output {
        mir_names: fns.iter().filter_map(|f| f.name.clone()).collect(),
        errors,
        cache_keys: a2m.instantiation_cache_keys(),
    }
}

fn norm(n: &str) -> String {
    n.chars()
        .map(|c| match c {
            'أ' | 'إ' | 'آ' => 'ا',
            'ة' => 'ه',
            'ى' => 'ي',
            other => other,
        })
        .collect()
}

// ---------------------------------------------------------------------------
// 1 — Recursion is the existing work-list fixpoint
// ---------------------------------------------------------------------------

#[test]
fn e18_01_self_recursion_terminates_and_specializes() {
    let out = compile(
        r#"
        دالة قوة(أس، ع) { إذا أس == 0 { ارجع 1 } ارجع ع * قوة(أس - 1، ع) }
        دالة main() { متغير أ = قوة(3، 2) }
    "#,
    );
    assert!(out.errors.is_empty(), "errors: {:?}", out.errors);
    let specs: Vec<&String> = out
        .mir_names
        .iter()
        .filter(|n| norm(n).starts_with("قوه__"))
        .collect();
    assert_eq!(
        specs.len(),
        1,
        "exactly one instance despite recursion: {:?}",
        out.mir_names
    );
    assert_eq!(out.cache_keys.len(), 1, "{:?}", out.cache_keys);
    // No spurious Void operator diagnostics on valid recursive programs.
    assert!(
        !out.errors.iter().any(|e| e.contains("Void")),
        "Void placeholder must not leak into operator validation: {:?}",
        out.errors
    );
}

#[test]
fn e18_02_mutual_recursion_terminates() {
    let out = compile(
        r#"
        دالة زوجي(ن) { إذا ن == 0 { ارجع صحيح } ارجع فردي(ن - 1) }
        دالة فردي(ن) { إذا ن == 0 { ارجع خطأ } ارجع زوجي(ن - 1) }
        دالة main() { متغير أ = زوجي(4) }
    "#,
    );
    assert!(out.errors.is_empty(), "errors: {:?}", out.errors);
    let zuji = out.mir_names.iter().any(|n| norm(n).starts_with("زوجي__"));
    let fardi = out.mir_names.iter().any(|n| norm(n).starts_with("فردي__"));
    assert!(
        zuji && fardi,
        "both mutually-recursive instances required: {:?}",
        out.mir_names
    );
    assert_eq!(out.cache_keys.len(), 2, "{:?}", out.cache_keys);
}

#[test]
fn e18_03_recursive_result_propagates_as_solved_type() {
    // The recursive function's result must be KNOWN عدد at the outer call:
    // an عدد annotation accepts; a نص annotation rejects.
    let good = compile(
        r#"
        دالة قوة(أس، ع) { إذا أس == 0 { ارجع 1 } ارجع ع * قوة(أس - 1، ع) }
        دالة main() { متغير أ: عدد = قوة(3، 2) }
    "#,
    );
    assert!(good.errors.is_empty(), "{:?}", good.errors);

    let bad = compile(
        r#"
        دالة قوة(أس، ع) { إذا أس == 0 { ارجع 1 } ارجع ع * قوة(أس - 1، ع) }
        دالة main() { متغير أ: نص = قوة(3، 2) }
    "#,
    );
    assert!(
        !bad.errors.is_empty(),
        "نص annotation must reject a solved-عدد result"
    );
}

// ---------------------------------------------------------------------------
// 3 — Mixed annotated/untyped signatures (positional correctness)
// ---------------------------------------------------------------------------

#[test]
fn e18_04_mixed_signature_solves_untyped_position() {
    let out = compile(
        r#"
        دالة مزيج(س: عدد، ص) { ارجع س + ص }
        دالة main() { متغير أ = مزيج(1، 2) }
    "#,
    );
    assert!(out.errors.is_empty(), "errors: {:?}", out.errors);
    assert_eq!(
        out.cache_keys,
        vec![format!("مزيج|0:Number")],
        "{:?}",
        out.cache_keys
    );
    assert!(
        out.mir_names.iter().any(|n| norm(n).contains("مزيج__ad")),
        "{:?}",
        out.mir_names
    );
}

#[test]
fn e18_05_body_binding_rejects_conflicting_call() {
    // The body `س + ص` with س annotated عدد forces αص = عدد. Calling with
    // نص violates the binding — diagnosed, never specialized.
    let out = compile(
        r#"
        دالة مزيج(س: عدد، ص) { ارجع س + ص }
        دالة main() { متغير أ = مزيج(1، "نص") }
    "#,
    );
    let rejected = out
        .errors
        .iter()
        .any(|e| e.contains("تعارض") && e.contains("مزيج"));
    assert!(
        rejected,
        "binding violation must be diagnosed: {:?}",
        out.errors
    );
    assert!(
        !out.cache_keys.iter().any(|k| k.starts_with("مزيج")),
        "no instance from a binding-violating call: {:?}",
        out.cache_keys
    );
}

#[test]
fn e18_06_annotated_param_mismatch_is_diagnosed() {
    let out = compile(
        r#"
        دالة مزيج(س: عدد، ص) { ارجع س + ص }
        دالة main() { متغير أ = مزيج("نص"، 2) }
    "#,
    );
    let mismatch = out.errors.iter().any(|e| e.contains("نوع وسيط غير مطابق"));
    assert!(
        mismatch,
        "annotated param mismatch must be diagnosed: {:?}",
        out.errors
    );
    assert!(out.cache_keys.is_empty(), "{:?}", out.cache_keys);
}

// ---------------------------------------------------------------------------
// 2 — Trait-aware solutions through the EXISTING impl authority
// ---------------------------------------------------------------------------

#[test]
fn e18_07_trait_obligation_satisfied_for_numerics() {
    let out = compile(
        r#"
        دالة اضرب(س، ص) { ارجع س * ص }
        دالة main() { متغير أ = اضرب(6، 7) }
    "#,
    );
    assert!(
        out.errors.is_empty(),
        "عدد implements قابل_للجمع: {:?}",
        out.errors
    );
    assert!(
        out.mir_names.iter().any(|n| norm(n).starts_with("اضرب__")),
        "{:?}",
        out.mir_names
    );
}

#[test]
fn e18_08_trait_obligation_violated_is_diagnosed_never_specialized() {
    // نص does not implement قابل_للجمع and * has no concat exemption.
    let out = compile(
        r#"
        دالة اضرب(س، ص) { ارجع س * ص }
        دالة main() { متغير أ = اضرب("أ"، "ب") }
    "#,
    );
    let trait_err = out
        .errors
        .iter()
        .any(|e| e.contains("[E20001]") && e.contains("قابل_للجمع"));
    assert!(
        trait_err,
        "E20001 trait diagnostic required: {:?}",
        out.errors
    );
    assert!(
        !out.cache_keys.iter().any(|k| k.starts_with("اضرب")),
        "violating solution must never be instantiated: {:?}",
        out.cache_keys
    );
    // Exactly ONE copy of the message (drain + call-site funnels agree).
    let copies = out.errors.iter().filter(|e| e.contains("[E20001]")).count();
    assert_eq!(
        copies, 1,
        "diagnostics must be deduplicated: {:?}",
        out.errors
    );
}

#[test]
fn e18_09_concat_exemption_preserves_str_addition() {
    // "+" over نص remains legal (concat) — the obligation is exempt for
    // Str solutions of + only.
    let out = compile(
        r#"
        دالة اقترن(أ، ب) { ارجع أ + ب }
        دالة main() { متغير ت = اقترن("س"، "ص") }
    "#,
    );
    assert!(out.errors.is_empty(), "{:?}", out.errors);
    assert!(
        out.mir_names.iter().any(|n| norm(n).contains("اقترن__ns")),
        "{:?}",
        out.mir_names
    );
}

// ---------------------------------------------------------------------------
// 4 — Diagnostics normalization
// ---------------------------------------------------------------------------

#[test]
fn e18_10_diagnostics_are_arabic_normalized() {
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
        let out = compile(src);
        for e in &out.errors {
            assert!(
                !e.contains("Could not resolve concrete types"),
                "English diagnostic leaked (must be unified Arabic): {}",
                e
            );
        }
    }
}

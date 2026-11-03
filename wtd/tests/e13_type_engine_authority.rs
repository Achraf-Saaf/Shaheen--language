//! # E1.3 — Type Engine Authority (Incremental Promotion) — migrated onto committed API
//!
//! Migration contract (fixed decisions, 2026-08-31):
//!   - `compare_facts(...)` is the ONLY comparison authority (committed `pipeline_bridge`).
//!   - `DiffClassification` is the official taxonomy; the draft taxonomy
//!     (`classify_fact` / `classify_all` / `FactClassification` / `ClassificationReport`)
//!     is NOT re-created.
//!   - The five draft labels below are TEST-SIDE bucket names derived from a committed
//!     `ComparisonReport`, never a compiler type.
//!       MATCH               — same commitment; key/value equal after test-side normalization
//!       LEGACY_ONLY         — old has fact, new does not (committed: Unsupported)
//!       ENGINE_ONLY         — new has fact, old does not (committed: Unclassified;
//!                             test-side: engine more precise, non-blocking)
//!       SEMANTIC_EQUIVALENT — same meaning, different surface (TypeVar vs alpha), non-blocking
//!       REAL_DIVERGENCE     — real disagreement (blocks promotion)
//!   - `promotion_safe` is TEST-SIDE POLICY ONLY: true iff REAL_DIVERGENCE count == 0.
//!     No `promotion_safe()` is added to `ComparisonReport`.
//!   - Test-side normalization `collapse_vars` treats `Var(GenericParam(n))` and
//!     `Var(InferenceVar(n))` as surface aliases of `alpha{n}` (TypeVar(0) == alpha0).
//!     `Var(LifetimeVar(n))` is NEVER collapsed (E1.2 kind separation preserved).
//!     `normalize_type_str` stays test-side too; it is re-exported by the committed crate.
//!   - DEFERRED (documented, not coded): every PILOT harness test. The dual-engine pilot
//!     (`src/type_inference/type_resolution_pilot.rs` = `run_pilot_from_source`) is
//!     untracked and unwired; no committed definition exists. These tests re-open with the
//!     committed pilot harness.
//!   - The draft `BridgeType` round-trip test is dropped here: that API never existed in
//!     committed history. Concrete TypeTerm/ShahinType round-trip is already covered by the
//!     committed E12 contract (tests/e12_lossless_type_bridge.rs).

use shahin::type_inference::pipeline_bridge::{compare_facts, CanonicalFact, ComparisonReport};
use shahin::type_inference::TypeTerm;
use shahin::type_inference::TypeVarKind;

// ═══════════════════════════════════════════════════════════════════════
// 0. Test-side policy: buckets + promotion_safe (no compiler involvement)
// ═══════════════════════════════════════════════════════════════════════

#[derive(Debug, PartialEq)]
struct Buckets {
    match_count: usize,
    legacy_only_count: usize,
    engine_only_count: usize,
    semantic_equivalent_count: usize,
    real_divergence_count: usize,
}

impl Buckets {
    fn total(&self) -> usize {
        self.match_count
            + self.legacy_only_count
            + self.engine_only_count
            + self.semantic_equivalent_count
            + self.real_divergence_count
    }

    /// TEST-SIDE promotion policy: safe exactly when there is no REAL_DIVERGENCE.
    fn promotion_safe(&self) -> bool {
        self.real_divergence_count == 0
    }
}

/// Test-side alpha-collapse: rewrites the committed canonical surface
/// (pinned by e13_normalize_type_str_canonical_surface_is_pinned) into alpha form.
fn collapse_vars(s: &str) -> String {
    let mut out = String::new();
    let mut rest: &str = s;
    while !rest.is_empty() {
        let hit = find_var_surface(rest);
        match hit {
            None => {
                out.push_str(rest);
                break;
            }
            Some((start, end, digit_count)) => {
                out.push_str(&rest[..start]);
                // digits sit just before the two closing parens: [end-2-digit_count .. end-2)
                let digits = &rest[end - 2 - digit_count..end - 2];
                out.push_str(&format!("alpha{}", digits));
                rest = &rest[end..];
            }
        }
    }
    out
}

/// Locates the next `Var(GenericParam(N)....)` / `Var(InferenceVar(N)....)` surface token.
/// Returns (start_idx, abs_end_after_two_closing_parens, digit_count). Indices are
/// absolute positions into `s`. LifetimeVar is skipped.
fn find_var_surface(s: &str) -> Option<(usize, usize, usize)> {
    const KINDS: [&str; 2] = ["GenericParam", "InferenceVar"];
    let bytes = s.as_bytes();
    let mut best: Option<(usize, usize, usize)> = None;
    for kind in KINDS {
        let needle = format!("Var({}(", kind);
        let Some(start) = s.find(&needle) else {
            continue;
        };
        let digits_begin = start + needle.len();
        let mut i = digits_begin;
        while i < bytes.len() && bytes[i].is_ascii_digit() {
            i += 1;
        }
        if i == digits_begin {
            continue;
        }
        if i >= bytes.len() || bytes[i] != b')' {
            continue;
        }
        // consume both closing parens: "Var(GenericParam(N))" -> "alphaN"
        if i + 1 >= bytes.len() || bytes[i + 1] != b')' {
            continue;
        }
        let end = i + 2;
        let cand = (start, end, i - digits_begin);
        if best.map_or(true, |b| cand.0 < b.0) {
            best = Some(cand);
        }
    }
    best
}

fn vars(name: &str, ty: &str) -> CanonicalFact {
    CanonicalFact::VariableType {
        name: name.to_string(),
        type_str: ty.to_string(),
    }
}

/// Derived test-side buckets from the committed authoritative report.
fn bucket(old: &[CanonicalFact], new: &[CanonicalFact]) -> Buckets {
    let report = compare_facts(old, new);
    let mut b = Buckets {
        match_count: report.same_count,
        legacy_only_count: 0,
        engine_only_count: 0,
        semantic_equivalent_count: 0,
        real_divergence_count: 0,
    };
    for d in &report.diffs {
        if d.new_value == "MISSING" {
            b.legacy_only_count += 1;
        } else if d.old_value == "MISSING" {
            b.engine_only_count += 1;
        } else if collapse_vars(&d.old_value) == collapse_vars(&d.new_value) {
            b.semantic_equivalent_count += 1;
        } else {
            b.real_divergence_count += 1;
        }
    }
    b
}

// ═══════════════════════════════════════════════════════════════════════
// 1. Per-fact classification against committed reference strings
// ═══════════════════════════════════════════════════════════════════════

#[test]
fn e13_normalize_type_str_canonical_surface_is_pinned() {
    use shahin::type_inference::pipeline_bridge::normalize_type_str;
    assert_eq!(
        normalize_type_str(&TypeTerm::Var(TypeVarKind::GenericParam(0))),
        "Var(GenericParam(0))"
    );
    assert_eq!(
        normalize_type_str(&TypeTerm::Var(TypeVarKind::InferenceVar(0))),
        "Var(InferenceVar(0))"
    );
    assert_eq!(
        normalize_type_str(&TypeTerm::Var(TypeVarKind::LifetimeVar(0))),
        "Var(LifetimeVar(0))"
    );
}

#[test]
fn e13_classify_identical_is_match() {
    let old = [vars("x", "Number")];
    let b = bucket(&old, &old);
    assert_eq!(b.match_count, 1);
    assert_eq!(b.total(), 1);
    assert!(b.promotion_safe());
}

#[test]
fn e13_classify_different_is_real_divergence() {
    let old = [vars("x", "Number")];
    let new = [vars("x", "Str")];
    let b = bucket(&old, &new);
    assert_eq!(
        b.real_divergence_count, 1,
        "Number vs Str must block promotion"
    );
    assert!(!b.promotion_safe());
}

#[test]
fn e13_classify_engine_missing_is_legacy_only() {
    let old = [vars("x", "Number")];
    let new = [];
    let b = bucket(&old, &new);
    assert_eq!(b.legacy_only_count, 1);
    assert_eq!(b.real_divergence_count, 0);
    assert!(b.promotion_safe());
}

#[test]
fn e13_classify_legacy_missing_is_engine_only() {
    let old = [];
    let new = [vars("x", "Number")];
    let b = bucket(&old, &new);
    assert_eq!(
        b.engine_only_count, 1,
        "new-only facts are engine more precise"
    );
    assert_eq!(b.real_divergence_count, 0);
    assert!(b.promotion_safe());
}

#[test]
fn e13_classify_typevar_vs_alpha_is_semantic_equivalent() {
    let old = [vars("x", "Var(GenericParam(0))")];
    let new = [vars("x", "alpha0")];
    let b = bucket(&old, &new);
    assert_eq!(
        b.semantic_equivalent_count, 1,
        "TypeVar(0) and alpha0 are the same meaning"
    );
    assert!(b.promotion_safe());
}

#[test]
fn e13_classify_alpha_vs_typevar_is_semantic_equivalent() {
    let old = [vars("x", "alpha0")];
    let new = [vars("x", "Var(GenericParam(0))")];
    let b = bucket(&old, &new);
    assert_eq!(b.semantic_equivalent_count, 1);
    assert!(b.promotion_safe());
}

#[test]
fn e13_classify_typevar_vs_inferencevar_is_semantic_equivalent() {
    let old = [vars("x", "Var(GenericParam(0))")];
    let new = [vars("x", "Var(InferenceVar(0))")];
    let b = bucket(&old, &new);
    assert_eq!(
        b.semantic_equivalent_count, 1,
        "TypeVar and InferenceVar are surface aliases"
    );
    assert!(b.promotion_safe());
}

#[test]
fn e13_lifetime_var_kind_separation_preserved_in_normalization() {
    let old = [vars("x", "Var(LifetimeVar(0))")];
    let new = [vars("x", "Var(GenericParam(0))")];
    let b = bucket(&old, &new);
    assert_eq!(
        b.real_divergence_count, 1,
        "LifetimeVar is a different kind and must never collapse to alpha (E1.2)"
    );
    assert!(!b.promotion_safe());
}

// ═══════════════════════════════════════════════════════════════════════
// 2. Whole-set classification (multi-fact report)
// ═══════════════════════════════════════════════════════════════════════

#[test]
fn e13_all_matching() {
    let old = [
        vars("x", "Number"),
        CanonicalFact::FunctionSignature {
            name: "foo".into(),
            param_types: vec!["Number".into()],
            return_type: "Unknown".into(),
        },
    ];
    let b = bucket(&old, &old);
    assert_eq!(b.match_count, 2);
    assert_eq!(b.real_divergence_count, 0);
    assert!(b.promotion_safe());
}

#[test]
fn e13_all_divergent() {
    let old = [vars("x", "Number"), vars("y", "Boolean")];
    let new = [vars("x", "Number"), vars("y", "Str")];
    let b = bucket(&old, &new);
    assert_eq!(b.match_count, 1);
    assert_eq!(b.real_divergence_count, 1);
    assert!(!b.promotion_safe());
}

// ═══════════════════════════════════════════════════════════════════════
// 3. Exhaustiveness + determinism of the committed report
// ═══════════════════════════════════════════════════════════════════════

#[test]
fn e13_bucket_counts_are_exhaustive() {
    let old = [
        vars("matched", "Number"),
        vars("legacy_only", "Number"),
        vars("semeq", "Var(GenericParam(0))"),
        vars("diverged", "Number"),
    ];
    let new = [
        vars("matched", "Number"),
        vars("engine_only", "Number"),
        vars("semeq", "alpha0"),
        vars("diverged", "Str"),
    ];
    let report = compare_facts(&old, &new);
    let b = bucket(&old, &new);

    assert_eq!(b.match_count, 1);
    assert_eq!(b.legacy_only_count, 1);
    assert_eq!(b.engine_only_count, 1);
    assert_eq!(b.semantic_equivalent_count, 1);
    assert_eq!(b.real_divergence_count, 1);
    assert_eq!(
        b.total(),
        report.same_count + report.diff_count,
        "bucket sum must equal every committed classification (same + diffs)"
    );
    assert!(!b.promotion_safe());
}

#[test]
fn e13_comparison_is_deterministic() {
    let old = [vars("x", "Var(GenericParam(0))"), vars("y", "Number")];
    let new = [vars("x", "alpha0"), vars("y", "Str")];
    let r1 = bucket(&old, &new);
    let r2 = bucket(&old, &new);
    assert_eq!(r1, r2, "bucket counts must be deterministic");
}

// ═══════════════════════════════════════════════════════════════════════
// 4. E1.1 + E1.2 contracts still green (as in E12/E11 committed gates)
// ═══════════════════════════════════════════════════════════════════════

#[test]
fn e13_e11_inv_e1_2_typevar_kind_separation() {
    let gp = TypeVarKind::GenericParam(0);
    let iv = TypeVarKind::InferenceVar(0);
    let lv = TypeVarKind::LifetimeVar(0);
    assert_ne!(gp, iv);
    assert_ne!(gp, lv);
    assert_ne!(iv, lv);
}

#[test]
fn e13_clean_program_passes() {
    assert!(shahin::check("دالة foo() { }").is_ok());
}

// ═══════════════════════════════════════════════════════════════════════
// 5. DEFERRED (documented only — no code)
// ═══════════════════════════════════════════════════════════════════════
//
// All PILOT harness tests from the draft are DEFERRED:
//   - run_pilot_from_source lives in src/type_inference/type_resolution_pilot.rs,
//     which is untracked and NOT wired into the committed module tree. No committed
//     definition exists to migrate onto. They re-open with the committed pilot harness.
//   - The draft BridgeType round-trip test is covered by committed E12
//     (tests/e12_lossless_type_bridge.rs, commit 2fb13c5); BridgeType never existed
//     in committed history and is not re-created here.

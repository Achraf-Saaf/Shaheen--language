//! # E1.4 — Generic Surface Contract — migrated onto committed API
//!
//! Migration contract (fixed decisions, 2026-08-31):
//!   Authorized committed authority only:
//!     GenericSignature / GenericContext / instantiate_type /
//!     build_substitution_from_args / ConstraintGenerator / shahin::check /
//!     TypeVarKind / TypeId.
//!   FORBIDDEN (never existed in committed history, NOT re-created):
//!     BridgeType, typeterm_to_bridge, bridge_to_typeterm, and any alternative
//!     GenericSignature/API invented to satisfy the draft.
//!   DEFERRED (documented, no code): every PILOT harness test
//!     (type_resolution_pilot is untracked/unwired) and every BRIDGE round-trip test
//!     (concrete round-trip is already covered by committed E12, commit 2fb13c5).
//!
//! Proven chain (required for closure):
//!   GenericSignature -> GenericContext -> build_substitution_from_args
//!   -> instantiate_type -> nested / compound types
//! Identity rule: GenericParam != InferenceVar != LifetimeVar at every step.
//! Instantiation is KIND-SELECTIVE: substitution replaces ONLY GenericParam and
//! never conflates kinds into false equivalence. Source smoke (shahin::check) is
//! asserted Ok for generic declarations (verified against committed parser).

use std::collections::HashMap;

use shahin::symbol_identity::{SymbolId, TypeId};
use shahin::type_inference::pipeline_bridge::{compare_facts, normalize_type_str, CanonicalFact};
use shahin::type_inference::{
    instantiate_type, CompoundType, ConstraintGenerator, GenericContext, GenericSignature,
    PrimitiveType, TypeTerm, TypeVarKind,
};

fn var_id(k: &TypeVarKind) -> usize {
    match k {
        TypeVarKind::InferenceVar(id)
        | TypeVarKind::GenericParam(id)
        | TypeVarKind::LifetimeVar(id) => *id,
    }
}

fn subst_single(id: usize, ty: TypeTerm) -> HashMap<usize, TypeTerm> {
    let mut m = HashMap::new();
    m.insert(id, ty);
    m
}

// ═══════════════════════════════════════════════════════════════════════
// 1. Source-level smoke: committed parser accepts generic surface
// ═══════════════════════════════════════════════════════════════════════

#[test]
fn e14_identity_function_full_pipeline_runs() {
    let result = shahin::check("دالة الهوية<ت>(س: ت) -> ت { ارجع س }");
    assert!(
        result.is_ok(),
        "identity function must compile without errors"
    );
}

#[test]
fn e14_generic_struct_pipeline_runs() {
    let result = shahin::check("هيكل زوج<أ, ب> { أول: أ ثاني: ب }");
    assert!(result.is_ok(), "generic struct must compile without errors");
}

#[test]
fn e14_swap_function_pipeline_runs() {
    let result = shahin::check("دالة تبادل<أ, ب>(س: أ، ص: ب) -> ب { ارجع ص }");
    assert!(
        result.is_ok(),
        "two-parameter generic function must compile"
    );
}

#[test]
fn e14_clean_program_still_passes() {
    assert!(shahin::check("دالة foo() { }").is_ok());
}

// ═══════════════════════════════════════════════════════════════════════
// 2. TypeVarKind separation — identity never conflated
// ═══════════════════════════════════════════════════════════════════════

#[test]
fn e14_three_var_kinds_are_distinct() {
    let gp = TypeTerm::Var(TypeVarKind::GenericParam(0));
    let iv = TypeTerm::Var(TypeVarKind::InferenceVar(0));
    let lv = TypeTerm::Var(TypeVarKind::LifetimeVar(0));

    assert_ne!(gp, iv, "GenericParam(0) != InferenceVar(0)");
    assert_ne!(gp, lv, "GenericParam(0) != LifetimeVar(0)");
    assert_ne!(iv, lv, "InferenceVar(0) != LifetimeVar(0)");
}

#[test]
fn e14_canonical_surfaces_stay_distinct() {
    let gp = normalize_type_str(&TypeTerm::Var(TypeVarKind::GenericParam(7)));
    let iv = normalize_type_str(&TypeTerm::Var(TypeVarKind::InferenceVar(7)));
    let lv = normalize_type_str(&TypeTerm::Var(TypeVarKind::LifetimeVar(7)));

    assert_ne!(gp, iv, "same numeric id, different kind: distinct surfaces");
    assert_ne!(gp, lv, "GenericParam and LifetimeVar must never collapse");
    assert_ne!(iv, lv, "InferenceVar and LifetimeVar must never collapse");
}

#[test]
fn e14_substitution_is_kind_selective() {
    // Replaces the draft BridgeType discrimination test: substitution must
    // touch ONLY GenericParam — never InferenceVar/LifetimeVar with the same id.
    let subst = subst_single(0, TypeTerm::Primitive(PrimitiveType::Number));

    let gp = instantiate_type(&TypeTerm::Var(TypeVarKind::GenericParam(0)), &subst);
    let iv = instantiate_type(&TypeTerm::Var(TypeVarKind::InferenceVar(0)), &subst);
    let lv = instantiate_type(&TypeTerm::Var(TypeVarKind::LifetimeVar(0)), &subst);

    assert_eq!(gp, TypeTerm::Primitive(PrimitiveType::Number));
    assert_eq!(
        iv,
        TypeTerm::Var(TypeVarKind::InferenceVar(0)),
        "InferenceVar(0) must NOT be substituted — no false equivalence"
    );
    assert_eq!(
        lv,
        TypeTerm::Var(TypeVarKind::LifetimeVar(0)),
        "LifetimeVar(0) must NOT be substituted — no false equivalence"
    );
}

// ═══════════════════════════════════════════════════════════════════════
// 3. GenericSignature registration
// ═══════════════════════════════════════════════════════════════════════

#[test]
fn e14_signature_registration_two_params_distinct() {
    let mut sig = GenericSignature::new();
    sig.add_param("أ".to_string(), TypeVarKind::GenericParam(0), vec![]);
    sig.add_param("ب".to_string(), TypeVarKind::GenericParam(1), vec![]);

    assert_eq!(sig.param_count(), 2);
    assert_ne!(
        sig.find_param("أ").unwrap().var,
        sig.find_param("ب").unwrap().var,
        "two declared params must have distinct GenericParam ids"
    );
}

#[test]
fn e14_param_identity_shared_across_surface() {
    // Same GenericParam id in parameter and return position = one identity.
    let fn_ty = TypeTerm::Compound(CompoundType::Function {
        params: vec![TypeTerm::Var(TypeVarKind::GenericParam(5))],
        ret: Box::new(TypeTerm::Var(TypeVarKind::GenericParam(5))),
    });
    if let TypeTerm::Compound(CompoundType::Function { params, ret }) = &fn_ty {
        assert_eq!(
            params[0], **ret,
            "param ت and return ت are the SAME GenericParam id"
        );
    }
}

// ═══════════════════════════════════════════════════════════════════════
// 4. GenericContext: pass-through, explicit args, arity
// ═══════════════════════════════════════════════════════════════════════

#[test]
fn e14_struct_field_references_param_passthrough() {
    let field_type = TypeTerm::Var(TypeVarKind::GenericParam(3));

    let mut sig = GenericSignature::new();
    sig.add_param("أ".to_string(), TypeVarKind::GenericParam(3), vec![]);

    let ctx = GenericContext::new(sig);
    let concrete = ctx
        .instantiate(&field_type)
        .expect("instantiate must succeed");
    // No explicit args set -> param passes through unresolved (template state)
    assert_eq!(concrete, field_type);
}

#[test]
fn e14_turbofish_substitution_via_context() {
    let mut sig = GenericSignature::new();
    sig.add_param("ت".to_string(), TypeVarKind::GenericParam(5), vec![]);
    let ctx = GenericContext::new(sig);

    let fn_template = TypeTerm::Compound(CompoundType::Function {
        params: vec![TypeTerm::Var(TypeVarKind::GenericParam(5))],
        ret: Box::new(TypeTerm::Var(TypeVarKind::GenericParam(5))),
    });

    let subst = ctx
        .build_substitution_from_args(&[TypeTerm::Primitive(PrimitiveType::Number)])
        .expect("arity 1 vs 1 must succeed");
    let result = instantiate_type(&fn_template, &subst);

    match &result {
        TypeTerm::Compound(CompoundType::Function { params, ret }) => {
            assert_eq!(
                params[0],
                TypeTerm::Primitive(PrimitiveType::Number),
                "param must be Number after turbofish instantiation"
            );
            assert_eq!(
                **ret,
                TypeTerm::Primitive(PrimitiveType::Number),
                "return must be Number after turbofish instantiation"
            );
        }
        other => panic!("expected Function type, got {:?}", other),
    }
}

#[test]
fn e14_wrong_arity_rejected_by_context() {
    let mut sig = GenericSignature::new();
    sig.add_param("ت".to_string(), TypeVarKind::GenericParam(0), vec![]);
    sig.add_param("ص".to_string(), TypeVarKind::GenericParam(1), vec![]);
    let ctx = GenericContext::new(sig);

    let err = ctx.build_substitution_from_args(&[TypeTerm::Primitive(PrimitiveType::Number)]);
    assert!(err.is_err(), "wrong arity must produce an error");
}

// ═══════════════════════════════════════════════════════════════════════
// 5. instantiate_type: direct substitution
// ═══════════════════════════════════════════════════════════════════════

#[test]
fn e14_instantiation_replaces_generic_param() {
    let subst = subst_single(0, TypeTerm::Primitive(PrimitiveType::Number));

    let template = TypeTerm::Var(TypeVarKind::GenericParam(0));
    let concrete = instantiate_type(&template, &subst);

    assert_eq!(
        concrete,
        TypeTerm::Primitive(PrimitiveType::Number),
        "GenericParam(0) must become Number after substitution"
    );
}

#[test]
fn e14_instantiation_preserves_unrelated_params() {
    let subst = subst_single(0, TypeTerm::Primitive(PrimitiveType::Number));

    let template = TypeTerm::Var(TypeVarKind::GenericParam(1));
    let concrete = instantiate_type(&template, &subst);

    assert_eq!(
        concrete,
        TypeTerm::Var(TypeVarKind::GenericParam(1)),
        "GenericParam(1) untouched when only 0 is substituted"
    );
}

#[test]
fn e14_identity_fn_type_instantiated() {
    // The exact shape of الهوية<ت>'s type: Function<GP0> -> GP0, then concrete.
    let fn_type = TypeTerm::Compound(CompoundType::Function {
        params: vec![TypeTerm::Var(TypeVarKind::GenericParam(0))],
        ret: Box::new(TypeTerm::Var(TypeVarKind::GenericParam(0))),
    });

    let concrete = instantiate_type(
        &fn_type,
        &subst_single(0, TypeTerm::Primitive(PrimitiveType::Number)),
    );
    match &concrete {
        TypeTerm::Compound(CompoundType::Function { params, ret }) => {
            assert_eq!(params[0], TypeTerm::Primitive(PrimitiveType::Number));
            assert_eq!(**ret, TypeTerm::Primitive(PrimitiveType::Number));
        }
        other => panic!("expected Function type, got {:?}", other),
    }
}

// ═══════════════════════════════════════════════════════════════════════
// 6. Nested / compound instantiation (Director-required step)
// ═══════════════════════════════════════════════════════════════════════

#[test]
fn e14_nested_compound_instantiation_mixed_kinds() {
    // قائمة<Function<GP0, IV1> -> LV2> — GP at depth replaced; IV/LV preserved.
    let nested = TypeTerm::Compound(CompoundType::Named {
        name: "قائمة".to_string(),
        args: vec![TypeTerm::Compound(CompoundType::Function {
            params: vec![
                TypeTerm::Var(TypeVarKind::GenericParam(0)),
                TypeTerm::Var(TypeVarKind::InferenceVar(1)),
            ],
            ret: Box::new(TypeTerm::Var(TypeVarKind::LifetimeVar(2))),
        })],
    });

    let concrete = instantiate_type(
        &nested,
        &subst_single(0, TypeTerm::Primitive(PrimitiveType::Number)),
    );

    assert_eq!(
        concrete,
        TypeTerm::Compound(CompoundType::Named {
            name: "قائمة".to_string(),
            args: vec![TypeTerm::Compound(CompoundType::Function {
                params: vec![
                    TypeTerm::Primitive(PrimitiveType::Number),
                    TypeTerm::Var(TypeVarKind::InferenceVar(1)),
                ],
                ret: Box::new(TypeTerm::Var(TypeVarKind::LifetimeVar(2))),
            })],
        }),
        "nested GenericParam replaced at depth; InferenceVar/LifetimeVar untouched"
    );
}

#[test]
fn e14_named_struct_instantiation_recurses_into_fields() {
    let struct_ty = TypeTerm::Compound(CompoundType::NamedStruct {
        name: "زوج".to_string(),
        fields: vec![
            (
                "أول".to_string(),
                TypeTerm::Var(TypeVarKind::GenericParam(0)),
            ),
            (
                "ثاني".to_string(),
                TypeTerm::Var(TypeVarKind::GenericParam(1)),
            ),
        ],
    });

    let mut subst = HashMap::new();
    subst.insert(0usize, TypeTerm::Primitive(PrimitiveType::Number));
    subst.insert(1usize, TypeTerm::Primitive(PrimitiveType::Str));
    let concrete = instantiate_type(&struct_ty, &subst);

    assert_eq!(
        concrete,
        TypeTerm::Compound(CompoundType::NamedStruct {
            name: "زوج".to_string(),
            fields: vec![
                (
                    "أول".to_string(),
                    TypeTerm::Primitive(PrimitiveType::Number)
                ),
                ("ثاني".to_string(), TypeTerm::Primitive(PrimitiveType::Str)),
            ],
        })
    );
}

#[test]
fn e14_array_reference_optional_compound_instantiation() {
    let base = subst_single(0, TypeTerm::Primitive(PrimitiveType::Number));

    let array = TypeTerm::Compound(CompoundType::Array {
        element: Box::new(TypeTerm::Var(TypeVarKind::GenericParam(0))),
        len: Some(4),
    });
    assert_eq!(
        instantiate_type(&array, &base),
        TypeTerm::Compound(CompoundType::Array {
            element: Box::new(TypeTerm::Primitive(PrimitiveType::Number)),
            len: Some(4),
        })
    );

    let reference = TypeTerm::Compound(CompoundType::Reference {
        inner: Box::new(TypeTerm::Var(TypeVarKind::GenericParam(0))),
        mutable: true,
    });
    assert_eq!(
        instantiate_type(&reference, &base),
        TypeTerm::Compound(CompoundType::Reference {
            inner: Box::new(TypeTerm::Primitive(PrimitiveType::Number)),
            mutable: true,
        })
    );

    let optional = TypeTerm::Compound(CompoundType::Optional(Box::new(TypeTerm::Var(
        TypeVarKind::GenericParam(1),
    ))));
    let s = subst_single(1, TypeTerm::Primitive(PrimitiveType::Str));
    assert_eq!(
        instantiate_type(&optional, &s),
        TypeTerm::Compound(CompoundType::Optional(Box::new(TypeTerm::Primitive(
            PrimitiveType::Str
        ))))
    );
}

// ═══════════════════════════════════════════════════════════════════════
// 7. Full chain: GenericSignature -> GenericContext -> substitution -> nested
// ═══════════════════════════════════════════════════════════════════════

#[test]
fn e14_contract_chain_full_path() {
    let mut sig = GenericSignature::new();
    sig.add_param("أ".to_string(), TypeVarKind::GenericParam(0), vec![]);
    sig.add_param("ب".to_string(), TypeVarKind::GenericParam(1), vec![]);

    let ctx = GenericContext::new(sig);
    let subst = ctx
        .build_substitution_from_args(&[
            TypeTerm::Primitive(PrimitiveType::Number),
            TypeTerm::Primitive(PrimitiveType::Str),
        ])
        .expect("2 params vs 2 args must succeed");

    let template = TypeTerm::Compound(CompoundType::Named {
        name: "زوج".to_string(),
        args: vec![
            TypeTerm::Var(TypeVarKind::GenericParam(0)),
            TypeTerm::Var(TypeVarKind::GenericParam(1)),
        ],
    });
    let concrete = instantiate_type(&template, &subst);

    assert_eq!(
        concrete,
        TypeTerm::Compound(CompoundType::Named {
            name: "زوج".to_string(),
            args: vec![
                TypeTerm::Primitive(PrimitiveType::Number),
                TypeTerm::Primitive(PrimitiveType::Str),
            ],
        })
    );
}

// ═══════════════════════════════════════════════════════════════════════
// 8. ConstraintGenerator allocates kinds from one committed counter
// ═══════════════════════════════════════════════════════════════════════

#[test]
fn e14_constraint_gen_allocates_generic_param_kind() {
    let mut gen = ConstraintGenerator::new();
    let before = gen.next_type_var_id();
    let var = gen.fresh_generic_param();
    let after = gen.next_type_var_id();

    assert!(
        matches!(var, TypeVarKind::GenericParam(_)),
        "fresh_generic_param must yield GenericParam kind, got: {:?}",
        var
    );
    assert_eq!(
        var_id(&var),
        before,
        "allocated id must be the pre-increment value"
    );
    assert!(after > before, "allocation must consume an id");
}

#[test]
fn e14_constraint_gen_allocates_inference_var_kind() {
    let mut gen = ConstraintGenerator::new();
    let var = gen.fresh_type_var();

    assert!(
        matches!(var, TypeVarKind::InferenceVar(_)),
        "fresh_type_var must yield InferenceVar kind, got: {:?}",
        var
    );
}

#[test]
fn e14_generic_and_inference_vars_draw_distinct_ids() {
    let mut gen = ConstraintGenerator::new();

    let g1 = gen.fresh_generic_param(); // GenericParam(0)
    let i1 = gen.fresh_type_var(); // InferenceVar(1)
    let g2 = gen.fresh_generic_param(); // GenericParam(2)

    assert_ne!(
        var_id(&g1),
        var_id(&i1),
        "generic and inference ids must differ"
    );
    assert_ne!(var_id(&g1), var_id(&g2), "two generics must differ");
    assert_ne!(
        var_id(&i1),
        var_id(&g2),
        "inference vs second generic must differ"
    );
}

// ═══════════════════════════════════════════════════════════════════════
// 9. E1.1 + E1.3 invariants still green
// ═══════════════════════════════════════════════════════════════════════

#[test]
fn e14_e11_type_id_from_symbol_id_is_canonical() {
    let sid = SymbolId(42);
    let tid = TypeId::from_symbol_id(sid);
    assert_eq!(tid, TypeId::from_symbol_id(SymbolId(42)));
}

#[test]
fn e14_e13_classification_unit_green() {
    // Rebound to committed DiffClassification machinery: identical facts count
    // as the same commitment (test-side Match), with zero diffs.
    let old = vec![CanonicalFact::VariableType {
        name: "k".to_string(),
        type_str: "A".to_string(),
    }];
    let report = compare_facts(&old, &old);
    assert_eq!(report.same_count, 1);
    assert!(
        report.diffs.is_empty(),
        "identical commitment must not diverge"
    );
}

// ═══════════════════════════════════════════════════════════════════════
// 10. DEFERRED (documented only — no code)
// ═══════════════════════════════════════════════════════════════════════
//
// PILOT harness tests (identity function produces FunctionSignature fact,
// swap records two params, engine classifies generic code) are DEFERRED:
// they depend on run_pilot_from_source in src/type_inference/type_resolution_pilot.rs,
// which is untracked and unwired. They re-open with the committed pilot harness.
//
// BRIDGE round-trip tests (identity fn type, nested mixed-kinds, named struct
// with generic fields, E12 lossless on simple term) are DROPPED here:
// BridgeType never existed in committed history. The concrete TypeTerm/ShahinType
// round-trip is covered by committed E12 (tests/e12_lossless_type_bridge.rs).

//! # E1.2 — Committed Type Boundary (Concrete Round-Trip) — API Reconciliation
//!
//! INV-E1-3 (updated): the committed TypeTerm ↔ ShahinType boundary is:
//!   `shahin_type_to_term()` + `term_to_shahin_type()`
//! (type_inference root). It is **LOSSLESS for CONCRETE types** — i.e. every
//! type that carries no unresolved TypeVar survives the round-trip with its
//! identity intact (this is the real committed boundary the compiler uses).
//!
//! The draft `BridgeType / typeterm_to_bridge / bridge_to_typeterm /
//! bridge_to_shahin_type / shahin_type_to_bridge` path does NOT exist in the
//! committed API and is deliberately NOT reconstructed here. E3 golden rule:
//! a draft or old API must not be promoted to architectural fact merely
//! because a test depends on it.
//!
//! Var-domain behavior is a DOCUMENTED LIMITATION of the committed boundary:
//! - `GenericParam(id)` and `InferenceVar(id)` both surface as
//!   `ShahinType::TypeVar(id)` — the kind is lost at the boundary
//!   (TypeTerm itself keeps the GenericParam/InferenceVar/LifetimeVar split;
//!   e11 proves that at the TypeTerm layer).
//! - `LifetimeVar(id)` surfaces as `ShahinType::Unknown`.
//! - Non-literal array-length expressions are dropped by `shahin_type_to_term`
//!   (literal integer lengths ARE preserved).
//! - `EnumVariantInfo` field names and discriminants are not carried through
//!   `CompoundType::NamedEnum`.
//! These are known limitations of the committed API — asserted as negative
//! tests below, NOT "fixed" inside E12.

use shahin::const_eval::{ConstExpr, ConstValue};
use shahin::semantic::{EnumVariantInfo, ShahinType};
use shahin::type_inference::{
    shahin_type_to_term, term_to_shahin_type, CompoundType, PrimitiveType, TypeTerm, TypeVarKind,
};

/// Concrete round-trip, ShahinType side: X → term → X must be identity.
fn concrete_roundtrip(x: &ShahinType) -> bool {
    let term = shahin_type_to_term(x);
    term_to_shahin_type(&term) == *x
}

/// Concrete round-trip, TypeTerm side: T → shahin → T must be identity.
fn term_roundtrip(t: &TypeTerm) -> bool {
    shahin_type_to_term(&term_to_shahin_type(t)) == *t
}

/// Assert both directions of the concrete boundary for a ShahinType.
fn assert_concrete(x: ShahinType) {
    let term = shahin_type_to_term(&x);
    assert!(
        concrete_roundtrip(&x),
        "{:?} must survive concrete round-trip",
        x
    );
    assert!(
        term_roundtrip(&term),
        "{:?} term must survive reverse round-trip",
        term
    );
}

// ═══════════════════════════════════════════════════════════════════════
// 1. Primitive Concrete Round-Trip (both directions)
// ═══════════════════════════════════════════════════════════════════════

#[test]
fn e12_primitive_concrete_roundtrip() {
    let prims = vec![
        ShahinType::Number,
        ShahinType::Float,
        ShahinType::Int32,
        ShahinType::Int64,
        ShahinType::Float32,
        ShahinType::Float64,
        ShahinType::Boolean,
        ShahinType::Char,
        ShahinType::Byte,
        ShahinType::Str,
        ShahinType::Void,
    ];
    for p in prims {
        assert_concrete(p);
    }
}

#[test]
fn e12_primitive_terms_are_positioned() {
    // The TypeTerm side of a primitive must be TypeTerm::Primitive.
    let t = shahin_type_to_term(&ShahinType::Number);
    assert_eq!(t, TypeTerm::Primitive(PrimitiveType::Number));
}

#[test]
fn e12_unknown_concrete_roundtrip() {
    assert_concrete(ShahinType::Unknown);
    assert_eq!(term_to_shahin_type(&TypeTerm::Unknown), ShahinType::Unknown);
}

// ═══════════════════════════════════════════════════════════════════════
// 2. Compound Concrete Round-Trip (both directions)
// ═══════════════════════════════════════════════════════════════════════

#[test]
fn e12_function_concrete_roundtrip() {
    let f = ShahinType::Function(
        vec![ShahinType::Number, ShahinType::Str],
        Box::new(ShahinType::Void),
    );
    assert_concrete(f);
    let t = shahin_type_to_term(&ShahinType::Function(
        vec![ShahinType::Number],
        Box::new(ShahinType::Number),
    ));
    assert!(matches!(
        t,
        TypeTerm::Compound(CompoundType::Function { .. })
    ));
}

#[test]
fn e12_future_concrete_roundtrip() {
    assert_concrete(ShahinType::Future(Box::new(ShahinType::Number)));
}

#[test]
fn e12_array_without_len_concrete_roundtrip() {
    assert_concrete(ShahinType::Array(Box::new(ShahinType::Number), None));
}

#[test]
fn e12_array_literal_len_concrete_roundtrip() {
    // Literal integer lengths ARE preserved by the committed boundary.
    let arr = ShahinType::Array(
        Box::new(ShahinType::Number),
        Some(ConstExpr::Literal(ConstValue::Int(5))),
    );
    assert_concrete(arr);
}

#[test]
fn e12_pointer_concrete_roundtrip() {
    assert_concrete(ShahinType::Pointer(Box::new(ShahinType::Str)));
}

#[test]
fn e12_ref_frozen_and_mutable_concrete_roundtrip() {
    assert_concrete(ShahinType::Ref(Box::new(ShahinType::Number), false));
    assert_concrete(ShahinType::Ref(Box::new(ShahinType::Number), true));
}

#[test]
fn e12_optional_concrete_roundtrip() {
    assert_concrete(ShahinType::Optional(Box::new(ShahinType::Str)));
}

#[test]
fn e12_struct_concrete_roundtrip() {
    let s = ShahinType::Struct(
        "زوج".to_string(),
        vec![
            ("أول".to_string(), ShahinType::Number),
            ("ثاني".to_string(), ShahinType::Str),
        ],
    );
    assert_concrete(s);
}

#[test]
fn e12_generic_concrete_roundtrip() {
    let g = ShahinType::Generic("قائمة".to_string(), vec![ShahinType::Number]);
    assert_concrete(g);
}

#[test]
fn e12_enum_fieldless_concrete_roundtrip() {
    // Field-less enum variants with discriminant 0 round-trip exactly.
    let e = ShahinType::Enum(
        "لون".to_string(),
        vec![
            EnumVariantInfo {
                name: "أحمر".to_string(),
                fields: vec![],
                discriminant: 0,
            },
            EnumVariantInfo {
                name: "أزرق".to_string(),
                fields: vec![],
                discriminant: 0,
            },
        ],
    );
    assert_concrete(e);
}

#[test]
fn e12_enum_variant_concrete_roundtrip() {
    assert_concrete(ShahinType::EnumVariant(
        "لون".to_string(),
        "أحمر".to_string(),
    ));
}

#[test]
fn e12_trait_object_concrete_roundtrip() {
    assert_concrete(ShahinType::TraitObject("قابل_للتسلية".to_string()));
}

#[test]
fn e12_region_concrete_roundtrip() {
    assert_concrete(ShahinType::Region(Box::new(ShahinType::Number)));
}

#[test]
fn e12_marker_send_sync_concrete_roundtrip() {
    assert_concrete(ShahinType::Send);
    assert_concrete(ShahinType::Sync);
}

// ═══════════════════════════════════════════════════════════════════════
// 3. Documented Var-Domain Limitations (negative tests — KNOWN LIMITATIONS)
// ═══════════════════════════════════════════════════════════════════════

#[test]
fn e12_var_kind_is_documented_lossy_at_boundary() {
    // GenericParam(42) and InferenceVar(42) both surface as TypeVar(42):
    // the kind is a committed-boundary limitation, NOT a hidden failure.
    let gp = term_to_shahin_type(&TypeTerm::Var(TypeVarKind::GenericParam(42)));
    let iv = term_to_shahin_type(&TypeTerm::Var(TypeVarKind::InferenceVar(42)));
    assert_eq!(gp, ShahinType::TypeVar(42));
    assert_eq!(iv, ShahinType::TypeVar(42));
    assert_eq!(
        gp, iv,
        "GenericParam/InferenceVar kinds collapse at the boundary — KNOWN LIMITATION"
    );
}

#[test]
fn e12_inference_var_surfaces_id_not_kind() {
    // The numeric id survives; only the kind is lost.
    let t = term_to_shahin_type(&TypeTerm::Var(TypeVarKind::InferenceVar(7)));
    assert_eq!(t, ShahinType::TypeVar(7));
}

#[test]
fn e12_lifetime_var_maps_to_unknown() {
    let lv = term_to_shahin_type(&TypeTerm::Var(TypeVarKind::LifetimeVar(0)));
    assert_eq!(
        lv,
        ShahinType::Unknown,
        "LifetimeVar → Unknown — KNOWN LIMITATION"
    );
}

#[test]
fn e12_array_symbolic_len_is_documented_lossy() {
    // Symbolic (name-based) lengths are dropped by shahin_type_to_term.
    let arr = ShahinType::Array(
        Box::new(ShahinType::Number),
        Some(ConstExpr::Name("N".to_string())),
    );
    let term = shahin_type_to_term(&arr);
    assert_eq!(
        term_to_shahin_type(&term),
        ShahinType::Array(Box::new(ShahinType::Number), None),
        "symbolic length is dropped — KNOWN LIMITATION"
    );
}

#[test]
fn e12_enum_field_names_and_discriminants_documented_lossy() {
    // CompoundType::NamedEnum does not carry field names or discriminants.
    let e = ShahinType::Enum(
        "قطة".to_string(),
        vec![EnumVariantInfo {
            name: "قطة_المنزل".to_string(),
            fields: vec![(Some("الاسم".to_string()), ShahinType::Str)],
            discriminant: 7,
        }],
    );
    let term = shahin_type_to_term(&e);
    let back = term_to_shahin_type(&term);
    match back {
        ShahinType::Enum(name, variants) => {
            assert_eq!(name, "قطة");
            assert_eq!(variants.len(), 1);
            assert_eq!(variants[0].name, "قطة_المنزل", "variant name survives");
            assert_eq!(
                variants[0].fields,
                vec![(None, ShahinType::Str)],
                "field NAME and discriminant are dropped — KNOWN LIMITATION"
            );
        }
        other => panic!("expected Enum, got: {:?}", other),
    }
}

// ═══════════════════════════════════════════════════════════════════════
// 4. E1.1 / E1.2 Committed Invariants Still Green
// ═══════════════════════════════════════════════════════════════════════

#[test]
fn e12_e11_inv_e1_2_typevar_kind_separation() {
    // E1.1 INV-E1-2: at the TypeTerm layer the three kinds are distinct.
    let gp = TypeVarKind::GenericParam(0);
    let iv = TypeVarKind::InferenceVar(0);
    let lv = TypeVarKind::LifetimeVar(0);
    assert_ne!(gp, iv);
    assert_ne!(gp, lv);
    assert_ne!(iv, lv);
}

#[test]
fn e12_e11_inv_e1_1_canonical_typeid_exists() {
    // E1.1 INV-E1-1: symbol_identity::TypeId is canonical.
    let sid = shahin::symbol_identity::SymbolId(42);
    let tid = shahin::symbol_identity::TypeId::from_symbol_id(sid);
    assert_eq!(
        tid,
        shahin::symbol_identity::TypeId::from_symbol_id(shahin::symbol_identity::SymbolId(42))
    );
}

#[test]
fn e12_clean_program_passes() {
    assert!(shahin::check("دالة foo() { }").is_ok());
}

#[test]
fn e12_type_mismatch_still_caught() {
    assert!(shahin::check("دالة foo() { متغير س: عدد = \"نص\"; }").is_err());
}

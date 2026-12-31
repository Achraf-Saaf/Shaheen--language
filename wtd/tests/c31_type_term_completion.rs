use shahin::const_eval::{ConstExpr, ConstValue};
/// C3.1 — TypeTerm Completion
///
/// Proves all ShahinType variants have proper TypeTerm representation,
/// no semantic collapse, and full roundtrip fidelity.
///
/// Gates:
///   C3.1-G0   No semantic collapse (Struct ≠ Enum ≠ Generic)
///   C3.1-G1   Future
///   C3.1-G2   EnumVariant
///   C3.1-G3   Send / Sync
///   C3.1-G4   Region
///   C3.1-G5   NamedStruct (Struct roundtrip)
///   C3.1-G6   NamedEnum (Enum roundtrip)
///   C3.1-G7   Array length preservation
///   C3.1-G8   GenericParam identity
///   C3.1-G9   Nested substitution
///   C3.1-G10  Unification (all new types)
///   C3.1-G11  Determinism
///   C3.1-G12  Zero Unknown for known types
///   C3.1-G13  Regression (C3.0 + C2.6 pass)
use shahin::semantic::ShahinType;
use shahin::type_inference::constraint_generator::shahin_type_to_term;
use shahin::type_inference::constraint_solver::{ConstraintSolver, Solution};
use shahin::type_inference::error::{ConstraintOrigin, TypeConstraint};
use shahin::type_inference::pipeline_bridge::term_to_shahin_type;
use shahin::type_inference::{CompoundType, PrimitiveType, TypeTerm, TypeVarKind};
use std::collections::HashMap;

fn empty_solution() -> Solution {
    Solution {
        substitutions: HashMap::new(),
        success: true,
    }
}

// ═══════════════════════════════════════════════════════════════════════
// C3.1-G0: No Semantic Collapse
// ═══════════════════════════════════════════════════════════════════════

#[test]
fn g31_g0_struct_ne_enum() {
    let s = ShahinType::Struct("نقطة".into(), vec![("س".into(), ShahinType::Number)]);
    let e = ShahinType::Enum("نقطة".into(), vec![]);
    assert_ne!(
        shahin_type_to_term(&s),
        shahin_type_to_term(&e),
        "Struct and Enum with same name MUST produce different TypeTerms"
    );
}

#[test]
fn g31_g0_struct_ne_generic() {
    let s = ShahinType::Struct("قائمة".into(), vec![]);
    let g = ShahinType::Generic("قائمة".into(), vec![ShahinType::Number]);
    assert_ne!(
        shahin_type_to_term(&s),
        shahin_type_to_term(&g),
        "Struct and Generic MUST produce different TypeTerms"
    );
}

#[test]
fn g31_g0_enum_ne_generic() {
    let e = ShahinType::Enum("قائمة".into(), vec![]);
    let g = ShahinType::Generic("قائمة".into(), vec![ShahinType::Number]);
    assert_ne!(
        shahin_type_to_term(&e),
        shahin_type_to_term(&g),
        "Enum and Generic MUST produce different TypeTerms"
    );
}

// ═══════════════════════════════════════════════════════════════════════
// C3.1-G1: Future
// ═══════════════════════════════════════════════════════════════════════

#[test]
fn g31_g1_future_basic() {
    let ft = shahin_type_to_term(&ShahinType::Future(Box::new(ShahinType::Number)));
    match &ft {
        TypeTerm::Compound(CompoundType::Future(inner)) => {
            assert_eq!(**inner, TypeTerm::Primitive(PrimitiveType::Number));
        }
        other => panic!("Expected Future, got {:?}", other),
    }
}

#[test]
fn g31_g1_future_roundtrip() {
    let original = ShahinType::Future(Box::new(ShahinType::Str));
    let back = term_to_shahin_type(&shahin_type_to_term(&original));
    assert_eq!(back, ShahinType::Future(Box::new(ShahinType::Str)));
}

#[test]
fn g31_g1_future_nested() {
    let original = ShahinType::Future(Box::new(ShahinType::Optional(Box::new(ShahinType::Number))));
    let back = term_to_shahin_type(&shahin_type_to_term(&original));
    assert_eq!(back, original);
}

// ═══════════════════════════════════════════════════════════════════════
// C3.1-G2: EnumVariant
// ═══════════════════════════════════════════════════════════════════════

#[test]
fn g31_g2_enum_variant_basic() {
    let ev = shahin_type_to_term(&ShahinType::EnumVariant("شكل".into(), "دائرة".into()));
    match &ev {
        TypeTerm::Compound(CompoundType::EnumVariant {
            enum_name,
            variant_name,
        }) => {
            assert_eq!(enum_name, "شكل");
            assert_eq!(variant_name, "دائرة");
        }
        other => panic!("Expected EnumVariant, got {:?}", other),
    }
}

#[test]
fn g31_g2_enum_variant_roundtrip() {
    let original = ShahinType::EnumVariant("شكل".into(), "مستطيل".into());
    let back = term_to_shahin_type(&shahin_type_to_term(&original));
    assert_eq!(back, original);
}

#[test]
fn g31_g2_enum_variant_distinct() {
    let a = shahin_type_to_term(&ShahinType::EnumVariant("شكل".into(), "دائرة".into()));
    let b = shahin_type_to_term(&ShahinType::EnumVariant("شكل".into(), "مستطيل".into()));
    assert_ne!(a, b, "Different variants of same enum must be different");
}

// ═══════════════════════════════════════════════════════════════════════
// C3.1-G3: Send / Sync
// ═══════════════════════════════════════════════════════════════════════

#[test]
fn g31_g3_send() {
    let result = shahin_type_to_term(&ShahinType::Send);
    assert_eq!(result, TypeTerm::Marker("Send".into()));
}

#[test]
fn g31_g3_sync() {
    let result = shahin_type_to_term(&ShahinType::Sync);
    assert_eq!(result, TypeTerm::Marker("Sync".into()));
}

#[test]
fn g31_g3_send_roundtrip() {
    let back = term_to_shahin_type(&shahin_type_to_term(&ShahinType::Send));
    assert_eq!(back, ShahinType::Send);
}

#[test]
fn g31_g3_sync_roundtrip() {
    let back = term_to_shahin_type(&shahin_type_to_term(&ShahinType::Sync));
    assert_eq!(back, ShahinType::Sync);
}

#[test]
fn g31_g3_send_ne_sync() {
    assert_ne!(
        shahin_type_to_term(&ShahinType::Send),
        shahin_type_to_term(&ShahinType::Sync),
        "Send and Sync must be different TypeTerms"
    );
}

// ═══════════════════════════════════════════════════════════════════════
// C3.1-G4: Region
// ═══════════════════════════════════════════════════════════════════════

#[test]
fn g31_g4_region_basic() {
    let rt = shahin_type_to_term(&ShahinType::Region(Box::new(ShahinType::Number)));
    match &rt {
        TypeTerm::Compound(CompoundType::Region(inner)) => {
            assert_eq!(**inner, TypeTerm::Primitive(PrimitiveType::Number));
        }
        other => panic!("Expected Region, got {:?}", other),
    }
}

#[test]
fn g31_g4_region_roundtrip() {
    let original = ShahinType::Region(Box::new(ShahinType::Str));
    let back = term_to_shahin_type(&shahin_type_to_term(&original));
    assert_eq!(back, original);
}

// ═══════════════════════════════════════════════════════════════════════
// C3.1-G5: NamedStruct (Struct roundtrip)
// ═══════════════════════════════════════════════════════════════════════

#[test]
fn g31_g5_struct_preserves_fields() {
    let original = ShahinType::Struct(
        "نقطة".into(),
        vec![
            ("س".into(), ShahinType::Float64),
            ("ص".into(), ShahinType::Float64),
        ],
    );
    let term = shahin_type_to_term(&original);
    match &term {
        TypeTerm::Compound(CompoundType::NamedStruct { name, fields }) => {
            assert_eq!(name, "نقطة");
            assert_eq!(fields.len(), 2);
            assert_eq!(fields[0].0, "س");
            assert_eq!(fields[1].0, "ص");
        }
        other => panic!("Expected NamedStruct, got {:?}", other),
    }
}

#[test]
fn g31_g5_struct_roundtrip() {
    let original = ShahinType::Struct(
        "نقطة".into(),
        vec![
            ("س".into(), ShahinType::Float64),
            ("ص".into(), ShahinType::Float64),
        ],
    );
    let back = term_to_shahin_type(&shahin_type_to_term(&original));
    match &back {
        ShahinType::Struct(name, fields) => {
            assert_eq!(name, "نقطة");
            assert_eq!(fields.len(), 2);
            assert_eq!(fields[0].0, "س");
            assert_eq!(fields[1].0, "ص");
        }
        other => panic!("Expected Struct, got {:?}", other),
    }
}

// ═══════════════════════════════════════════════════════════════════════
// C3.1-G6: NamedEnum (Enum roundtrip)
// ═══════════════════════════════════════════════════════════════════════

#[test]
fn g31_g6_enum_preserves_variants() {
    let e = ShahinType::Enum("شكل".into(), vec![]);
    let term = shahin_type_to_term(&e);
    match &term {
        TypeTerm::Compound(CompoundType::NamedEnum { name, variants }) => {
            assert_eq!(name, "شكل");
            assert_eq!(variants.len(), 0);
        }
        other => panic!("Expected NamedEnum, got {:?}", other),
    }
}

#[test]
fn g31_g6_enum_roundtrip() {
    let original = ShahinType::Enum("شكل".into(), vec![]);
    let back = term_to_shahin_type(&shahin_type_to_term(&original));
    match &back {
        ShahinType::Enum(name, _) => {
            assert_eq!(name, "شكل");
        }
        other => panic!("Expected Enum, got {:?}", other),
    }
}

// ═══════════════════════════════════════════════════════════════════════
// C3.1-G7: Array Length Preservation
// ═══════════════════════════════════════════════════════════════════════

#[test]
fn g31_g7_array_length_preserved() {
    let original = ShahinType::Array(
        Box::new(ShahinType::Number),
        Some(ConstExpr::Literal(ConstValue::Int(10))),
    );
    let term = shahin_type_to_term(&original);
    match &term {
        TypeTerm::Compound(CompoundType::Array { len, .. }) => {
            assert_eq!(*len, Some(10));
        }
        other => panic!("Expected Array, got {:?}", other),
    }
}

#[test]
fn g31_g7_array_length_roundtrip() {
    let original = ShahinType::Array(
        Box::new(ShahinType::Number),
        Some(ConstExpr::Literal(ConstValue::Int(10))),
    );
    let back = term_to_shahin_type(&shahin_type_to_term(&original));
    match &back {
        ShahinType::Array(_, len) => {
            assert!(len.is_some(), "Array length must survive roundtrip");
        }
        other => panic!("Expected Array, got {:?}", other),
    }
}

#[test]
fn g31_g7_array_no_len() {
    let original = ShahinType::Array(Box::new(ShahinType::Number), None);
    let back = term_to_shahin_type(&shahin_type_to_term(&original));
    match &back {
        ShahinType::Array(_, len) => {
            assert!(len.is_none(), "Array with no len should stay no len");
        }
        other => panic!("Expected Array, got {:?}", other),
    }
}

// ═══════════════════════════════════════════════════════════════════════
// C3.1-G8: GenericParam Identity
// ═══════════════════════════════════════════════════════════════════════

#[test]
fn g31_g8_generic_roundtrip() {
    let original = ShahinType::Generic("قائمة".into(), vec![ShahinType::Number, ShahinType::Str]);
    let back = term_to_shahin_type(&shahin_type_to_term(&original));
    assert_eq!(back, original);
}

// ═══════════════════════════════════════════════════════════════════════
// C3.1-G9: Nested Substitution
// ═══════════════════════════════════════════════════════════════════════

#[test]
fn g31_g9_nested_function_with_future() {
    let original = ShahinType::Function(
        vec![ShahinType::Number],
        Box::new(ShahinType::Future(Box::new(ShahinType::Str))),
    );
    let back = term_to_shahin_type(&shahin_type_to_term(&original));
    assert_eq!(back, original);
}

#[test]
fn g31_g9_nested_ref_with_marker() {
    let original = ShahinType::Ref(
        Box::new(ShahinType::Future(Box::new(ShahinType::Number))),
        false,
    );
    let back = term_to_shahin_type(&shahin_type_to_term(&original));
    assert_eq!(back, original);
}

// ═══════════════════════════════════════════════════════════════════════
// C3.1-G10: Unification (all new types)
// ═══════════════════════════════════════════════════════════════════════

fn unify(a: TypeTerm, b: TypeTerm) -> Result<Solution, shahin::type_inference::error::TypeError> {
    let mut solver = ConstraintSolver::new(vec![TypeConstraint::Equality {
        lhs: TypeVarKind::InferenceVar(0),
        rhs: a,
        origin: ConstraintOrigin::Unknown,
    }]);
    let _ = solver.unify_terms(
        &TypeTerm::Var(TypeVarKind::InferenceVar(0)),
        &b,
        &ConstraintOrigin::Unknown,
    );
    solver.solve()
}

#[test]
fn g31_g10_unify_future() {
    let a = TypeTerm::Compound(CompoundType::Future(Box::new(TypeTerm::Primitive(
        PrimitiveType::Number,
    ))));
    let b = TypeTerm::Compound(CompoundType::Future(Box::new(TypeTerm::Primitive(
        PrimitiveType::Number,
    ))));
    let result = unify(a, b);
    assert!(result.is_ok());
}

#[test]
fn g31_g10_unify_enum_variant() {
    let a = TypeTerm::Compound(CompoundType::EnumVariant {
        enum_name: "شكل".into(),
        variant_name: "دائرة".into(),
    });
    let b = TypeTerm::Compound(CompoundType::EnumVariant {
        enum_name: "شكل".into(),
        variant_name: "دائرة".into(),
    });
    let result = unify(a, b);
    assert!(result.is_ok());
}

#[test]
fn g31_g10_unify_enum_variant_mismatch() {
    let a = TypeTerm::Compound(CompoundType::EnumVariant {
        enum_name: "شكل".into(),
        variant_name: "دائرة".into(),
    });
    let b = TypeTerm::Compound(CompoundType::EnumVariant {
        enum_name: "شكل".into(),
        variant_name: "مستطيل".into(),
    });
    let result = unify(a, b);
    assert!(result.is_err());
}

#[test]
fn g31_g10_unify_marker() {
    let a = TypeTerm::Marker("Send".into());
    let b = TypeTerm::Marker("Send".into());
    let result = unify(a, b);
    assert!(result.is_ok());
}

#[test]
fn g31_g10_unify_marker_mismatch() {
    let a = TypeTerm::Marker("Send".into());
    let b = TypeTerm::Marker("Sync".into());
    let result = unify(a, b);
    assert!(result.is_err());
}

#[test]
fn g31_g10_unify_region() {
    let a = TypeTerm::Compound(CompoundType::Region(Box::new(TypeTerm::Primitive(
        PrimitiveType::Number,
    ))));
    let b = TypeTerm::Compound(CompoundType::Region(Box::new(TypeTerm::Primitive(
        PrimitiveType::Number,
    ))));
    let result = unify(a, b);
    assert!(result.is_ok());
}

#[test]
fn g31_g10_unify_named_struct() {
    let a = TypeTerm::Compound(CompoundType::NamedStruct {
        name: "نقطة".into(),
        fields: vec![("س".into(), TypeTerm::Primitive(PrimitiveType::Number))],
    });
    let b = TypeTerm::Compound(CompoundType::NamedStruct {
        name: "نقطة".into(),
        fields: vec![("س".into(), TypeTerm::Primitive(PrimitiveType::Number))],
    });
    let result = unify(a, b);
    assert!(result.is_ok());
}

#[test]
fn g31_g10_unify_named_struct_field_mismatch() {
    let a = TypeTerm::Compound(CompoundType::NamedStruct {
        name: "نقطة".into(),
        fields: vec![("س".into(), TypeTerm::Primitive(PrimitiveType::Number))],
    });
    let b = TypeTerm::Compound(CompoundType::NamedStruct {
        name: "نقطة".into(),
        fields: vec![("س".into(), TypeTerm::Primitive(PrimitiveType::Str))],
    });
    let result = unify(a, b);
    assert!(result.is_err());
}

// ═══════════════════════════════════════════════════════════════════════
// C3.1-G11: Determinism
// ═══════════════════════════════════════════════════════════════════════

#[test]
fn g31_g11_deterministic() {
    let inputs: Vec<ShahinType> = vec![
        ShahinType::Future(Box::new(ShahinType::Number)),
        ShahinType::EnumVariant("ش".into(), "ن".into()),
        ShahinType::Send,
        ShahinType::Sync,
        ShahinType::Region(Box::new(ShahinType::Str)),
        ShahinType::Struct("ن".into(), vec![("م".into(), ShahinType::Number)]),
        ShahinType::Enum("ن".into(), vec![]),
    ];
    for input in &inputs {
        let r1 = shahin_type_to_term(input);
        let r2 = shahin_type_to_term(input);
        assert_eq!(r1, r2, "Not deterministic for {:?}", input);
    }
}

// ═══════════════════════════════════════════════════════════════════════
// C3.1-G12: Zero Unknown for Known Types
// ═══════════════════════════════════════════════════════════════════════

#[test]
fn g31_g12_zero_unknown_for_known() {
    let all_known: Vec<ShahinType> = vec![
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
        ShahinType::TypeVar(0),
        ShahinType::Function(vec![], Box::new(ShahinType::Void)),
        ShahinType::Array(Box::new(ShahinType::Number), None),
        ShahinType::Ref(Box::new(ShahinType::Number), false),
        ShahinType::Optional(Box::new(ShahinType::Number)),
        ShahinType::Pointer(Box::new(ShahinType::Number)),
        ShahinType::Generic("ق".into(), vec![]),
        ShahinType::Struct("ن".into(), vec![]),
        ShahinType::Enum("ن".into(), vec![]),
        ShahinType::TraitObject("ق".into()),
        ShahinType::Future(Box::new(ShahinType::Number)),
        ShahinType::EnumVariant("ش".into(), "ن".into()),
        ShahinType::Send,
        ShahinType::Sync,
        ShahinType::Region(Box::new(ShahinType::Number)),
    ];
    for input in &all_known {
        let term = shahin_type_to_term(input);
        assert_ne!(
            term,
            TypeTerm::Unknown,
            "C3.1 VIOLATION: {:?} maps to Unknown",
            input
        );
    }
}

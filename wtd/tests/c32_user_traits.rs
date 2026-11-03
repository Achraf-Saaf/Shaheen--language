// ═══════════════════════════════════════════════════════════════════════
// C3.2 — User-Defined Trait Registry Gate Tests
//
// Tests that:
//   G0: User-defined traits can be registered and queried
//   G1: User-defined impls can be registered and queried
//   G2: Trait methods are stored with signatures
//   G3: check_type_term works with user-defined traits
//   G4: Multiple traits for same type
//   G5: Method query on user-defined traits
//   G6: Super-trait registration
//   G7: NamedStruct/NamedEnum + user-defined traits
//   G8: Registry isolation (user traits don't pollute std)
//   G9: ConstraintGen auto-registers from AST
// ═══════════════════════════════════════════════════════════════════════

use shahin::type_inference::error::{PrimitiveType, TypeTerm, TypeVarKind};
use shahin::type_inference::trait_registry::{
    build_std_trait_registry, TraitDefinition, TraitMethodInfo, TraitRegistry, TraitResolution,
};

// ─── G0: User-defined trait registration ───────────────────────────

#[test]
fn g32_g0_register_custom_trait() {
    let mut r = TraitRegistry::new();
    r.register_trait(TraitDefinition {
        name: "قابل_للتصيير".to_string(),
        methods: vec![],
        has_default_impl: false,
        super_traits: vec![],
        associated_types: vec![],
    });
    assert!(r.has_trait("قابل_للتصيير"));
    assert_eq!(r.trait_count(), 1);
}

#[test]
fn g32_g0_custom_trait_not_in_std() {
    let std_r = build_std_trait_registry();
    assert!(!std_r.has_trait("قابل_للتصيير"));
}

// ─── G1: User-defined impl registration ────────────────────────────

#[test]
fn g32_g1_register_custom_impl() {
    let mut r = TraitRegistry::new();
    r.register_trait(TraitDefinition {
        name: "drawable".to_string(),
        methods: vec![],
        has_default_impl: false,
        super_traits: vec![],
        associated_types: vec![],
    });
    r.register_impl("drawable", "Circle");
    r.register_impl("drawable", "Rectangle");

    match r.check_trait("Circle", "drawable") {
        TraitResolution::Solved => {}
        other => panic!("Expected Solved, got {:?}", other),
    }

    match r.check_trait("Rectangle", "drawable") {
        TraitResolution::Solved => {}
        other => panic!("Expected Solved, got {:?}", other),
    }
}

#[test]
fn g32_g1_impl_not_satisfied() {
    let mut r = TraitRegistry::new();
    r.register_trait(TraitDefinition {
        name: "drawable".to_string(),
        methods: vec![],
        has_default_impl: false,
        super_traits: vec![],
        associated_types: vec![],
    });
    r.register_impl("drawable", "Circle");

    match r.check_trait("Square", "drawable") {
        TraitResolution::Unsatisfied { .. } => {}
        other => panic!("Expected Unsatisfied, got {:?}", other),
    }
}

#[test]
fn g32_g1_register_impls_batch() {
    let mut r = TraitRegistry::new();
    r.register_trait(TraitDefinition {
        name: "printable".to_string(),
        methods: vec![],
        has_default_impl: false,
        super_traits: vec![],
        associated_types: vec![],
    });
    r.register_impls("printable", &["number", "string", "boolean"]);

    assert_eq!(
        r.check_trait("number", "printable"),
        TraitResolution::Solved
    );
    assert_eq!(
        r.check_trait("string", "printable"),
        TraitResolution::Solved
    );
    assert_eq!(
        r.check_trait("boolean", "printable"),
        TraitResolution::Solved
    );
    assert!(matches!(
        r.check_trait("void", "printable"),
        TraitResolution::Unsatisfied { .. }
    ));
}

// ─── G2: Trait methods stored with signatures ──────────────────────

#[test]
fn g32_g2_trait_methods_stored() {
    let mut r = TraitRegistry::new();
    r.register_trait(TraitDefinition {
        name: "closure_trait".to_string(),
        methods: vec![
            TraitMethodInfo {
                name: "draw".to_string(),
                params: vec![],
                return_type: "void".to_string(),
            },
            TraitMethodInfo {
                name: "area".to_string(),
                params: vec![],
                return_type: "number".to_string(),
            },
            TraitMethodInfo {
                name: "resize".to_string(),
                params: vec!["number".to_string()],
                return_type: "void".to_string(),
            },
        ],
        has_default_impl: false,
        super_traits: vec![],
        associated_types: vec![],
    });

    assert!(r.has_trait_method("closure_trait", "draw"));
    assert!(r.has_trait_method("closure_trait", "area"));
    assert!(r.has_trait_method("closure_trait", "resize"));
    assert!(!r.has_trait_method("closure_trait", "nonexistent"));

    let methods = r.get_trait_methods("closure_trait");
    assert_eq!(methods.len(), 3);
    assert_eq!(methods[0].name, "draw");
    assert_eq!(methods[1].return_type, "number");
    assert_eq!(methods[2].params, vec!["number".to_string()]);
}

// ─── G3: check_type_term with user-defined traits ──────────────────

#[test]
fn g32_g3_type_term_primitive() {
    let mut r = TraitRegistry::new();
    r.register_trait(TraitDefinition {
        name: "numeric".to_string(),
        methods: vec![],
        has_default_impl: false,
        super_traits: vec![],
        associated_types: vec![],
    });
    r.register_impl("numeric", "عدد");

    let term = TypeTerm::Primitive(PrimitiveType::Number);
    assert_eq!(r.check_type_term(&term, "numeric"), TraitResolution::Solved);

    let term_f = TypeTerm::Primitive(PrimitiveType::Float);
    assert!(matches!(
        r.check_type_term(&term_f, "numeric"),
        TraitResolution::Unsatisfied { .. }
    ));
}

#[test]
fn g32_g3_type_term_var() {
    let r = build_std_trait_registry();
    let term = TypeTerm::Var(TypeVarKind::InferenceVar(42));
    assert_eq!(
        r.check_type_term(&term, "نسخ"),
        TraitResolution::NotYetKnown
    );
}

#[test]
fn g32_g3_type_term_unknown() {
    let r = build_std_trait_registry();
    assert_eq!(
        r.check_type_term(&TypeTerm::Unknown, "نسخ"),
        TraitResolution::NotYetKnown
    );
}

// ─── G4: Multiple traits for same type ─────────────────────────────

#[test]
fn g32_g4_multiple_traits() {
    let mut r = TraitRegistry::new();
    r.register_trait(TraitDefinition {
        name: "drawable".to_string(),
        methods: vec![],
        has_default_impl: false,
        super_traits: vec![],
        associated_types: vec![],
    });
    r.register_trait(TraitDefinition {
        name: "printable".to_string(),
        methods: vec![],
        has_default_impl: false,
        super_traits: vec![],
        associated_types: vec![],
    });
    r.register_trait(TraitDefinition {
        name: "clonable".to_string(),
        methods: vec![],
        has_default_impl: false,
        super_traits: vec![],
        associated_types: vec![],
    });

    r.register_impl("drawable", "Circle");
    r.register_impl("printable", "Circle");
    r.register_impl("clonable", "Circle");

    assert_eq!(r.check_trait("Circle", "drawable"), TraitResolution::Solved);
    assert_eq!(
        r.check_trait("Circle", "printable"),
        TraitResolution::Solved
    );
    assert_eq!(r.check_trait("Circle", "clonable"), TraitResolution::Solved);
}

#[test]
fn g32_g4_partial_impl() {
    let mut r = TraitRegistry::new();
    r.register_trait(TraitDefinition {
        name: "a".to_string(),
        methods: vec![],
        has_default_impl: false,
        super_traits: vec![],
        associated_types: vec![],
    });
    r.register_trait(TraitDefinition {
        name: "b".to_string(),
        methods: vec![],
        has_default_impl: false,
        super_traits: vec![],
        associated_types: vec![],
    });

    r.register_impl("a", "X");

    assert_eq!(r.check_trait("X", "a"), TraitResolution::Solved);
    assert!(matches!(
        r.check_trait("X", "b"),
        TraitResolution::Unsatisfied { .. }
    ));
}

// ─── G5: Method query on user-defined traits ───────────────────────

#[test]
fn g32_g5_impl_method_query() {
    let mut r = TraitRegistry::new();
    r.register_trait(TraitDefinition {
        name: " stringify".to_string(),
        methods: vec![TraitMethodInfo {
            name: "to_string".to_string(),
            params: vec![],
            return_type: "string".to_string(),
        }],
        has_default_impl: false,
        super_traits: vec![],
        associated_types: vec![],
    });
    r.register_impl_method(
        " stringify",
        "MyType",
        TraitMethodInfo {
            name: "to_string".to_string(),
            params: vec![],
            return_type: "string".to_string(),
        },
    );

    let methods = r.get_impl_methods(" stringify", "MyType");
    assert!(methods.is_some());
    let m = methods.unwrap();
    assert!(m.contains_key("to_string"));
    assert_eq!(m["to_string"].return_type, "string");
}

#[test]
fn g32_g5_no_method_for_different_type() {
    let mut r = TraitRegistry::new();
    r.register_trait(TraitDefinition {
        name: "foo".to_string(),
        methods: vec![],
        has_default_impl: false,
        super_traits: vec![],
        associated_types: vec![],
    });
    r.register_impl_method(
        "foo",
        "A",
        TraitMethodInfo {
            name: "bar".to_string(),
            params: vec![],
            return_type: "void".to_string(),
        },
    );

    assert!(r.get_impl_methods("foo", "A").is_some());
    assert!(r.get_impl_methods("foo", "B").is_none());
}

// ─── G6: Super-trait registration ──────────────────────────────────

#[test]
fn g32_g6_super_traits() {
    let mut r = TraitRegistry::new();
    r.register_trait(TraitDefinition {
        name: "Equatable".to_string(),
        methods: vec![],
        has_default_impl: false,
        super_traits: vec![],
        associated_types: vec![],
    });
    r.register_trait(TraitDefinition {
        name: "Hashable".to_string(),
        methods: vec![],
        has_default_impl: false,
        super_traits: vec!["Equatable".to_string()],
        associated_types: vec![],
    });

    let def = r.get_trait("Hashable").unwrap();
    assert_eq!(def.super_traits, vec!["Equatable".to_string()]);

    let def2 = r.get_trait("Equatable").unwrap();
    assert!(def2.super_traits.is_empty());
}

// ─── G7: NamedStruct/NamedEnum + user-defined traits ───────────────

#[test]
fn g32_g7_named_struct_impl() {
    let mut r = TraitRegistry::new();
    r.register_trait(TraitDefinition {
        name: "drawable".to_string(),
        methods: vec![],
        has_default_impl: false,
        super_traits: vec![],
        associated_types: vec![],
    });
    r.register_impl("drawable", "نقطه");

    let term = TypeTerm::Compound(shahin::type_inference::error::CompoundType::NamedStruct {
        name: "نقطه".to_string(),
        fields: vec![("x".to_string(), TypeTerm::Primitive(PrimitiveType::Number))],
    });
    assert_eq!(
        r.check_type_term(&term, "drawable"),
        TraitResolution::Solved
    );
}

#[test]
fn g32_g7_named_enum_impl() {
    let mut r = TraitRegistry::new();
    r.register_trait(TraitDefinition {
        name: "displayable".to_string(),
        methods: vec![],
        has_default_impl: false,
        super_traits: vec![],
        associated_types: vec![],
    });
    r.register_impl("displayable", "لون");

    let term = TypeTerm::Compound(shahin::type_inference::error::CompoundType::NamedEnum {
        name: "لون".to_string(),
        variants: vec![],
    });
    assert_eq!(
        r.check_type_term(&term, "displayable"),
        TraitResolution::Solved
    );
}

#[test]
fn g32_g7_named_struct_not_registered() {
    let mut r = TraitRegistry::new();
    r.register_trait(TraitDefinition {
        name: "foo".to_string(),
        methods: vec![],
        has_default_impl: false,
        super_traits: vec![],
        associated_types: vec![],
    });
    r.register_impl("foo", "bar");

    let term = TypeTerm::Compound(shahin::type_inference::error::CompoundType::NamedStruct {
        name: "baz".to_string(),
        fields: vec![],
    });
    assert!(matches!(
        r.check_type_term(&term, "foo"),
        TraitResolution::Unsatisfied { .. }
    ));
}

// ─── G8: Registry isolation ────────────────────────────────────────

#[test]
fn g32_g8_std_registry_unchanged() {
    let r = build_std_trait_registry();
    assert_eq!(r.trait_count(), 6);
    // User traits don't pollute std
    assert!(!r.has_trait("drawable"));
    assert!(!r.has_trait("Hashable"));
}

#[test]
fn g32_g8_user_registry_isolation() {
    let mut r = TraitRegistry::new();
    r.register_trait(TraitDefinition {
        name: "custom".to_string(),
        methods: vec![],
        has_default_impl: false,
        super_traits: vec![],
        associated_types: vec![],
    });
    assert!(r.has_trait("custom"));
    // Doesn't have std traits
    assert!(!r.has_trait("نسخ"));
    assert!(!r.has_trait("تصحيح"));
}

// ─── G9: ConstraintGen auto-registration (unit-level) ──────────────
// Note: Full integration test with parsed AST would be in c32_integration.

#[test]
fn g32_g9_registry_methods_count() {
    let mut r = TraitRegistry::new();
    r.register_trait(TraitDefinition {
        name: "traits_with_methods".to_string(),
        methods: vec![
            TraitMethodInfo {
                name: "m1".to_string(),
                params: vec![],
                return_type: "void".to_string(),
            },
            TraitMethodInfo {
                name: "m2".to_string(),
                params: vec!["int".to_string()],
                return_type: "bool".to_string(),
            },
        ],
        has_default_impl: false,
        super_traits: vec![],
        associated_types: vec![],
    });
    r.register_impl_method(
        "traits_with_methods",
        "A",
        TraitMethodInfo {
            name: "m1".to_string(),
            params: vec![],
            return_type: "void".to_string(),
        },
    );
    r.register_impl_method(
        "traits_with_methods",
        "A",
        TraitMethodInfo {
            name: "m2".to_string(),
            params: vec!["int".to_string()],
            return_type: "bool".to_string(),
        },
    );

    assert_eq!(r.trait_count(), 1);
    assert_eq!(r.impl_count(), 1); // 1 type implements it
    let methods = r.get_impl_methods("traits_with_methods", "A").unwrap();
    assert_eq!(methods.len(), 2);
}

#[test]
fn g32_g9_empty_methods_trait() {
    let mut r = TraitRegistry::new();
    r.register_trait(TraitDefinition {
        name: "marker".to_string(),
        methods: vec![],
        has_default_impl: false,
        super_traits: vec![],
        associated_types: vec![],
    });
    r.register_impl("marker", "MyType");
    assert!(r.has_trait("marker"));
    assert_eq!(r.check_trait("MyType", "marker"), TraitResolution::Solved);
    assert!(r.get_trait_methods("marker").is_empty());
}

#[test]
fn g32_g9_impl_count() {
    let mut r = TraitRegistry::new();
    r.register_trait(TraitDefinition {
        name: "t".to_string(),
        methods: vec![],
        has_default_impl: false,
        super_traits: vec![],
        associated_types: vec![],
    });
    r.register_impl("t", "A");
    r.register_impl("t", "B");
    r.register_impl("t", "C");
    assert_eq!(r.impl_count(), 3);

    let implementors = r.get_implementors("t").unwrap();
    assert!(implementors.contains("A"));
    assert!(implementors.contains("B"));
    assert!(implementors.contains("C"));
    assert_eq!(implementors.len(), 3);
}

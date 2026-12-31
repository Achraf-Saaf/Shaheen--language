// ═══════════════════════════════════════════════════════════════════════
// C3.3 — Associated Types Gate Tests
//
// Tests that:
//   G0: Associated type declaration in trait
//   G1: Associated type impl registration
//   G2: resolve_associated_type — impl path
//   G3: resolve_associated_type — default fallback
//   G4: resolve_associated_type — not found
//   G5: Multiple associated types in one trait
//   G6: Associated type with bounds
//   G7: assoc_impl_count
//   G8: NamedStruct/Enum + associated types
// ═══════════════════════════════════════════════════════════════════════

use shahin::type_inference::error::{CompoundType, PrimitiveType, TypeTerm};
use shahin::type_inference::trait_registry::{AssociatedTypeEntry, TraitDefinition, TraitRegistry};

// ─── G0: Associated type declaration in trait ──────────────────────

#[test]
fn g33_g0_assoc_decl_in_trait() {
    let mut r = TraitRegistry::new();
    r.register_trait(TraitDefinition {
        name: "قابل_للتكرار".to_string(),
        methods: vec![],
        has_default_impl: false,
        super_traits: vec![],
        associated_types: vec![AssociatedTypeEntry {
            name: "العنصر".to_string(),
            bounds: vec![],
            default_type: None,
        }],
    });

    let decls = r.get_assoc_decls("قابل_للتكرار");
    assert_eq!(decls.len(), 1);
    assert_eq!(decls[0].name, "العنصر");
    assert!(decls[0].default_type.is_none());
}

#[test]
fn g33_g0_no_assoc_types() {
    let mut r = TraitRegistry::new();
    r.register_trait(TraitDefinition {
        name: "أرقام".to_string(),
        methods: vec![],
        has_default_impl: false,
        super_traits: vec![],
        associated_types: vec![],
    });
    assert!(r.get_assoc_decls("أرقام").is_empty());
}

// ─── G1: Associated type impl registration ────────────────────────

#[test]
fn g33_g1_assoc_impl_registration() {
    let mut r = TraitRegistry::new();
    r.register_trait(TraitDefinition {
        name: "قابل_للتكرار".to_string(),
        methods: vec![],
        has_default_impl: false,
        super_traits: vec![],
        associated_types: vec![AssociatedTypeEntry {
            name: "العنصر".to_string(),
            bounds: vec![],
            default_type: None,
        }],
    });

    r.register_assoc_impl(
        "قابل_للتكرار",
        "مصفوفة",
        "العنصر",
        TypeTerm::Primitive(PrimitiveType::Number),
    );

    assert_eq!(r.assoc_impl_count(), 1);
}

// ─── G2: resolve_associated_type — impl path ──────────────────────

#[test]
fn g33_g2_resolve_via_impl() {
    let mut r = TraitRegistry::new();
    r.register_trait(TraitDefinition {
        name: "قابل_للتكرار".to_string(),
        methods: vec![],
        has_default_impl: false,
        super_traits: vec![],
        associated_types: vec![AssociatedTypeEntry {
            name: "العنصر".to_string(),
            bounds: vec![],
            default_type: None,
        }],
    });
    r.register_assoc_impl(
        "قابل_للتكرار",
        "مصفوفة",
        "العنصر",
        TypeTerm::Primitive(PrimitiveType::Number),
    );

    let resolved = r.resolve_associated_type("قابل_للتكرار", "مصفوفة", "العنصر");
    assert_eq!(resolved, Some(TypeTerm::Primitive(PrimitiveType::Number)));
}

// ─── G3: resolve_associated_type — default fallback ────────────────

#[test]
fn g33_g3_resolve_via_default() {
    let mut r = TraitRegistry::new();
    r.register_trait(TraitDefinition {
        name: "مُعامل".to_string(),
        methods: vec![],
        has_default_impl: false,
        super_traits: vec![],
        associated_types: vec![AssociatedTypeEntry {
            name: "المخرج".to_string(),
            bounds: vec![],
            default_type: Some(TypeTerm::Primitive(PrimitiveType::Number)),
        }],
    });

    // No explicit impl registered — should fall back to default.
    let resolved = r.resolve_associated_type("مُعامل", "ある型", "المخرج");
    assert_eq!(resolved, Some(TypeTerm::Primitive(PrimitiveType::Number)));
}

#[test]
fn g33_g3_impl_overrides_default() {
    let mut r = TraitRegistry::new();
    r.register_trait(TraitDefinition {
        name: "مُعامل".to_string(),
        methods: vec![],
        has_default_impl: false,
        super_traits: vec![],
        associated_types: vec![AssociatedTypeEntry {
            name: "المخرج".to_string(),
            bounds: vec![],
            default_type: Some(TypeTerm::Primitive(PrimitiveType::Number)),
        }],
    });
    r.register_assoc_impl(
        "مُعامل",
        " مضخمة",
        "المخرج",
        TypeTerm::Primitive(PrimitiveType::Float),
    );

    // Explicit impl overrides default.
    let resolved = r.resolve_associated_type("مُعامل", " مضخمة", "المخرج");
    assert_eq!(resolved, Some(TypeTerm::Primitive(PrimitiveType::Float)));
}

// ─── G4: resolve_associated_type — not found ──────────────────────

#[test]
fn g33_g4_resolve_not_found() {
    let mut r = TraitRegistry::new();
    r.register_trait(TraitDefinition {
        name: "foo".to_string(),
        methods: vec![],
        has_default_impl: false,
        super_traits: vec![],
        associated_types: vec![],
    });

    let resolved = r.resolve_associated_type("foo", "Bar", "Item");
    assert_eq!(resolved, None);
}

#[test]
fn g33_g4_unknown_trait() {
    let r = TraitRegistry::new();
    let resolved = r.resolve_associated_type("not_real", "T", "Item");
    assert_eq!(resolved, None);
}

// ─── G5: Multiple associated types in one trait ────────────────────

#[test]
fn g33_g5_multiple_assoc_types() {
    let mut r = TraitRegistry::new();
    r.register_trait(TraitDefinition {
        name: "زوج".to_string(),
        methods: vec![],
        has_default_impl: false,
        super_traits: vec![],
        associated_types: vec![
            AssociatedTypeEntry {
                name: "الأول".to_string(),
                bounds: vec![],
                default_type: None,
            },
            AssociatedTypeEntry {
                name: "الثاني".to_string(),
                bounds: vec![],
                default_type: None,
            },
            AssociatedTypeEntry {
                name: "الناتج".to_string(),
                bounds: vec![],
                default_type: Some(TypeTerm::Primitive(PrimitiveType::Boolean)),
            },
        ],
    });

    r.register_assoc_impl(
        "زوج",
        "نقطة",
        "الأول",
        TypeTerm::Primitive(PrimitiveType::Number),
    );
    r.register_assoc_impl(
        "زوج",
        "نقطة",
        "الثاني",
        TypeTerm::Primitive(PrimitiveType::Str),
    );

    assert_eq!(
        r.resolve_associated_type("زوج", "نقطة", "الأول"),
        Some(TypeTerm::Primitive(PrimitiveType::Number))
    );
    assert_eq!(
        r.resolve_associated_type("زوج", "نقطة", "الثاني"),
        Some(TypeTerm::Primitive(PrimitiveType::Str))
    );
    // Third has no impl — falls back to default.
    assert_eq!(
        r.resolve_associated_type("زوج", "نقطة", "الناتج"),
        Some(TypeTerm::Primitive(PrimitiveType::Boolean))
    );

    assert_eq!(r.get_assoc_decls("زوج").len(), 3);
}

// ─── G6: Associated type with bounds ───────────────────────────────

#[test]
fn g33_g6_assoc_type_with_bounds() {
    let mut r = TraitRegistry::new();
    r.register_trait(TraitDefinition {
        name: "قابل_للتكرار".to_string(),
        methods: vec![],
        has_default_impl: false,
        super_traits: vec![],
        associated_types: vec![AssociatedTypeEntry {
            name: "العنصر".to_string(),
            bounds: vec!["قابل_للطباعة".to_string(), "قابل_لlnsخ".to_string()],
            default_type: None,
        }],
    });

    let decls = r.get_assoc_decls("قابل_للتكرار");
    assert_eq!(
        decls[0].bounds,
        vec!["قابل_للطباعة".to_string(), "قابل_لlnsخ".to_string()]
    );
}

// ─── G7: assoc_impl_count ─────────────────────────────────────────

#[test]
fn g33_g7_assoc_impl_count() {
    let mut r = TraitRegistry::new();
    assert_eq!(r.assoc_impl_count(), 0);

    r.register_trait(TraitDefinition {
        name: "T".to_string(),
        methods: vec![],
        has_default_impl: false,
        super_traits: vec![],
        associated_types: vec![AssociatedTypeEntry {
            name: "A".to_string(),
            bounds: vec![],
            default_type: None,
        }],
    });
    r.register_assoc_impl("T", "X", "A", TypeTerm::Primitive(PrimitiveType::Number));
    r.register_assoc_impl("T", "Y", "A", TypeTerm::Primitive(PrimitiveType::Str));
    assert_eq!(r.assoc_impl_count(), 2);

    // Same type, different assoc type.
    r.register_assoc_impl("T", "X", "B", TypeTerm::Primitive(PrimitiveType::Boolean));
    assert_eq!(r.assoc_impl_count(), 3);
}

// ─── G8: NamedStruct/Enum + associated types ──────────────────────

#[test]
fn g33_g8_named_struct_assoc() {
    let mut r = TraitRegistry::new();
    r.register_trait(TraitDefinition {
        name: "محول".to_string(),
        methods: vec![],
        has_default_impl: false,
        super_traits: vec![],
        associated_types: vec![
            AssociatedTypeEntry {
                name: "المدخل".to_string(),
                bounds: vec![],
                default_type: None,
            },
            AssociatedTypeEntry {
                name: "المخرج".to_string(),
                bounds: vec![],
                default_type: None,
            },
        ],
    });

    let _named = TypeTerm::Compound(CompoundType::NamedStruct {
        name: "محول_نص".to_string(),
        fields: vec![],
    });

    r.register_assoc_impl(
        "محول",
        "محول_نص",
        "المدخل",
        TypeTerm::Primitive(PrimitiveType::Str),
    );
    r.register_assoc_impl(
        "محول",
        "محول_نص",
        "المخرج",
        TypeTerm::Primitive(PrimitiveType::Number),
    );

    assert_eq!(
        r.resolve_associated_type("محول", "محول_نص", "المدخل"),
        Some(TypeTerm::Primitive(PrimitiveType::Str))
    );
    assert_eq!(
        r.resolve_associated_type("محول", "محول_نص", "المخرج"),
        Some(TypeTerm::Primitive(PrimitiveType::Number))
    );
}

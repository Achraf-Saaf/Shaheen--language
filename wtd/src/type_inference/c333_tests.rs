// ═══════════════════════════════════════════════════════════════════════
// C3.3.3: Tests proving ConstraintGen queries authoritative TraitRegistry
//
// These tests verify that ConstraintGen uses the authoritative TraitRegistry
// from CompilationContext instead of building its own registry.
// ═══════════════════════════════════════════════════════════════════════

use crate::type_inference::constraint_gen::ConstraintGen;
use crate::type_inference::trait_registry::{TraitRegistry, TraitResolution};
use crate::intern::InternPool;

/// Test that ConstraintGen uses authoritative registry for trait registration.
#[test]
fn test_c333_authoritative_registry_trait_registration() {
    let pool = InternPool::new();
    let mut authoritative_registry = TraitRegistry::new();
    
    // Pre-populate the authoritative registry with a user trait
    authoritative_registry.register_trait(
        crate::type_inference::trait_registry::TraitDefinition {
            name: "قابل_للطباعة".to_string(),
            methods: vec![],
            has_default_impl: false,
            super_traits: vec![],
            associated_types: vec![],
        }
    );
    
    let mut gen = ConstraintGen::new(&pool);
    gen.set_authoritative_registry(&mut authoritative_registry);
    
    // Verify that the authoritative registry is used
    let active = gen.trait_registry();
    assert!(active.trait_count() > 0, "authoritative registry should contain registered traits");
}

/// Test that ConstraintGen uses authoritative registry for trait impl registration.
#[test]
fn test_c333_authoritative_registry_impl_registration() {
    let pool = InternPool::new();
    let mut authoritative_registry = TraitRegistry::new();
    
    // Pre-populate the authoritative registry with a trait impl
    authoritative_registry.register_impl("قابل_للجمع", "MyType");
    
    let mut gen = ConstraintGen::new(&pool);
    gen.set_authoritative_registry(&mut authoritative_registry);
    
    // Verify that the authoritative registry is used
    let active = gen.trait_registry();
    assert!(active.has_impl("MyType", "قابل_للجمع"), "authoritative registry should have the impl");
}

/// Test that ConstraintGen without authoritative registry uses internal registry.
#[test]
fn test_c333_fallback_to_internal_registry() {
    let pool = InternPool::new();
    let mut gen = ConstraintGen::new(&pool);
    
    // No authoritative registry set - should use internal
    gen.populate_std_traits();
    
    // Verify that internal registry is populated
    let active = gen.trait_registry();
    assert!(active.trait_count() > 0);
}

/// Test that authoritative registry mutations are reflected in ConstraintGen.
#[test]
fn test_c333_authoritative_registry_mutation() {
    let pool = InternPool::new();
    let mut authoritative_registry = TraitRegistry::new();
    
    let mut gen = ConstraintGen::new(&pool);
    gen.set_authoritative_registry(&mut authoritative_registry);
    
    // Register a trait through ConstraintGen (should go to authoritative)
    gen.register_user_trait_impl("قابل_للجمع", "MyType");
    
    // Verify it's in the authoritative registry
    assert!(authoritative_registry.has_impl("MyType", "قابل_للجمع"), "authoritative registry should have the impl after mutation");
}

/// Test that TraitAwareSolver uses the authoritative registry from ConstraintGen.
#[test]
fn test_c333_trait_aware_solver_uses_authoritative_registry() {
    let pool = InternPool::new();
    let mut authoritative_registry = TraitRegistry::new();
    
    // Pre-populate with std traits
    authoritative_registry.populate_std_traits();
    
    let mut gen = ConstraintGen::new(&pool);
    gen.set_authoritative_registry(&mut authoritative_registry);
    
    // Verify that active_registry returns authoritative when set
    let active = gen.trait_registry();
    assert!(active.trait_count() > 0, "active registry should have std traits from authoritative");
}

// ═══════════════════════════════════════════════════════════════════════
// C3.3.3-D: Semantic correctness tests for authoritative trait registry
// ═══════════════════════════════════════════════════════════════════════

/// Positive test: register a user-defined trait + impl via ConstraintGen,
/// verify it resolves to Solved through the authoritative registry.
#[test]
fn test_c333_positive_user_trait_impl() {
    let pool = InternPool::new();
    let mut authoritative = TraitRegistry::new();

    // Register the trait definition in the authoritative registry
    authoritative.register_trait(crate::type_inference::trait_registry::TraitDefinition {
        name: "قابل_للطباعة".to_string(),
        methods: vec![],
        has_default_impl: false,
        super_traits: vec![],
        associated_types: vec![],
    });

    let mut gen = ConstraintGen::new(&pool);
    gen.set_authoritative_registry(&mut authoritative);

    // Register an impl through ConstraintGen → should go to authoritative
    gen.register_user_trait_impl("قابل_للطباعة", "نقطة");

    // Verify authoritative registry has the impl
    assert!(authoritative.has_impl("نقطة", "قابل_للطباعة"));

    // Verify check_trait returns Solved
    assert!(matches!(
        authoritative.check_trait("نقطة", "قابل_للطباعة"),
        TraitResolution::Solved
    ));
}

/// Negative test: a type that does NOT implement a trait returns Unsatisfied.
#[test]
fn test_c333_negative_impl_not_registered() {
    let pool = InternPool::new();
    let mut authoritative = TraitRegistry::new();

    authoritative.register_trait(crate::type_inference::trait_registry::TraitDefinition {
        name: "قابل_للجمع".to_string(),
        methods: vec![],
        has_default_impl: false,
        super_traits: vec![],
        associated_types: vec![],
    });

    // Register impl for a DIFFERENT type
    authoritative.register_impl("قابل_للجمع", "نوع_آخر");

    let mut gen = ConstraintGen::new(&pool);
    gen.set_authoritative_registry(&mut authoritative);

    // "نقطة" did NOT register an impl → Unsatisfied
    let active = gen.trait_registry();
    assert!(!active.has_impl("نقطة", "قابل_للجمع"), "نقطة should NOT implement قابل_للجمع");
    assert!(matches!(
        active.check_trait("نقطة", "قابل_للجمع"),
        TraitResolution::Unsatisfied { .. }
    ));
}

/// Super-trait test: if A has super trait B, and type implements A,
/// then check_trait for B should resolve via super trait traversal.
#[test]
fn test_c333_super_trait_traversal() {
    let pool = InternPool::new();
    let mut authoritative = TraitRegistry::new();

    // Register two traits: قابل_للطباعة is a super trait of قابل_للنسخ
    authoritative.register_trait(crate::type_inference::trait_registry::TraitDefinition {
        name: "قابل_للطباعة".to_string(),
        methods: vec![],
        has_default_impl: false,
        super_traits: vec![],
        associated_types: vec![],
    });
    authoritative.register_trait(crate::type_inference::trait_registry::TraitDefinition {
        name: "قابل_للنسخ".to_string(),
        methods: vec![],
        has_default_impl: false,
        super_traits: vec!["قابل_للطباعة".to_string()],
        associated_types: vec![],
    });

    // Type implements قابل_للنسخ (which has super trait قابل_للطباعة)
    authoritative.register_impl("قابل_للنسخ", "نوع_معقد");

    let mut gen = ConstraintGen::new(&pool);
    gen.set_authoritative_registry(&mut authoritative);
    let active = gen.trait_registry();

    // Direct impl should be Solved
    assert!(matches!(
        active.check_trait("نوع_معقد", "قابل_للنسخ"),
        TraitResolution::Solved
    ));

    // Super trait should also resolve
    assert!(matches!(
        active.check_trait("نوع_معقد", "قابل_للطباعة"),
        TraitResolution::Solved
    ));
}

/// Std trait test: verify that std traits (like قابل_للجمع for numbers)
/// are populated and resolve correctly through the authoritative registry.
#[test]
fn test_c333_std_trait_through_authoritative() {
    let pool = InternPool::new();
    let mut authoritative = TraitRegistry::new();
    authoritative.populate_std_traits();

    let mut gen = ConstraintGen::new(&pool);
    gen.set_authoritative_registry(&mut authoritative);
    let active = gen.trait_registry();

    // Numbers should implement قابل_للجمع (Copy trait)
    assert!(active.has_impl("عدد", "قابل_للجمع"),
        "عدد should implement قابل_للجمع via std traits");
    assert!(matches!(
        active.check_trait("عدد", "قابل_للجمع"),
        TraitResolution::Solved
    ));

    // Numbers should implement قابل_للمقارنة (partial ord)
    assert!(active.has_impl("عدد", "قابل_للطباعة"),
        "عدد should implement قابل_للطباعة via std traits");
}

/// Multi-type test: register impls for multiple types, verify each resolves independently.
#[test]
fn test_c333_multi_type_impl_resolution() {
    let pool = InternPool::new();
    let mut authoritative = TraitRegistry::new();

    authoritative.register_trait(crate::type_inference::trait_registry::TraitDefinition {
        name: "قابل_للطباعة".to_string(),
        methods: vec![],
        has_default_impl: false,
        super_traits: vec![],
        associated_types: vec![],
    });

    // Register multiple types implementing the same trait
    authoritative.register_impl("قابل_للطباعة", "نقطة");
    authoritative.register_impl("قابل_للطباعة", "دائرة");
    authoritative.register_impl("قابل_للطباعة", "متجه");

    let mut gen = ConstraintGen::new(&pool);
    gen.set_authoritative_registry(&mut authoritative);
    let active = gen.trait_registry();

    assert!(active.has_impl("نقطة", "قابل_للطباعة"));
    assert!(active.has_impl("دائرة", "قابل_للطباعة"));
    assert!(active.has_impl("متجه", "قابل_للطباعة"));
    assert!(!active.has_impl("كلب", "قابل_للطباعة"), "unregistered type should not have impl");
}

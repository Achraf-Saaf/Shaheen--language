// ═══════════════════════════════════════════════════════════════════════
// C3.3 — Compilation Context: Single Authority for Shared Compiler State
//
// Invariant C3.3-A: There is exactly one authoritative TraitRegistry
// per compilation. Created at the highest pipeline entry point and
// borrowed (never owned) by downstream stages.
//
// This module enforces the authority rule: no downstream stage
// (semantic, type engine, MIR lowering) may create its own
// TraitRegistry. All trait data flows through this context.
// ═══════════════════════════════════════════════════════════════════════

use crate::type_inference::trait_registry::TraitRegistry;

/// The single authoritative compilation context.
///
/// Owns shared compiler state that is borrowed by all pipeline stages.
/// Currently holds only the `TraitRegistry`; will grow to include
/// `TypeEngine`, diagnostics, etc. in future phases.
pub struct CompilationContext {
    /// C3.3-A: The single authoritative trait registry for this compilation.
    trait_registry: TraitRegistry,
}

impl CompilationContext {
    /// Create a new compilation context with a pre-built trait registry.
    ///
    /// Typically built via `build_std_trait_registry()` or by merging
    /// user-defined traits from semantic analysis.
    pub fn new(trait_registry: TraitRegistry) -> Self {
        Self { trait_registry }
    }

    /// Create a new compilation context with built-in std traits.
    ///
    /// Convenience constructor that calls `build_std_trait_registry()`.
    pub fn with_std_traits() -> Self {
        Self {
            trait_registry: TraitRegistry::new_with_std_traits(),
        }
    }

    /// Borrow the trait registry (immutable).
    ///
    /// Used by consumers that only need to read trait data:
    /// type engine, MIR lowering, diagnostics, etc.
    pub fn trait_registry(&self) -> &TraitRegistry {
        &self.trait_registry
    }

    /// Borrow the trait registry (mutable).
    ///
    /// Used during semantic analysis to register user-defined traits
    /// and implementations.
    pub fn trait_registry_mut(&mut self) -> &mut TraitRegistry {
        &mut self.trait_registry
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::type_inference::trait_registry::build_std_trait_registry;

    /// C3.3-A: CompilationContext owns exactly one TraitRegistry.
    #[test]
    fn compilation_context_owns_single_trait_registry() {
        let registry = build_std_trait_registry();
        let context = CompilationContext::new(registry);

        // The registry is accessible via immutable borrow.
        let r = context.trait_registry();
        assert!(r.has_trait("نسخ"));
        assert!(r.has_trait("قابل_للجمع"));
    }

    /// C3.3-A: with_std_traits() creates a context with built-in traits.
    #[test]
    fn compilation_context_with_std_traits() {
        let context = CompilationContext::with_std_traits();
        let r = context.trait_registry();
        assert!(r.has_trait("نسخ"));
        assert!(r.has_trait("تصحيح"));
        assert!(r.has_trait("نسخ_مباشر"));
        assert!(r.has_trait("قابل_للطباعة"));
        assert!(r.has_trait("حذف"));
        assert!(r.has_trait("قابل_للجمع"));
    }

    /// C3.3-A: Mutable borrow allows registration of new traits.
    #[test]
    fn compilation_context_mutably_registers_traits() {
        use crate::type_inference::trait_registry::{TraitDefinition, TraitMethodInfo};
        let mut context = CompilationContext::with_std_traits();

        // Register a user-defined trait definition.
        context.trait_registry_mut().register_trait(TraitDefinition {
            name: "drawable".to_string(),
            methods: vec![TraitMethodInfo {
                name: "draw".to_string(),
                params: vec![],
                return_type: "void".to_string(),
            }],
            has_default_impl: false,
            super_traits: vec![],
            associated_types: vec![],
        });
        // Then register an implementation.
        context.trait_registry_mut().register_impl("drawable", "Circle");

        // Verify the trait implementation is visible.
        let r = context.trait_registry();
        use crate::type_inference::trait_registry::TraitResolution;
        assert_eq!(
            r.check_trait("Circle", "drawable"),
            TraitResolution::Solved,
        );
    }

    /// C3.3-A: Identity test — both consumers see the same registry.
    #[test]
    fn compilation_context_identity_same_registry() {
        use crate::type_inference::trait_registry::TraitDefinition;
        let mut context = CompilationContext::with_std_traits();

        // Register trait definition + impl in one "phase".
        context.trait_registry_mut().register_trait(TraitDefinition {
            name: "drawable".to_string(),
            methods: vec![],
            has_default_impl: false,
            super_traits: vec![],
            associated_types: vec![],
        });
        context.trait_registry_mut().register_impl("drawable", "Square");

        // Verify in another "phase" — same object, same data.
        let r = context.trait_registry();
        use crate::type_inference::trait_registry::TraitResolution;
        assert_eq!(
            r.check_trait("Square", "drawable"),
            TraitResolution::Solved,
            "C3.3-A: Both consumers must see the same TraitRegistry instance",
        );
    }
}

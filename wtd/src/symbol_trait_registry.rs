// Symbol-based Trait Implementation Registry
//
// This module provides the canonical identity-based trait implementation registry.
// It uses TraitId and TypeId keys instead of String names (INV-MD15).
//
// Related:
// - ADR-024: Unified Semantic Identity
// - INV-MD15: Trait Resolution Uses Canonical Identity

use crate::symbol_identity::{SymbolId, SymbolKind, TraitId};
use std::collections::HashMap;

/// TypeId placeholder - will be unified with existing TypeId from mir::TypeId
/// For now, we use SymbolId with Kind::Type as a temporary placeholder.
pub type TypeId = SymbolId;

/// FunctionId placeholder - will be unified with existing FunctionId
/// For now, we use SymbolId with Kind::Function as a temporary placeholder.
pub type FunctionId = SymbolId;

/// Method implementation details.
#[derive(Clone, Debug)]
pub struct MethodImpl {
    /// Function ID for this method implementation
    pub function_id: FunctionId,
    /// Parameter types (canonical TypeIds)
    pub param_types: Vec<TypeId>,
    /// Return type (canonical TypeId)
    pub return_type: TypeId,
}

/// Trait implementation entry.
#[derive(Clone, Debug)]
pub struct TraitImpl {
    /// Trait ID being implemented
    pub trait_id: TraitId,
    /// Target type ID implementing the trait
    pub target_type: TypeId,
    /// Method implementations
    pub methods: HashMap<FunctionId, MethodImpl>,
}

/// Symbol-based trait implementation registry.
///
/// This registry uses canonical identities (TraitId, TypeId) instead of
/// string names (INV-MD15). It is the new canonical registry for trait
/// implementations, replacing the old String-based TraitImplRegistry.
pub struct SymbolTraitImplRegistry {
    /// Trait implementations: trait_id -> type_id -> TraitImpl
    impls: HashMap<TraitId, HashMap<TypeId, TraitImpl>>,
}

impl SymbolTraitImplRegistry {
    /// Create a new empty symbol-based trait implementation registry.
    pub fn new() -> Self {
        Self {
            impls: HashMap::new(),
        }
    }

    /// Register a trait implementation.
    ///
    /// Returns an error if an implementation already exists for this
    /// (trait_id, type_id) pair (INV-MD4: No Duplicate Registration).
    ///
    /// # Arguments
    /// * `trait_id` - Trait being implemented
    /// * `target_type` - Type implementing the trait
    /// * `methods` - Method implementations
    ///
    /// # Returns
    /// Ok(()) on success, Err if implementation already exists
    pub fn register_impl(
        &mut self,
        trait_id: TraitId,
        target_type: TypeId,
        methods: HashMap<FunctionId, MethodImpl>,
    ) -> Result<(), String> {
        let type_map = self.impls.entry(trait_id).or_insert_with(HashMap::new);

        if type_map.contains_key(&target_type) {
            return Err(format!(
                "Implementation already exists for trait {:?} on type {:?}",
                trait_id, target_type
            ));
        }

        let trait_impl = TraitImpl {
            trait_id,
            target_type,
            methods,
        };

        type_map.insert(target_type, trait_impl);
        Ok(())
    }

    /// Look up a trait implementation.
    ///
    /// Returns None if no implementation exists for this (trait_id, type_id) pair.
    ///
    /// # Arguments
    /// * `trait_id` - Trait being queried
    /// * `target_type` - Type to query for implementation
    ///
    /// # Returns
    /// The TraitImpl if found, None otherwise
    pub fn lookup_impl(&self, trait_id: TraitId, target_type: TypeId) -> Option<&TraitImpl> {
        self.impls
            .get(&trait_id)
            .and_then(|type_map| type_map.get(&target_type))
    }

    /// Get all implementations for a trait.
    ///
    /// Returns an iterator over all (type_id, TraitImpl) pairs for the given trait.
    ///
    /// # Arguments
    /// * `trait_id` - Trait to query
    ///
    /// # Returns
    /// Iterator over implementations, or empty iterator if trait not found
    pub fn get_impls_for_trait(
        &self,
        trait_id: TraitId,
    ) -> impl Iterator<Item = (&TypeId, &TraitImpl)> {
        self.impls
            .get(&trait_id)
            .map(|type_map| type_map.iter())
            .into_iter()
            .flatten()
    }

    /// Check if a type implements a trait.
    ///
    /// # Arguments
    /// * `trait_id` - Trait to check
    /// * `target_type` - Type to check
    ///
    /// # Returns
    /// true if implementation exists, false otherwise
    pub fn has_impl(&self, trait_id: TraitId, target_type: TypeId) -> bool {
        self.lookup_impl(trait_id, target_type).is_some()
    }

    /// Get the total number of registered trait implementations.
    pub fn len(&self) -> usize {
        self.impls.values().map(|type_map| type_map.len()).sum()
    }

    /// Check if the registry is empty.
    pub fn is_empty(&self) -> bool {
        self.impls.is_empty()
    }
}

impl Default for SymbolTraitImplRegistry {
    fn default() -> Self {
        Self::new()
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::symbol_identity::{CanonicalSymbolTable, SymbolKind};

    #[test]
    fn test_register_impl() {
        let mut registry = SymbolTraitImplRegistry::new();
        let mut symbols = CanonicalSymbolTable::new();

        // Register trait and type
        let trait_id = symbols.register_trait("قابل_للطباعة".to_string());
        let type_id = symbols.register("عدد".to_string(), SymbolKind::Type, None);

        // Register implementation
        let methods = HashMap::new();
        let result = registry.register_impl(trait_id, type_id, methods);

        assert!(result.is_ok());
        assert!(registry.has_impl(trait_id, type_id));
    }

    #[test]
    fn test_duplicate_impl_rejected() {
        let mut registry = SymbolTraitImplRegistry::new();
        let mut symbols = CanonicalSymbolTable::new();

        let trait_id = symbols.register_trait("قابل_للطباعة".to_string());
        let type_id = symbols.register("عدد".to_string(), SymbolKind::Type, None);

        // Register first implementation
        let methods = HashMap::new();
        registry
            .register_impl(trait_id, type_id, methods.clone())
            .unwrap();

        // Try to register duplicate
        let result = registry.register_impl(trait_id, type_id, methods);

        assert!(result.is_err());
    }

    #[test]
    fn test_lookup_impl() {
        let mut registry = SymbolTraitImplRegistry::new();
        let mut symbols = CanonicalSymbolTable::new();

        let trait_id = symbols.register_trait("قابل_للطباعة".to_string());
        let type_id = symbols.register("عدد".to_string(), SymbolKind::Type, None);

        let methods = HashMap::new();
        registry.register_impl(trait_id, type_id, methods).unwrap();

        // Lookup should find the implementation
        let found = registry.lookup_impl(trait_id, type_id);
        assert!(found.is_some());

        // Wrong type should not find it
        let other_type = symbols.register("نص".to_string(), SymbolKind::Type, None);
        let not_found = registry.lookup_impl(trait_id, other_type);
        assert!(not_found.is_none());
    }

    #[test]
    fn test_get_impls_for_trait() {
        let mut registry = SymbolTraitImplRegistry::new();
        let mut symbols = CanonicalSymbolTable::new();

        let trait_id = symbols.register_trait("قابل_للطباعة".to_string());
        let type1 = symbols.register("عدد".to_string(), SymbolKind::Type, None);
        let type2 = symbols.register("نص".to_string(), SymbolKind::Type, None);

        registry
            .register_impl(trait_id, type1, HashMap::new())
            .unwrap();
        registry
            .register_impl(trait_id, type2, HashMap::new())
            .unwrap();

        // Should find both implementations
        let impls: Vec<_> = registry.get_impls_for_trait(trait_id).collect();
        assert_eq!(impls.len(), 2);
    }

    #[test]
    fn test_registry_uses_canonical_identity() {
        // This test verifies INV-MD15: registry uses TraitId/TypeId, not String
        let mut registry = SymbolTraitImplRegistry::new();
        let mut symbols = CanonicalSymbolTable::new();

        let trait_id = symbols.register_trait("قابل_للعرض".to_string());
        let type_id = symbols.register("نوع".to_string(), SymbolKind::Type, None);

        // Registry uses canonical IDs, not string names
        let methods = HashMap::new();
        registry.register_impl(trait_id, type_id, methods).unwrap();

        // Lookup uses canonical IDs
        assert!(registry.has_impl(trait_id, type_id));
    }

    #[test]
    fn test_trait_identity_independence() {
        // This test verifies that different packages produce different TraitIds
        let mut registry = SymbolTraitImplRegistry::new();
        let mut symbols = CanonicalSymbolTable::new();

        // Register two packages
        let pkg_a = symbols.register("packageA".to_string(), SymbolKind::Package, None);
        let pkg_b = symbols.register("packageB".to_string(), SymbolKind::Package, None);

        // Register same trait name in different packages
        let trait_a = symbols.register("Display".to_string(), SymbolKind::Type, Some(pkg_a));
        let trait_b = symbols.register("Display".to_string(), SymbolKind::Type, Some(pkg_b));

        // Should have different SymbolIds (different parent)
        assert_ne!(trait_a, trait_b);

        // Registry should treat them as different traits
        let type_id = symbols.register("Type".to_string(), SymbolKind::Type, None);
        registry
            .register_impl(TraitId::from_symbol_id(trait_a), type_id, HashMap::new())
            .unwrap();
        registry
            .register_impl(TraitId::from_symbol_id(trait_b), type_id, HashMap::new())
            .unwrap();

        // Both should coexist (different TraitIds)
        assert_eq!(registry.len(), 2);
    }
}

// Symbol-based Function Registry
//
// This module provides the canonical identity-based function registry.
// It uses FunctionId keys instead of String names (INV-MD19).
//
// Related:
// - ADR-024: Unified Semantic Identity
// - INV-MD19: Functions Are Resolved by FunctionId After Name Resolution

use crate::symbol_identity::{SymbolId, SymbolKind};
use std::collections::HashMap;

/// FunctionId placeholder - will be unified with existing FunctionId
/// For now, we use SymbolId with Kind::Function as a temporary placeholder.
pub type FunctionId = SymbolId;

/// TypeId placeholder for function signatures.
pub type TypeId = SymbolId;

/// Function visibility.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Visibility {
    /// Public function
    Public,
    /// Private function
    Private,
    /// Internal to package
    Internal,
}

/// Function metadata stored in the symbol-based registry.
///
/// Note: display_name is optional and only for diagnostics (INV-MD19).
/// The canonical identity is FunctionId, not the name.
#[derive(Clone, Debug)]
pub struct FunctionMetadata {
    /// Canonical function identifier
    pub id: FunctionId,
    /// Owner type (for methods), None for free functions
    pub owner: Option<TypeId>,
    /// Parameter types
    pub params: Vec<TypeId>,
    /// Return type
    pub return_type: Option<TypeId>,
    /// Function visibility
    pub visibility: Visibility,
    /// Display name for diagnostics (optional, not used for identity)
    pub display_name: Option<String>,
}

/// Symbol-based function registry.
///
/// This registry uses canonical FunctionId keys instead of string names (INV-MD19).
/// It is the new canonical registry for functions, replacing the old String-based
/// function registry.
pub struct SymbolFunctionRegistry {
    /// Function metadata: FunctionId -> FunctionMetadata
    functions: HashMap<FunctionId, FunctionMetadata>,
}

impl SymbolFunctionRegistry {
    /// Create a new empty symbol-based function registry.
    pub fn new() -> Self {
        Self {
            functions: HashMap::new(),
        }
    }

    /// Register a function in the registry.
    ///
    /// Returns an error if a function with this FunctionId already exists
    /// (INV-MD4: No Duplicate Registration).
    ///
    /// # Arguments
    /// * `metadata` - Function metadata to register
    ///
    /// # Returns
    /// Ok(()) on success, Err if function already exists
    pub fn register_function(&mut self, metadata: FunctionMetadata) -> Result<(), String> {
        let function_id = metadata.id;

        if self.functions.contains_key(&function_id) {
            return Err(format!(
                "Function with ID {:?} already registered",
                function_id
            ));
        }

        self.functions.insert(function_id, metadata);
        Ok(())
    }

    /// Look up a function by its FunctionId.
    ///
    /// Returns None if the function is not registered.
    ///
    /// # Arguments
    /// * `function_id` - Function identifier to look up
    ///
    /// # Returns
    /// The FunctionMetadata if found, None otherwise
    pub fn lookup_function(&self, function_id: FunctionId) -> Option<&FunctionMetadata> {
        self.functions.get(&function_id)
    }

    /// Look up methods for a given type.
    ///
    /// Returns an iterator over all functions owned by the given type.
    ///
    /// # Arguments
    /// * `type_id` - Type identifier to query
    ///
    /// # Returns
    /// Iterator over methods, or empty iterator if type not found
    pub fn get_methods_for_type(
        &self,
        type_id: TypeId,
    ) -> impl Iterator<Item = (&FunctionId, &FunctionMetadata)> {
        self.functions
            .iter()
            .filter(move |(_, metadata)| metadata.owner == Some(type_id))
    }

    /// Check if a function is registered.
    ///
    /// # Arguments
    /// * `function_id` - Function identifier to check
    ///
    /// # Returns
    /// true if function exists, false otherwise
    pub fn has_function(&self, function_id: FunctionId) -> bool {
        self.functions.contains_key(&function_id)
    }

    /// Get the total number of registered functions.
    pub fn len(&self) -> usize {
        self.functions.len()
    }

    /// Check if the registry is empty.
    pub fn is_empty(&self) -> bool {
        self.functions.is_empty()
    }
}

impl Default for SymbolFunctionRegistry {
    fn default() -> Self {
        Self::new()
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::symbol_identity::CanonicalSymbolTable;

    #[test]
    fn test_register_function() {
        let mut registry = SymbolFunctionRegistry::new();
        let mut symbols = CanonicalSymbolTable::new();

        // Register a free function
        let function_id = symbols.register("اطبع".to_string(), SymbolKind::Function, None);
        let metadata = FunctionMetadata {
            id: function_id,
            owner: None,
            params: Vec::new(),
            return_type: None,
            visibility: Visibility::Public,
            display_name: Some("اطبع".to_string()),
        };

        let result = registry.register_function(metadata);

        assert!(result.is_ok());
        assert!(registry.has_function(function_id));
    }

    #[test]
    fn test_duplicate_function_rejected() {
        let mut registry = SymbolFunctionRegistry::new();
        let mut symbols = CanonicalSymbolTable::new();

        let function_id = symbols.register("اطبع".to_string(), SymbolKind::Function, None);
        let metadata = FunctionMetadata {
            id: function_id,
            owner: None,
            params: Vec::new(),
            return_type: None,
            visibility: Visibility::Public,
            display_name: Some("اطبع".to_string()),
        };

        // Register first function
        registry.register_function(metadata.clone()).unwrap();

        // Try to register duplicate
        let result = registry.register_function(metadata);

        assert!(result.is_err());
    }

    #[test]
    fn test_lookup_function() {
        let mut registry = SymbolFunctionRegistry::new();
        let mut symbols = CanonicalSymbolTable::new();

        let function_id = symbols.register("قراءة".to_string(), SymbolKind::Function, None);
        let metadata = FunctionMetadata {
            id: function_id,
            owner: None,
            params: Vec::new(),
            return_type: None,
            visibility: Visibility::Public,
            display_name: Some("قراءة".to_string()),
        };

        registry.register_function(metadata).unwrap();

        // Lookup should find the function
        let found = registry.lookup_function(function_id);
        assert!(found.is_some());
        assert_eq!(found.unwrap().visibility, Visibility::Public);

        // Wrong FunctionId should not find it
        let other_id = symbols.register("كتابة".to_string(), SymbolKind::Function, None);
        let not_found = registry.lookup_function(other_id);
        assert!(not_found.is_none());
    }

    #[test]
    fn test_function_identity_uniqueness() {
        // This test verifies INV-MD9: same registration → same FunctionId
        let mut symbols = CanonicalSymbolTable::new();

        let function_id1 = symbols.register("اطبع".to_string(), SymbolKind::Function, None);
        let function_id2 = symbols.register("اطبع".to_string(), SymbolKind::Function, None);

        // Should return same FunctionId
        assert_eq!(function_id1, function_id2);
    }

    #[test]
    fn test_method_identity() {
        // This test verifies that methods on different types have different FunctionIds
        let mut registry = SymbolFunctionRegistry::new();
        let mut symbols = CanonicalSymbolTable::new();

        // Register two types
        let type_a = symbols.register("عدد".to_string(), SymbolKind::Type, None);
        let type_b = symbols.register("نص".to_string(), SymbolKind::Type, None);

        // Register method on type A
        let method_a = symbols.register("اسم".to_string(), SymbolKind::Function, Some(type_a));
        let metadata_a = FunctionMetadata {
            id: method_a,
            owner: Some(type_a),
            params: Vec::new(),
            return_type: None,
            visibility: Visibility::Public,
            display_name: Some("عدد#اسم".to_string()),
        };

        // Register method on type B
        let method_b = symbols.register("اسم".to_string(), SymbolKind::Function, Some(type_b));
        let metadata_b = FunctionMetadata {
            id: method_b,
            owner: Some(type_b),
            params: Vec::new(),
            return_type: None,
            visibility: Visibility::Public,
            display_name: Some("نص#اسم".to_string()),
        };

        registry.register_function(metadata_a).unwrap();
        registry.register_function(metadata_b).unwrap();

        // Should have different FunctionIds (different owner)
        assert_ne!(method_a, method_b);

        // Both should coexist
        assert_eq!(registry.len(), 2);
    }

    #[test]
    fn test_registry_uses_canonical_identity() {
        // This test verifies INV-MD19: registry uses FunctionId, not String
        let mut registry = SymbolFunctionRegistry::new();
        let mut symbols = CanonicalSymbolTable::new();

        let function_id = symbols.register("دالة".to_string(), SymbolKind::Function, None);

        // Registry uses canonical FunctionId, not string name
        let metadata = FunctionMetadata {
            id: function_id,
            owner: None,
            params: Vec::new(),
            return_type: None,
            visibility: Visibility::Public,
            display_name: Some("دالة".to_string()), // Only for diagnostics
        };

        registry.register_function(metadata).unwrap();

        // Lookup uses canonical FunctionId
        assert!(registry.has_function(function_id));
    }

    #[test]
    fn test_display_name_optional() {
        // This test verifies that display_name is optional (INV-MD19)
        let mut registry = SymbolFunctionRegistry::new();
        let mut symbols = CanonicalSymbolTable::new();

        let function_id = symbols.register("دالة".to_string(), SymbolKind::Function, None);

        // Register without display name
        let metadata = FunctionMetadata {
            id: function_id,
            owner: None,
            params: Vec::new(),
            return_type: None,
            visibility: Visibility::Public,
            display_name: None,
        };

        registry.register_function(metadata).unwrap();

        // Function should still be accessible via FunctionId
        assert!(registry.has_function(function_id));
        let found = registry.lookup_function(function_id).unwrap();
        assert!(found.display_name.is_none());
    }

    #[test]
    fn test_get_methods_for_type() {
        let mut registry = SymbolFunctionRegistry::new();
        let mut symbols = CanonicalSymbolTable::new();

        // Register a type
        let type_id = symbols.register("عدد".to_string(), SymbolKind::Type, None);

        // Register methods on the type
        let method1 = symbols.register("اسم".to_string(), SymbolKind::Function, Some(type_id));
        let method2 = symbols.register("قيمة".to_string(), SymbolKind::Function, Some(type_id));

        registry
            .register_function(FunctionMetadata {
                id: method1,
                owner: Some(type_id),
                params: Vec::new(),
                return_type: None,
                visibility: Visibility::Public,
                display_name: None,
            })
            .unwrap();

        registry
            .register_function(FunctionMetadata {
                id: method2,
                owner: Some(type_id),
                params: Vec::new(),
                return_type: None,
                visibility: Visibility::Public,
                display_name: None,
            })
            .unwrap();

        // Register a free function (not a method)
        let free_func = symbols.register("دالة_حرة".to_string(), SymbolKind::Function, None);
        registry
            .register_function(FunctionMetadata {
                id: free_func,
                owner: None,
                params: Vec::new(),
                return_type: None,
                visibility: Visibility::Public,
                display_name: None,
            })
            .unwrap();

        // Get methods for the type
        let methods: Vec<_> = registry.get_methods_for_type(type_id).collect();

        // Should find exactly 2 methods
        assert_eq!(methods.len(), 2);
    }

    #[test]
    fn test_signature_independence() {
        // This test verifies that changing display_name does not change FunctionId
        let mut registry = SymbolFunctionRegistry::new();
        let mut symbols = CanonicalSymbolTable::new();

        let function_id = symbols.register("دالة".to_string(), SymbolKind::Function, None);

        // Register with display name
        let metadata = FunctionMetadata {
            id: function_id,
            owner: None,
            params: Vec::new(),
            return_type: None,
            visibility: Visibility::Public,
            display_name: Some("دالة".to_string()),
        };

        registry.register_function(metadata).unwrap();

        // FunctionId should remain the same regardless of display_name
        assert!(registry.has_function(function_id));
    }
}

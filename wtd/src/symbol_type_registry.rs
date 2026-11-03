// Symbol-based Type Registry
//
// This module provides the canonical identity-based type registry.
// It uses TypeId keys instead of String names (INV-MD17).
//
// Related:
// - ADR-024: Unified Semantic Identity
// - INV-MD17: Type Resolution Uses TypeId Only After Resolution

use crate::symbol_identity::{SymbolId, SymbolKind};
use std::collections::HashMap;

/// TypeId placeholder - will be unified with existing TypeId from mir::TypeId
/// For now, we use SymbolId with Kind::Type as a temporary placeholder.
pub type TypeId = SymbolId;

/// Field identifier within a type.
pub type FieldId = SymbolId;

/// Type kind classification.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum TypeKind {
    /// Primitive type (e.g., Number, Boolean)
    Primitive,
    /// Struct type
    Struct,
    /// Enum type
    Enum,
    /// Function type
    Function,
    /// Array type
    Array,
    /// Trait object type
    TraitObject,
}

/// Type metadata stored in the symbol-based registry.
///
/// Note: display_name is optional and only for diagnostics (INV-MD17).
/// The canonical identity is TypeId, not the name.
#[derive(Clone, Debug)]
pub struct TypeMetadata {
    /// Canonical type identifier
    pub id: TypeId,
    /// Type kind
    pub kind: TypeKind,
    /// Field identifiers (for structs/enums)
    pub fields: Vec<FieldId>,
    /// Display name for diagnostics (optional, not used for identity)
    pub display_name: Option<String>,
}

/// Symbol-based type registry.
///
/// This registry uses canonical TypeId keys instead of string names (INV-MD17).
/// It is the new canonical registry for types, replacing the old String-based
/// type registry.
pub struct SymbolTypeRegistry {
    /// Type metadata: TypeId -> TypeMetadata
    types: HashMap<TypeId, TypeMetadata>,
}

impl SymbolTypeRegistry {
    /// Create a new empty symbol-based type registry.
    pub fn new() -> Self {
        Self {
            types: HashMap::new(),
        }
    }

    /// Register a type in the registry.
    ///
    /// Returns an error if a type with this TypeId already exists
    /// (INV-MD4: No Duplicate Registration).
    ///
    /// # Arguments
    /// * `metadata` - Type metadata to register
    ///
    /// # Returns
    /// Ok(()) on success, Err if type already exists
    pub fn register_type(&mut self, metadata: TypeMetadata) -> Result<(), String> {
        let type_id = metadata.id;

        if self.types.contains_key(&type_id) {
            return Err(format!("Type with ID {:?} already registered", type_id));
        }

        self.types.insert(type_id, metadata);
        Ok(())
    }

    /// Look up a type by its TypeId.
    ///
    /// Returns None if the type is not registered.
    ///
    /// # Arguments
    /// * `type_id` - Type identifier to look up
    ///
    /// # Returns
    /// The TypeMetadata if found, None otherwise
    pub fn lookup_type(&self, type_id: TypeId) -> Option<&TypeMetadata> {
        self.types.get(&type_id)
    }

    /// Get the type kind for a given TypeId.
    ///
    /// Returns None if the type is not registered.
    pub fn get_type_kind(&self, type_id: TypeId) -> Option<TypeKind> {
        self.types
            .get(&type_id)
            .map(|metadata| metadata.kind.clone())
    }

    /// Check if a type is registered.
    ///
    /// # Arguments
    /// * `type_id` - Type identifier to check
    ///
    /// # Returns
    /// true if type exists, false otherwise
    pub fn has_type(&self, type_id: TypeId) -> bool {
        self.types.contains_key(&type_id)
    }

    /// Get the total number of registered types.
    pub fn len(&self) -> usize {
        self.types.len()
    }

    /// Check if the registry is empty.
    pub fn is_empty(&self) -> bool {
        self.types.is_empty()
    }
}

impl Default for SymbolTypeRegistry {
    fn default() -> Self {
        Self::new()
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::symbol_identity::CanonicalSymbolTable;

    #[test]
    fn test_register_type() {
        let mut registry = SymbolTypeRegistry::new();
        let mut symbols = CanonicalSymbolTable::new();

        // Register a type
        let type_id = symbols.register("عدد".to_string(), SymbolKind::Type, None);
        let metadata = TypeMetadata {
            id: type_id,
            kind: TypeKind::Primitive,
            fields: Vec::new(),
            display_name: Some("عدد".to_string()),
        };

        let result = registry.register_type(metadata);

        assert!(result.is_ok());
        assert!(registry.has_type(type_id));
    }

    #[test]
    fn test_duplicate_type_rejected() {
        let mut registry = SymbolTypeRegistry::new();
        let mut symbols = CanonicalSymbolTable::new();

        let type_id = symbols.register("عدد".to_string(), SymbolKind::Type, None);
        let metadata = TypeMetadata {
            id: type_id,
            kind: TypeKind::Primitive,
            fields: Vec::new(),
            display_name: Some("عدد".to_string()),
        };

        // Register first type
        registry.register_type(metadata.clone()).unwrap();

        // Try to register duplicate
        let result = registry.register_type(metadata);

        assert!(result.is_err());
    }

    #[test]
    fn test_lookup_type() {
        let mut registry = SymbolTypeRegistry::new();
        let mut symbols = CanonicalSymbolTable::new();

        let type_id = symbols.register("قائمة".to_string(), SymbolKind::Type, None);
        let metadata = TypeMetadata {
            id: type_id,
            kind: TypeKind::Struct,
            fields: Vec::new(),
            display_name: Some("قائمة".to_string()),
        };

        registry.register_type(metadata).unwrap();

        // Lookup should find the type
        let found = registry.lookup_type(type_id);
        assert!(found.is_some());
        assert_eq!(found.unwrap().kind, TypeKind::Struct);

        // Wrong TypeId should not find it
        let other_id = symbols.register("خريطة".to_string(), SymbolKind::Type, None);
        let not_found = registry.lookup_type(other_id);
        assert!(not_found.is_none());
    }

    #[test]
    fn test_type_identity_uniqueness() {
        // This test verifies INV-MD9: same registration → same TypeId
        let mut symbols = CanonicalSymbolTable::new();

        let type_id1 = symbols.register("عدد".to_string(), SymbolKind::Type, None);
        let type_id2 = symbols.register("عدد".to_string(), SymbolKind::Type, None);

        // Should return same TypeId
        assert_eq!(type_id1, type_id2);
    }

    #[test]
    fn test_package_isolation() {
        // This test verifies that different packages produce different TypeIds
        let mut symbols = CanonicalSymbolTable::new();

        // Register two packages
        let pkg_a = symbols.register("packageA".to_string(), SymbolKind::Package, None);
        let pkg_b = symbols.register("packageB".to_string(), SymbolKind::Package, None);

        // Register same type name in different packages
        let type_a = symbols.register("List".to_string(), SymbolKind::Type, Some(pkg_a));
        let type_b = symbols.register("List".to_string(), SymbolKind::Type, Some(pkg_b));

        // Should have different TypeIds (different parent)
        assert_ne!(type_a, type_b);
    }

    #[test]
    fn test_registry_uses_canonical_identity() {
        // This test verifies INV-MD17: registry uses TypeId, not String
        let mut registry = SymbolTypeRegistry::new();
        let mut symbols = CanonicalSymbolTable::new();

        let type_id = symbols.register("نوع".to_string(), SymbolKind::Type, None);

        // Registry uses canonical TypeId, not string name
        let metadata = TypeMetadata {
            id: type_id,
            kind: TypeKind::Struct,
            fields: Vec::new(),
            display_name: Some("نوع".to_string()), // Only for diagnostics
        };

        registry.register_type(metadata).unwrap();

        // Lookup uses canonical TypeId
        assert!(registry.has_type(type_id));
    }

    #[test]
    fn test_display_name_optional() {
        // This test verifies that display_name is optional (INV-MD17)
        let mut registry = SymbolTypeRegistry::new();
        let mut symbols = CanonicalSymbolTable::new();

        let type_id = symbols.register("نوع".to_string(), SymbolKind::Type, None);

        // Register without display name
        let metadata = TypeMetadata {
            id: type_id,
            kind: TypeKind::Primitive,
            fields: Vec::new(),
            display_name: None,
        };

        registry.register_type(metadata).unwrap();

        // Type should still be accessible via TypeId
        assert!(registry.has_type(type_id));
        let found = registry.lookup_type(type_id).unwrap();
        assert!(found.display_name.is_none());
    }

    #[test]
    fn test_type_kind_classification() {
        let mut registry = SymbolTypeRegistry::new();
        let mut symbols = CanonicalSymbolTable::new();

        // Register different type kinds
        let primitive_id = symbols.register("عدد".to_string(), SymbolKind::Type, None);
        let struct_id = symbols.register("قائمة".to_string(), SymbolKind::Type, None);
        let enum_id = symbols.register("خيار".to_string(), SymbolKind::Type, None);

        registry
            .register_type(TypeMetadata {
                id: primitive_id,
                kind: TypeKind::Primitive,
                fields: Vec::new(),
                display_name: None,
            })
            .unwrap();

        registry
            .register_type(TypeMetadata {
                id: struct_id,
                kind: TypeKind::Struct,
                fields: Vec::new(),
                display_name: None,
            })
            .unwrap();

        registry
            .register_type(TypeMetadata {
                id: enum_id,
                kind: TypeKind::Enum,
                fields: Vec::new(),
                display_name: None,
            })
            .unwrap();

        // Verify type kinds
        assert_eq!(
            registry.get_type_kind(primitive_id),
            Some(TypeKind::Primitive)
        );
        assert_eq!(registry.get_type_kind(struct_id), Some(TypeKind::Struct));
        assert_eq!(registry.get_type_kind(enum_id), Some(TypeKind::Enum));
    }
}

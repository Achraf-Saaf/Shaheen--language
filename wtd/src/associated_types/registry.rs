// Associated Type Registry
// Registry for associated type declarations and implementations

use crate::associated_types::definitions::{
    AssociatedTypeDecl, AssociatedTypeImpl, TraitBound,
};
use std::collections::HashMap;

/// Registry for associated type declarations and implementations
pub struct AssociatedTypeRegistry {
    // trait_name -> associated_type_name -> declaration
    declarations: HashMap<String, HashMap<String, AssociatedTypeDecl>>,
    // (trait_name, impl_type, assoc_name) -> implementation
    implementations: HashMap<(String, String, String), AssociatedTypeImpl>,
}

impl AssociatedTypeRegistry {
    /// Create a new associated type registry
    pub fn new() -> Self {
        Self {
            declarations: HashMap::new(),
            implementations: HashMap::new(),
        }
    }
    
    /// Register an associated type declaration
    pub fn register_declaration(&mut self, trait_name: String, decl: AssociatedTypeDecl) {
        self.declarations
            .entry(trait_name)
            .or_insert_with(HashMap::new)
            .insert(decl.name.clone(), decl);
    }
    
    /// Register an associated type implementation
    pub fn register_implementation(&mut self, impl_def: AssociatedTypeImpl) {
        let key = (
            impl_def.trait_name.clone(),
            impl_def.impl_type.clone(),
            impl_def.assoc_name.clone(),
        );
        self.implementations.insert(key, impl_def);
    }
    
    /// Get associated type declaration for a trait
    pub fn get_declaration(&self, trait_name: &str, assoc_name: &str) -> Option<&AssociatedTypeDecl> {
        self.declarations
            .get(trait_name)
            .and_then(|map| map.get(assoc_name))
    }
    
    /// Get all associated type declarations for a trait
    pub fn get_declarations(&self, trait_name: &str) -> Vec<&AssociatedTypeDecl> {
        self.declarations
            .get(trait_name)
            .map(|map| map.values().collect())
            .unwrap_or_default()
    }
    
    /// Get associated type implementation
    pub fn get_implementation(
        &self,
        trait_name: &str,
        impl_type: &str,
        assoc_name: &str,
    ) -> Option<&AssociatedTypeImpl> {
        let key = (trait_name.to_string(), impl_type.to_string(), assoc_name.to_string());
        self.implementations.get(&key)
    }
    
    /// Check if an associated type is declared
    pub fn has_declaration(&self, trait_name: &str, assoc_name: &str) -> bool {
        self.get_declaration(trait_name, assoc_name).is_some()
    }
    
    /// Check if an associated type is implemented
    pub fn has_implementation(
        &self,
        trait_name: &str,
        impl_type: &str,
        assoc_name: &str,
    ) -> bool {
        self.get_implementation(trait_name, impl_type, assoc_name).is_some()
    }
    
    /// Get all traits with associated types
    pub fn get_traits_with_associated_types(&self) -> Vec<String> {
        self.declarations.keys().cloned().collect()
    }
    
    /// Get all associated type names for a trait
    pub fn get_associated_type_names(&self, trait_name: &str) -> Vec<String> {
        self.declarations
            .get(trait_name)
            .map(|map| map.keys().cloned().collect())
            .unwrap_or_default()
    }
    
    /// Clear the registry
    pub fn clear(&mut self) {
        self.declarations.clear();
        self.implementations.clear();
    }
    
    /// Get declaration count
    pub fn declaration_count(&self) -> usize {
        self.declarations.values().map(|map| map.len()).sum()
    }
    
    /// Get implementation count
    pub fn implementation_count(&self) -> usize {
        self.implementations.len()
    }
}

impl Default for AssociatedTypeRegistry {
    fn default() -> Self {
        Self::new()
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::semantic::ShahinType;
    
    #[test]
    fn test_registry_creation() {
        let registry = AssociatedTypeRegistry::new();
        assert_eq!(registry.declaration_count(), 0);
        assert_eq!(registry.implementation_count(), 0);
    }
    
    #[test]
    fn test_register_declaration() {
        let mut registry = AssociatedTypeRegistry::new();
        let decl = AssociatedTypeDecl::new(
            "Item".to_string(),
            vec![],
            Some(ShahinType::Number),
            crate::associated_types::definitions::Span::new(0, 0, 10),
        );
        registry.register_declaration("Iterator".to_string(), decl);
        assert_eq!(registry.declaration_count(), 1);
    }
    
    #[test]
    fn test_get_declaration() {
        let mut registry = AssociatedTypeRegistry::new();
        let decl = AssociatedTypeDecl::new(
            "Item".to_string(),
            vec![],
            Some(ShahinType::Number),
            crate::associated_types::definitions::Span::new(0, 0, 10),
        );
        registry.register_declaration("Iterator".to_string(), decl.clone());
        
        let retrieved = registry.get_declaration("Iterator", "Item");
        assert!(retrieved.is_some());
        assert_eq!(retrieved.unwrap().name, "Item");
    }
    
    #[test]
    fn test_register_implementation() {
        let mut registry = AssociatedTypeRegistry::new();
        let impl_def = AssociatedTypeImpl::new(
            "Iterator".to_string(),
            "Vec".to_string(),
            "Item".to_string(),
            ShahinType::Number,
            crate::associated_types::definitions::Span::new(0, 0, 20),
        );
        registry.register_implementation(impl_def);
        assert_eq!(registry.implementation_count(), 1);
    }
    
    #[test]
    fn test_get_implementation() {
        let mut registry = AssociatedTypeRegistry::new();
        let impl_def = AssociatedTypeImpl::new(
            "Iterator".to_string(),
            "Vec".to_string(),
            "Item".to_string(),
            ShahinType::Number,
            crate::associated_types::definitions::Span::new(0, 0, 20),
        );
        registry.register_implementation(impl_def.clone());
        
        let retrieved = registry.get_implementation("Iterator", "Vec", "Item");
        assert!(retrieved.is_some());
        assert_eq!(retrieved.unwrap().assoc_name, "Item");
    }
    
    #[test]
    fn test_has_declaration() {
        let mut registry = AssociatedTypeRegistry::new();
        let decl = AssociatedTypeDecl::new(
            "Item".to_string(),
            vec![],
            None,
            crate::associated_types::definitions::Span::new(0, 0, 10),
        );
        registry.register_declaration("Iterator".to_string(), decl);
        
        assert!(registry.has_declaration("Iterator", "Item"));
        assert!(!registry.has_declaration("Iterator", "Value"));
    }
    
    #[test]
    fn test_has_implementation() {
        let mut registry = AssociatedTypeRegistry::new();
        let impl_def = AssociatedTypeImpl::new(
            "Iterator".to_string(),
            "Vec".to_string(),
            "Item".to_string(),
            ShahinType::Number,
            crate::associated_types::definitions::Span::new(0, 0, 20),
        );
        registry.register_implementation(impl_def);
        
        assert!(registry.has_implementation("Iterator", "Vec", "Item"));
        assert!(!registry.has_implementation("Iterator", "Vec", "Value"));
    }
    
    #[test]
    fn test_get_declarations() {
        let mut registry = AssociatedTypeRegistry::new();
        let decl1 = AssociatedTypeDecl::new(
            "Item".to_string(),
            vec![],
            None,
            crate::associated_types::definitions::Span::new(0, 0, 10),
        );
        let decl2 = AssociatedTypeDecl::new(
            "Value".to_string(),
            vec![],
            None,
            crate::associated_types::definitions::Span::new(0, 0, 20),
        );
        registry.register_declaration("Iterator".to_string(), decl1);
        registry.register_declaration("Iterator".to_string(), decl2);
        
        let decls = registry.get_declarations("Iterator");
        assert_eq!(decls.len(), 2);
    }
    
    #[test]
    fn test_get_associated_type_names() {
        let mut registry = AssociatedTypeRegistry::new();
        let decl1 = AssociatedTypeDecl::new(
            "Item".to_string(),
            vec![],
            None,
            crate::associated_types::definitions::Span::new(0, 0, 10),
        );
        let decl2 = AssociatedTypeDecl::new(
            "Value".to_string(),
            vec![],
            None,
            crate::associated_types::definitions::Span::new(0, 0, 20),
        );
        registry.register_declaration("Iterator".to_string(), decl1);
        registry.register_declaration("Iterator".to_string(), decl2);
        
        let names = registry.get_associated_type_names("Iterator");
        assert_eq!(names.len(), 2);
    }
    
    #[test]
    fn test_clear() {
        let mut registry = AssociatedTypeRegistry::new();
        let decl = AssociatedTypeDecl::new(
            "Item".to_string(),
            vec![],
            None,
            crate::associated_types::definitions::Span::new(0, 0, 10),
        );
        registry.register_declaration("Iterator".to_string(), decl);
        
        let impl_def = AssociatedTypeImpl::new(
            "Iterator".to_string(),
            "Vec".to_string(),
            "Item".to_string(),
            ShahinType::Number,
            crate::associated_types::definitions::Span::new(0, 0, 20),
        );
        registry.register_implementation(impl_def);
        
        assert_eq!(registry.declaration_count(), 1);
        assert_eq!(registry.implementation_count(), 1);
        
        registry.clear();
        
        assert_eq!(registry.declaration_count(), 0);
        assert_eq!(registry.implementation_count(), 0);
    }
}

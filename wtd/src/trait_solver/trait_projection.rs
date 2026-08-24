// Trait Projection for Trait Solver
// Resolves associated type projections

use crate::trait_solver::error::{
    TraitError, TraitRef, AssociatedType,
};
use crate::semantic_arena::SemanticArena;
use crate::type_id::CompilerTypeId;
use std::collections::HashMap;

/// Trait projection resolver
pub struct TraitProjection {
    arena: SemanticArena,
    projection_cache: HashMap<String, CompilerTypeId>,
    // Simple associated type registry (for now)
    assoc_type_registry: HashMap<String, HashMap<String, String>>, // trait_name -> assoc_name -> type
}

impl TraitProjection {
    /// Create a new trait projection resolver
    pub fn new(arena: SemanticArena) -> Self {
        Self {
            arena,
            projection_cache: HashMap::new(),
            assoc_type_registry: Self::build_default_registry(),
        }
    }
    
    /// Build default associated type registry
    fn build_default_registry() -> HashMap<String, HashMap<String, String>> {
        let mut registry = HashMap::new();
        
        // Iterator trait
        let mut iterator_assoc = HashMap::new();
        iterator_assoc.insert("Item".to_string(), "T".to_string());
        registry.insert("Iterator".to_string(), iterator_assoc);
        
        // IntoIterator trait
        let mut into_iterator_assoc = HashMap::new();
        into_iterator_assoc.insert("Item".to_string(), "T".to_string());
        registry.insert("IntoIterator".to_string(), into_iterator_assoc);
        
        registry
    }
    
    /// Resolve an associated type projection
    pub fn project(&mut self, trait_ref: &TraitRef, assoc_name: &str) -> Result<CompilerTypeId, TraitError> {
        let key = format!("{}::{}::{}", trait_ref.trait_name, 
            trait_ref.params.join(","), assoc_name);
        
        // Check cache first
        if let Some(cached) = self.projection_cache.get(&key) {
            return Ok(*cached);
        }
        
        // Check if the associated type exists
        if let Some(assoc_types) = self.assoc_type_registry.get(&trait_ref.trait_name) {
            if let Some(type_name) = assoc_types.get(assoc_name) {
                // In a real implementation, this would resolve the type using SemanticArena
                // For now, we'll use a simple hash-based approach
                let type_id = self.resolve_type_name(type_name);
                self.projection_cache.insert(key, type_id);
                return Ok(type_id);
            }
        }
        
        Err(TraitError::ProjectionNotFound {
            trait_name: trait_ref.trait_name.clone(),
            assoc_name: assoc_name.to_string(),
        })
    }
    
    /// Normalize an associated type projection
    pub fn normalize_projection(&mut self, assoc_type: &AssociatedType) -> Result<CompilerTypeId, TraitError> {
        let trait_ref = TraitRef::new(assoc_type.trait_name.clone(), Vec::new());
        self.project(&trait_ref, &assoc_type.assoc_name)
    }
    
    /// Resolve a type name to a TypeId
    fn resolve_type_name(&self, type_name: &str) -> CompilerTypeId {
        // In a real implementation, this would use SemanticArena's type registration
        // For now, we'll use a simple hash-based approach
        use std::collections::hash_map::DefaultHasher;
        use std::hash::{Hash, Hasher};
        
        let mut hasher = DefaultHasher::new();
        type_name.hash(&mut hasher);
        let hash = hasher.finish();
        
        crate::type_id::make_compiler_type_id(hash as usize)
    }
    
    /// Register an associated type
    pub fn register_assoc_type(&mut self, trait_name: String, assoc_name: String, type_name: String) {
        self.assoc_type_registry
            .entry(trait_name)
            .or_insert_with(HashMap::new)
            .insert(assoc_name, type_name);
    }
    
    /// Clear the projection cache
    pub fn clear_cache(&mut self) {
        self.projection_cache.clear();
    }
    
    /// Get cache size
    pub fn cache_size(&self) -> usize {
        self.projection_cache.len()
    }
}

impl Default for TraitProjection {
    fn default() -> Self {
        Self::new(SemanticArena::new())
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    
    #[test]
    fn test_projection_resolution() {
        let arena = SemanticArena::new();
        let mut projector = TraitProjection::new(arena);
        let trait_ref = TraitRef::new("Iterator".to_string(), vec!["T".to_string()]);
        let result = projector.project(&trait_ref, "Item");
        assert!(result.is_ok());
    }
    
    #[test]
    fn test_projection_not_found() {
        let arena = SemanticArena::new();
        let mut projector = TraitProjection::new(arena);
        let trait_ref = TraitRef::new("UnknownTrait".to_string(), vec!["T".to_string()]);
        let result = projector.project(&trait_ref, "UnknownAssoc");
        assert!(result.is_err());
        match result.unwrap_err() {
            TraitError::ProjectionNotFound { trait_name, assoc_name } => {
                assert_eq!(trait_name, "UnknownTrait");
                assert_eq!(assoc_name, "UnknownAssoc");
            }
            _ => panic!("Expected ProjectionNotFound error"),
        }
    }
    
    #[test]
    fn test_projection_normalization() {
        let arena = SemanticArena::new();
        let mut projector = TraitProjection::new(arena);
        let assoc_type = AssociatedType::new("Iterator".to_string(), "Item".to_string(), "Vec".to_string());
        let result = projector.normalize_projection(&assoc_type);
        assert!(result.is_ok());
    }
    
    #[test]
    fn test_projection_caching() {
        let arena = SemanticArena::new();
        let mut projector = TraitProjection::new(arena);
        let trait_ref = TraitRef::new("Iterator".to_string(), vec!["T".to_string()]);
        
        // First projection
        let result1 = projector.project(&trait_ref, "Item");
        assert!(result1.is_ok());
        
        // Second projection (should use cache)
        let result2 = projector.project(&trait_ref, "Item");
        assert!(result2.is_ok());
        
        // Results should be identical
        assert_eq!(result1.unwrap(), result2.unwrap());
    }
    
    #[test]
    fn test_clear_cache() {
        let arena = SemanticArena::new();
        let mut projector = TraitProjection::new(arena);
        let trait_ref = TraitRef::new("Iterator".to_string(), vec!["T".to_string()]);
        
        projector.project(&trait_ref, "Item").unwrap();
        assert_eq!(projector.cache_size(), 1);
        
        projector.clear_cache();
        assert_eq!(projector.cache_size(), 0);
    }
    
    #[test]
    fn test_register_assoc_type() {
        let arena = SemanticArena::new();
        let mut projector = TraitProjection::new(arena);
        
        projector.register_assoc_type("CustomTrait".to_string(), "CustomAssoc".to_string(), "CustomType".to_string());
        
        let trait_ref = TraitRef::new("CustomTrait".to_string(), vec!["T".to_string()]);
        let result = projector.project(&trait_ref, "CustomAssoc");
        assert!(result.is_ok());
    }
    
    #[test]
    fn test_multiple_assoc_types() {
        let arena = SemanticArena::new();
        let mut projector = TraitProjection::new(arena);
        
        projector.register_assoc_type("MultiTrait".to_string(), "Assoc1".to_string(), "Type1".to_string());
        projector.register_assoc_type("MultiTrait".to_string(), "Assoc2".to_string(), "Type2".to_string());
        
        let trait_ref = TraitRef::new("MultiTrait".to_string(), vec!["T".to_string()]);
        
        let result1 = projector.project(&trait_ref, "Assoc1");
        let result2 = projector.project(&trait_ref, "Assoc2");
        
        assert!(result1.is_ok());
        assert!(result2.is_ok());
    }
}

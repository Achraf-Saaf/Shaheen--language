// Associated Type Resolver
// Resolves associated types to their concrete implementations

use crate::associated_types::{
    AssociatedTypeDecl, AssociatedTypeImpl, AssociatedTypeRegistry,
};
use crate::semantic::ShahinType;
use crate::type_id::CompilerTypeId;
use crate::trait_solver::{TraitProjection, Normalizer};
use crate::semantic_arena::SemanticArena;
use std::collections::HashMap;

/// Associated type resolver
pub struct AssociatedTypeResolver {
    registry: AssociatedTypeRegistry,
    projection_cache: HashMap<String, CompilerTypeId>,
    arena: SemanticArena,
    trait_projection: TraitProjection,
    normalizer: Normalizer,
}

impl AssociatedTypeResolver {
    /// Create a new associated type resolver
    pub fn new(registry: AssociatedTypeRegistry) -> Self {
        let arena1 = SemanticArena::new();
        let arena2 = SemanticArena::new();
        let arena3 = SemanticArena::new();
        let trait_projection = TraitProjection::new(arena1);
        let normalizer = Normalizer::new(arena2);
        
        Self {
            registry,
            projection_cache: HashMap::new(),
            arena: arena3,
            trait_projection,
            normalizer,
        }
    }
    
    /// Resolve an associated type to its concrete type
    pub fn resolve(
        &mut self,
        trait_name: &str,
        impl_type: &str,
        assoc_name: &str,
    ) -> Result<CompilerTypeId, AssociatedTypeError> {
        let key = format!("{}::{}::{}", trait_name, impl_type, assoc_name);
        
        // Check cache first
        if let Some(cached) = self.projection_cache.get(&key) {
            return Ok(*cached);
        }
        
        // Check if the associated type is declared
        let decl = self.registry.get_declaration(trait_name, assoc_name)
            .ok_or(AssociatedTypeError::NotDeclared {
                trait_name: trait_name.to_string(),
                assoc_name: assoc_name.to_string(),
            })?;
        
        // Use implementation if available, otherwise use default type
        let concrete_type = if let Some(impl_def) = self.registry.get_implementation(trait_name, impl_type, assoc_name) {
            impl_def.concrete_type.clone()
        } else if let Some(default_type) = decl.get_default() {
            default_type.clone()
        } else {
            return Err(AssociatedTypeError::NotImplemented {
                trait_name: trait_name.to_string(),
                impl_type: impl_type.to_string(),
                assoc_name: assoc_name.to_string(),
            });
        };
        
        // Normalize the concrete type
        let normalized = self.normalizer.normalize_type(&concrete_type)
            .map_err(|e| AssociatedTypeError::NormalizationError(e.to_string()))?;
        
        // Convert to TypeId (simplified for now)
        let type_id = self.type_to_typeid(&normalized);
        
        // Cache the result
        self.projection_cache.insert(key, type_id);
        
        Ok(type_id)
    }
    
    /// Resolve using trait projection (integration with Phase 2)
    pub fn resolve_with_projection(
        &mut self,
        trait_name: &str,
        impl_type: &str,
        assoc_name: &str,
    ) -> Result<CompilerTypeId, AssociatedTypeError> {
        let key = format!("proj::{}::{}::{}", trait_name, impl_type, assoc_name);
        
        // Check cache first
        if let Some(cached) = self.projection_cache.get(&key) {
            return Ok(*cached);
        }
        
        // Use trait projection from Phase 2
        let trait_ref = crate::trait_solver::TraitRef::new(
            trait_name.to_string(),
            vec![impl_type.to_string()],
        );
        
        let type_id = self.trait_projection.project(&trait_ref, assoc_name)
            .map_err(|e| AssociatedTypeError::ProjectionError(e.to_string()))?;
        
        // Cache the result
        self.projection_cache.insert(key, type_id);
        
        Ok(type_id)
    }
    
    /// Convert ShahinType to TypeId (simplified)
    fn type_to_typeid(&self, ty: &ShahinType) -> CompilerTypeId {
        use std::collections::hash_map::DefaultHasher;
        use std::hash::{Hash, Hasher};
        
        let mut hasher = DefaultHasher::new();
        match ty {
            ShahinType::Number => "Number".hash(&mut hasher),
            ShahinType::Float => "Float".hash(&mut hasher),
            ShahinType::Int32 => "Int32".hash(&mut hasher),
            ShahinType::Int64 => "Int64".hash(&mut hasher),
            ShahinType::Float32 => "Float32".hash(&mut hasher),
            ShahinType::Float64 => "Float64".hash(&mut hasher),
            ShahinType::Boolean => "Boolean".hash(&mut hasher),
            ShahinType::Char => "Char".hash(&mut hasher),
            ShahinType::Byte => "Byte".hash(&mut hasher),
            ShahinType::Str => "Str".hash(&mut hasher),
            ShahinType::Void => "Void".hash(&mut hasher),
            ShahinType::Generic(name, _) => name.hash(&mut hasher),
            ShahinType::Struct(name, _) => name.hash(&mut hasher),
            ShahinType::Enum(name, _) => name.hash(&mut hasher),
            _ => "Unknown".hash(&mut hasher),
        }
        
        crate::type_id::make_compiler_type_id(hasher.finish() as usize)
    }
    
    /// Clear the projection cache
    pub fn clear_cache(&mut self) {
        self.projection_cache.clear();
    }
    
    /// Get cache size
    pub fn cache_size(&self) -> usize {
        self.projection_cache.len()
    }
    
    /// Get the registry
    pub fn registry(&self) -> &AssociatedTypeRegistry {
        &self.registry
    }
}

/// Associated type error
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum AssociatedTypeError {
    NotDeclared {
        trait_name: String,
        assoc_name: String,
    },
    NotImplemented {
        trait_name: String,
        impl_type: String,
        assoc_name: String,
    },
    ProjectionError(String),
    NormalizationError(String),
}

impl std::fmt::Display for AssociatedTypeError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            AssociatedTypeError::NotDeclared { trait_name, assoc_name } => {
                write!(f, "Associated type '{}' not declared in trait '{}'", assoc_name, trait_name)
            }
            AssociatedTypeError::NotImplemented { trait_name, impl_type, assoc_name } => {
                write!(f, "Associated type '{}' not implemented for '{}' in trait '{}'", 
                    assoc_name, impl_type, trait_name)
            }
            AssociatedTypeError::ProjectionError(msg) => {
                write!(f, "Projection error: {}", msg)
            }
            AssociatedTypeError::NormalizationError(msg) => {
                write!(f, "Normalization error: {}", msg)
            }
        }
    }
}

impl std::error::Error for AssociatedTypeError {}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::associated_types::definitions::Span;
    
    #[test]
    fn test_resolver_creation() {
        let registry = AssociatedTypeRegistry::new();
        let resolver = AssociatedTypeResolver::new(registry);
        assert_eq!(resolver.cache_size(), 0);
    }
    
    #[test]
    fn test_resolve_with_implementation() {
        let mut registry = AssociatedTypeRegistry::new();
        let decl = AssociatedTypeDecl::new(
            "Item".to_string(),
            vec![],
            None,
            Span::new(0, 0, 10),
        );
        registry.register_declaration("Iterator".to_string(), decl);
        
        let impl_def = AssociatedTypeImpl::new(
            "Iterator".to_string(),
            "Vec".to_string(),
            "Item".to_string(),
            ShahinType::Number,
            Span::new(0, 0, 20),
        );
        registry.register_implementation(impl_def);
        
        let mut resolver = AssociatedTypeResolver::new(registry);
        let result = resolver.resolve("Iterator", "Vec", "Item");
        assert!(result.is_ok());
    }
    
    #[test]
    fn test_resolve_not_declared() {
        let registry = AssociatedTypeRegistry::new();
        let mut resolver = AssociatedTypeResolver::new(registry);
        let result = resolver.resolve("Iterator", "Vec", "Item");
        assert!(result.is_err());
        match result.unwrap_err() {
            AssociatedTypeError::NotDeclared { trait_name, assoc_name } => {
                assert_eq!(trait_name, "Iterator");
                assert_eq!(assoc_name, "Item");
            }
            _ => panic!("Expected NotDeclared error"),
        }
    }
    
    #[test]
    fn test_resolve_not_implemented() {
        let mut registry = AssociatedTypeRegistry::new();
        let decl = AssociatedTypeDecl::new(
            "Item".to_string(),
            vec![],
            None,
            Span::new(0, 0, 10),
        );
        registry.register_declaration("Iterator".to_string(), decl);
        
        let mut resolver = AssociatedTypeResolver::new(registry);
        let result = resolver.resolve("Iterator", "Vec", "Item");
        assert!(result.is_err());
        match result.unwrap_err() {
            AssociatedTypeError::NotImplemented { trait_name, impl_type, assoc_name } => {
                assert_eq!(trait_name, "Iterator");
                assert_eq!(impl_type, "Vec");
                assert_eq!(assoc_name, "Item");
            }
            _ => panic!("Expected NotImplemented error"),
        }
    }
    
    #[test]
    fn test_resolve_with_default() {
        let mut registry = AssociatedTypeRegistry::new();
        let decl = AssociatedTypeDecl::new(
            "Item".to_string(),
            vec![],
            Some(ShahinType::Number),
            Span::new(0, 0, 10),
        );
        registry.register_declaration("Iterator".to_string(), decl);
        
        let mut resolver = AssociatedTypeResolver::new(registry);
        let result = resolver.resolve("Iterator", "Vec", "Item");
        assert!(result.is_ok());
    }
    
    #[test]
    fn test_caching() {
        let mut registry = AssociatedTypeRegistry::new();
        let decl = AssociatedTypeDecl::new(
            "Item".to_string(),
            vec![],
            Some(ShahinType::Number),
            Span::new(0, 0, 10),
        );
        registry.register_declaration("Iterator".to_string(), decl);
        
        let mut resolver = AssociatedTypeResolver::new(registry);
        
        // First resolution
        let result1 = resolver.resolve("Iterator", "Vec", "Item");
        assert!(result1.is_ok());
        assert_eq!(resolver.cache_size(), 1);
        
        // Second resolution (should use cache)
        let result2 = resolver.resolve("Iterator", "Vec", "Item");
        assert!(result2.is_ok());
        assert_eq!(resolver.cache_size(), 1);
        
        // Results should be identical
        assert_eq!(result1.unwrap(), result2.unwrap());
    }
    
    #[test]
    fn test_clear_cache() {
        let mut registry = AssociatedTypeRegistry::new();
        let decl = AssociatedTypeDecl::new(
            "Item".to_string(),
            vec![],
            Some(ShahinType::Number),
            Span::new(0, 0, 10),
        );
        registry.register_declaration("Iterator".to_string(), decl);
        
        let mut resolver = AssociatedTypeResolver::new(registry);
        resolver.resolve("Iterator", "Vec", "Item").unwrap();
        assert_eq!(resolver.cache_size(), 1);
        
        resolver.clear_cache();
        assert_eq!(resolver.cache_size(), 0);
    }
    
    #[test]
    fn test_error_display() {
        let error = AssociatedTypeError::NotDeclared {
            trait_name: "Iterator".to_string(),
            assoc_name: "Item".to_string(),
        };
        let display = format!("{}", error);
        assert!(display.contains("Item"));
        assert!(display.contains("Iterator"));
    }
}

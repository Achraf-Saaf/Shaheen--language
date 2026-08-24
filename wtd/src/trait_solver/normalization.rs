// Normalization for Trait Solver
// Normalizes trait goals to canonical form

use crate::trait_solver::error::{TraitError, TraitGoal};
use crate::semantic::ShahinType;
use crate::semantic_arena::SemanticArena;
use std::collections::HashMap;

/// Normalizer for trait goals and types
pub struct Normalizer {
    arena: SemanticArena,
    normalization_cache: HashMap<String, TraitGoal>,
    // Simple type alias registry (for now)
    type_alias_registry: HashMap<String, String>, // alias -> canonical type
}

impl Normalizer {
    /// Create a new normalizer
    pub fn new(arena: SemanticArena) -> Self {
        Self {
            arena,
            normalization_cache: HashMap::new(),
            type_alias_registry: Self::build_default_registry(),
        }
    }
    
    /// Build default type alias registry
    fn build_default_registry() -> HashMap<String, String> {
        let mut registry = HashMap::new();
        
        // Common type aliases
        registry.insert("Int".to_string(), "Int32".to_string());
        registry.insert("Uint".to_string(), "Int32".to_string());
        registry.insert("Float".to_string(), "Float64".to_string());
        registry.insert("String".to_string(), "Str".to_string());
        registry.insert("Bool".to_string(), "Boolean".to_string());
        
        registry
    }
    
    /// Normalize a trait goal to canonical form
    pub fn normalize(&mut self, goal: &TraitGoal) -> Result<TraitGoal, TraitError> {
        let key = goal.as_key();
        
        // Check cache first
        if let Some(cached) = self.normalization_cache.get(&key) {
            return Ok(cached.clone());
        }
        
        // Normalize the self type
        let normalized_self_type = self.normalize_type_string(&goal.self_type);
        
        // Create normalized goal
        let normalized_goal = TraitGoal {
            trait_name: goal.trait_name.clone(),
            self_type: normalized_self_type,
            params: goal.params.clone(),
        };
        
        self.normalization_cache.insert(key, normalized_goal.clone());
        Ok(normalized_goal)
    }
    
    /// Normalize a ShahinType to canonical form
    pub fn normalize_type(&mut self, ty: &ShahinType) -> Result<ShahinType, TraitError> {
        match ty {
            ShahinType::Number => Ok(ShahinType::Number),
            ShahinType::Float => Ok(ShahinType::Float),
            ShahinType::Int32 => Ok(ShahinType::Int32),
            ShahinType::Int64 => Ok(ShahinType::Int64),
            ShahinType::Float32 => Ok(ShahinType::Float32),
            ShahinType::Float64 => Ok(ShahinType::Float64),
            ShahinType::Boolean => Ok(ShahinType::Boolean),
            ShahinType::Char => Ok(ShahinType::Char),
            ShahinType::Byte => Ok(ShahinType::Byte),
            ShahinType::Str => Ok(ShahinType::Str),
            ShahinType::Void => Ok(ShahinType::Void),
            
            ShahinType::Generic(name, params) => {
                let normalized_name = self.normalize_type_string(name);
                let normalized_params: Result<Vec<ShahinType>, TraitError> = params
                    .iter()
                    .map(|p| self.normalize_type(p))
                    .collect();
                Ok(ShahinType::Generic(normalized_name, normalized_params?))
            }
            
            ShahinType::Array(elem_type, size) => {
                let normalized_elem = self.normalize_type(elem_type)?;
                Ok(ShahinType::Array(Box::new(normalized_elem), size.clone()))
            }
            
            ShahinType::Pointer(inner) => {
                let normalized_inner = self.normalize_type(inner)?;
                Ok(ShahinType::Pointer(Box::new(normalized_inner)))
            }
            
            ShahinType::Ref(inner, mutable) => {
                let normalized_inner = self.normalize_type(inner)?;
                Ok(ShahinType::Ref(Box::new(normalized_inner), *mutable))
            }
            
            ShahinType::Function(params, ret) => {
                let normalized_params: Result<Vec<ShahinType>, TraitError> = params
                    .iter()
                    .map(|p| self.normalize_type(p))
                    .collect();
                let normalized_ret = self.normalize_type(ret)?;
                Ok(ShahinType::Function(normalized_params?, Box::new(normalized_ret)))
            }
            
            ShahinType::Struct(name, fields) => {
                let normalized_name = self.normalize_type_string(name);
                // For now, skip field normalization to avoid type complexity
                Ok(ShahinType::Struct(normalized_name, fields.clone()))
            }
            
            ShahinType::Enum(name, variants) => {
                let normalized_name = self.normalize_type_string(name);
                // For now, skip variant normalization to avoid type complexity
                Ok(ShahinType::Enum(normalized_name, variants.clone()))
            }
            
            ShahinType::EnumVariant(_, _) => Ok(ty.clone()),
            
            // These types are already in canonical form or don't need normalization
            ShahinType::TypeVar(_) => Ok(ty.clone()),
            ShahinType::Optional(_) => Ok(ty.clone()),
            ShahinType::Future(_) => Ok(ty.clone()),
            ShahinType::Send => Ok(ShahinType::Send),
            ShahinType::Sync => Ok(ShahinType::Sync),
            ShahinType::Region(_) => Ok(ty.clone()),
            ShahinType::TraitObject(_) => Ok(ty.clone()),
            ShahinType::Unknown => Ok(ShahinType::Unknown),
        }
    }
    
    /// Normalize a type string to canonical form
    fn normalize_type_string(&self, type_name: &str) -> String {
        if let Some(canonical) = self.type_alias_registry.get(type_name) {
            canonical.clone()
        } else {
            type_name.to_string()
        }
    }
    
    /// Register a type alias
    pub fn register_alias(&mut self, alias: String, canonical: String) {
        self.type_alias_registry.insert(alias, canonical);
    }
    
    /// Clear the normalization cache
    pub fn clear_cache(&mut self) {
        self.normalization_cache.clear();
    }
    
    /// Get cache size
    pub fn cache_size(&self) -> usize {
        self.normalization_cache.len()
    }
}

impl Default for Normalizer {
    fn default() -> Self {
        Self::new(SemanticArena::new())
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    
    #[test]
    fn test_goal_normalization() {
        let arena = SemanticArena::new();
        let mut normalizer = Normalizer::new(arena);
        let goal = TraitGoal::new("قابل_للطباعة".to_string(), "Number".to_string());
        let normalized = normalizer.normalize(&goal);
        assert!(normalized.is_ok());
        assert_eq!(normalized.unwrap().self_type, "Number");
    }
    
    #[test]
    fn test_type_normalization_primitive() {
        let arena = SemanticArena::new();
        let mut normalizer = Normalizer::new(arena);
        let ty = ShahinType::Number;
        let normalized = normalizer.normalize_type(&ty);
        assert!(normalized.is_ok());
        assert_eq!(normalized.unwrap(), ShahinType::Number);
    }
    
    #[test]
    fn test_type_normalization_alias() {
        let arena = SemanticArena::new();
        let mut normalizer = Normalizer::new(arena);
        let ty = ShahinType::Generic("Int".to_string(), vec![]);
        let normalized = normalizer.normalize_type(&ty);
        assert!(normalized.is_ok());
        assert_eq!(normalized.unwrap(), ShahinType::Generic("Int32".to_string(), vec![]));
    }
    
    #[test]
    fn test_type_normalization_generic() {
        let arena = SemanticArena::new();
        let mut normalizer = Normalizer::new(arena);
        let ty = ShahinType::Generic("Vec".to_string(), vec![ShahinType::Number]);
        let normalized = normalizer.normalize_type(&ty);
        assert!(normalized.is_ok());
    }
    
    #[test]
    fn test_type_normalization_array() {
        let arena = SemanticArena::new();
        let mut normalizer = Normalizer::new(arena);
        let ty = ShahinType::Array(Box::new(ShahinType::Number), None);
        let normalized = normalizer.normalize_type(&ty);
        assert!(normalized.is_ok());
    }
    
    #[test]
    fn test_normalization_caching() {
        let arena = SemanticArena::new();
        let mut normalizer = Normalizer::new(arena);
        let goal = TraitGoal::new("قابل_للطباعة".to_string(), "Number".to_string());
        
        // First normalization
        let result1 = normalizer.normalize(&goal);
        assert!(result1.is_ok());
        
        // Second normalization (should use cache)
        let result2 = normalizer.normalize(&goal);
        assert!(result2.is_ok());
        
        // Results should be identical
        assert_eq!(result1.unwrap(), result2.unwrap());
    }
    
    #[test]
    fn test_clear_cache() {
        let arena = SemanticArena::new();
        let mut normalizer = Normalizer::new(arena);
        let goal = TraitGoal::new("قابل_للطباعة".to_string(), "Number".to_string());
        
        normalizer.normalize(&goal).unwrap();
        assert_eq!(normalizer.cache_size(), 1);
        
        normalizer.clear_cache();
        assert_eq!(normalizer.cache_size(), 0);
    }
    
    #[test]
    fn test_register_alias() {
        let arena = SemanticArena::new();
        let mut normalizer = Normalizer::new(arena);
        
        normalizer.register_alias("Custom".to_string(), "CustomType".to_string());
        
        let ty = ShahinType::Generic("Custom".to_string(), vec![]);
        let normalized = normalizer.normalize_type(&ty);
        assert!(normalized.is_ok());
        assert_eq!(normalized.unwrap(), ShahinType::Generic("CustomType".to_string(), vec![]));
    }
    
    #[test]
    fn test_type_normalization_function() {
        let arena = SemanticArena::new();
        let mut normalizer = Normalizer::new(arena);
        let ty = ShahinType::Function(vec![ShahinType::Number], Box::new(ShahinType::Boolean));
        let normalized = normalizer.normalize_type(&ty);
        assert!(normalized.is_ok());
        assert_eq!(normalized.unwrap(), ty);
    }
}

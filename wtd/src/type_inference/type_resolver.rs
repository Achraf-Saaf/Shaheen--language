// Type Resolver for Type Inference
// Converts ShahinType to canonical TypeId and integrates with SemanticArena

use crate::semantic::ShahinType;
use crate::semantic_arena::SemanticArena;
use crate::type_id::CompilerTypeId;
use std::collections::HashMap;

/// Type resolver
pub struct TypeResolver {
    arena: SemanticArena,
    type_cache: HashMap<String, CompilerTypeId>, // Cache for resolved types
}

impl TypeResolver {
    /// Create a new type resolver
    pub fn new(arena: SemanticArena) -> Self {
        Self {
            arena,
            type_cache: HashMap::new(),
        }
    }
    
    /// Resolve a ShahinType to a canonical TypeId
    pub fn resolve(&mut self, shahin_type: &ShahinType) -> CompilerTypeId {
        let type_key = format!("{:?}", shahin_type);
        
        // Check cache first
        if let Some(&cached_id) = self.type_cache.get(&type_key) {
            return cached_id;
        }
        
        // Resolve the type
        let type_id = self.resolve_internal(shahin_type);
        
        // Cache the result
        self.type_cache.insert(type_key, type_id);
        
        type_id
    }
    
    /// Internal resolution logic
    fn resolve_internal(&mut self, shahin_type: &ShahinType) -> CompilerTypeId {
        // For now, we'll use a simple approach:
        // Convert ShahinType to TypeId using the arena
        // In a real implementation, this would use SemanticArena's type registration
        
        match shahin_type {
            ShahinType::Number => {
                // Register or get Number type
                self.get_or_register_primitive_type("Number")
            }
            ShahinType::Float => {
                self.get_or_register_primitive_type("Float")
            }
            ShahinType::Int32 => {
                self.get_or_register_primitive_type("Int32")
            }
            ShahinType::Int64 => {
                self.get_or_register_primitive_type("Int64")
            }
            ShahinType::Float32 => {
                self.get_or_register_primitive_type("Float32")
            }
            ShahinType::Float64 => {
                self.get_or_register_primitive_type("Float64")
            }
            ShahinType::Boolean => {
                self.get_or_register_primitive_type("Boolean")
            }
            ShahinType::Char => {
                self.get_or_register_primitive_type("Char")
            }
            ShahinType::Byte => {
                self.get_or_register_primitive_type("Byte")
            }
            ShahinType::Str => {
                self.get_or_register_primitive_type("Str")
            }
            ShahinType::Void => {
                self.get_or_register_primitive_type("Void")
            }
            ShahinType::TypeVar(id) => {
                // Type variables should be resolved before this point
                // If we encounter one, return a placeholder
                self.get_or_register_primitive_type(&format!("TypeVar({})", id))
            }
            ShahinType::Generic(name, args) => {
                // Resolve generic types
                let type_key = format!("{}<{}>", name, 
                    args.iter().map(|a| format!("{:?}", a)).collect::<Vec<_>>().join(", ")
                );
                self.get_or_register_primitive_type(&type_key)
            }
            ShahinType::Struct(name, fields) => {
                // Resolve struct types
                let type_key = format!("Struct({})", name);
                self.get_or_register_primitive_type(&type_key)
            }
            ShahinType::Enum(name, variants) => {
                // Resolve enum types
                let type_key = format!("Enum({})", name);
                self.get_or_register_primitive_type(&type_key)
            }
            _ => {
                // For other types, use a generic approach
                let type_key = format!("{:?}", shahin_type);
                self.get_or_register_primitive_type(&type_key)
            }
        }
    }
    
    /// Get or register a primitive type
    fn get_or_register_primitive_type(&mut self, type_name: &str) -> CompilerTypeId {
        // In a real implementation, this would use SemanticArena's type registration
        // For now, we'll use a simple hash-based approach
        
        use std::collections::hash_map::DefaultHasher;
        use std::hash::{Hash, Hasher};
        
        let mut hasher = DefaultHasher::new();
        type_name.hash(&mut hasher);
        let hash = hasher.finish();
        
        crate::type_id::make_compiler_type_id(hash as usize)
    }
    
    /// Resolve multiple types at once
    pub fn resolve_all(&mut self, types: HashMap<usize, String>) -> HashMap<usize, CompilerTypeId> {
        types.into_iter()
            .map(|(id, type_name)| {
                let shahin_type = self.parse_type_string(&type_name);
                let type_id = self.resolve(&shahin_type);
                (id, type_id)
            })
            .collect()
    }
    
    /// Parse a type string into ShahinType
    fn parse_type_string(&self, type_str: &str) -> ShahinType {
        // Simple parsing for common types
        match type_str {
            "Number" => ShahinType::Number,
            "Float" => ShahinType::Float,
            "Str" => ShahinType::Str,
            "Boolean" => ShahinType::Boolean,
            "Void" => ShahinType::Void,
            _ if type_str.starts_with("Trait(") => {
                // Trait marker types
                ShahinType::Unknown
            }
            _ => ShahinType::Unknown,
        }
    }
    
    /// Get the arena reference
    pub fn get_arena(&self) -> &SemanticArena {
        &self.arena
    }
    
    /// Get mutable arena reference
    pub fn get_arena_mut(&mut self) -> &mut SemanticArena {
        &mut self.arena
    }
    
    /// Clear the type cache
    pub fn clear_cache(&mut self) {
        self.type_cache.clear();
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    
    #[test]
    fn test_resolve_primitive_types() {
        let arena = SemanticArena::new();
        let mut resolver = TypeResolver::new(arena);
        
        let number_id = resolver.resolve(&ShahinType::Number);
        let str_id = resolver.resolve(&ShahinType::Str);
        let bool_id = resolver.resolve(&ShahinType::Boolean);
        
        // Different types should have different IDs
        assert_ne!(number_id, str_id);
        assert_ne!(str_id, bool_id);
        assert_ne!(number_id, bool_id);
    }
    
    #[test]
    fn test_resolve_type_var() {
        let arena = SemanticArena::new();
        let mut resolver = TypeResolver::new(arena);
        
        let type_var_id = resolver.resolve(&ShahinType::TypeVar(0));
        
        // TypeVar should resolve to some ID
        assert!(type_var_id.0 > 0);
    }
    
    #[test]
    fn test_resolve_generic() {
        let arena = SemanticArena::new();
        let mut resolver = TypeResolver::new(arena);
        
        let generic_type = ShahinType::Generic("List".to_string(), vec![ShahinType::Number]);
        let generic_id = resolver.resolve(&generic_type);
        
        // Generic type should resolve to some ID
        assert!(generic_id.0 > 0);
    }
    
    #[test]
    fn test_type_caching() {
        let arena = SemanticArena::new();
        let mut resolver = TypeResolver::new(arena);
        
        let id1 = resolver.resolve(&ShahinType::Number);
        let id2 = resolver.resolve(&ShahinType::Number);
        
        // Same type should return same ID (cached)
        assert_eq!(id1, id2);
    }
    
    #[test]
    fn test_resolve_all() {
        let arena = SemanticArena::new();
        let mut resolver = TypeResolver::new(arena);
        
        let types = HashMap::from([
            (0, "Number".to_string()),
            (1, "Str".to_string()),
            (2, "Boolean".to_string()),
        ]);
        
        let resolved = resolver.resolve_all(types);
        
        assert_eq!(resolved.len(), 3);
        assert!(resolved.contains_key(&0));
        assert!(resolved.contains_key(&1));
        assert!(resolved.contains_key(&2));
    }
    
    #[test]
    fn test_clear_cache() {
        let arena = SemanticArena::new();
        let mut resolver = TypeResolver::new(arena);
        
        resolver.resolve(&ShahinType::Number);
        resolver.clear_cache();
        
        // After clearing cache, resolution should still work
        let id = resolver.resolve(&ShahinType::Number);
        assert!(id.0 > 0);
    }
}

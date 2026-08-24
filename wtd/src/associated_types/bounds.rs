// Associated Type Bounds
// Bounds checking for associated types

use crate::associated_types::{
    AssociatedTypeDecl, AssociatedTypeImpl, AssociatedTypeRegistry, TraitBound,
};
use crate::semantic::ShahinType;
use crate::type_inference::{
    ConstraintGenerator, ConstraintOrigin, TypeConstraint, TypeVarKind,
};
use std::collections::HashMap;

/// Associated type bound checker
pub struct AssociatedTypeBoundsChecker {
    registry: AssociatedTypeRegistry,
    constraint_generator: ConstraintGenerator,
    bound_cache: HashMap<String, bool>,
}

impl AssociatedTypeBoundsChecker {
    /// Create a new associated type bounds checker
    pub fn new(registry: AssociatedTypeRegistry) -> Self {
        Self {
            registry,
            constraint_generator: ConstraintGenerator::new(),
            bound_cache: HashMap::new(),
        }
    }
    
    /// Check if an associated type implementation satisfies its bounds
    pub fn check_bounds(
        &mut self,
        trait_name: &str,
        impl_type: &str,
        assoc_name: &str,
    ) -> Result<(), AssociatedTypeBoundError> {
        let key = format!("{}::{}::{}", trait_name, impl_type, assoc_name);
        
        // Check cache first
        if let Some(&cached) = self.bound_cache.get(&key) {
            if cached {
                return Ok(());
            } else {
                return Err(AssociatedTypeBoundError::BoundsNotSatisfied {
                    trait_name: trait_name.to_string(),
                    impl_type: impl_type.to_string(),
                    assoc_name: assoc_name.to_string(),
                    violations: vec![],
                });
            }
        }
        
        // Get the declaration
        let decl = self.registry.get_declaration(trait_name, assoc_name)
            .ok_or(AssociatedTypeBoundError::NotDeclared {
                trait_name: trait_name.to_string(),
                assoc_name: assoc_name.to_string(),
            })?;
        
        // Get the implementation
        let impl_def = self.registry.get_implementation(trait_name, impl_type, assoc_name)
            .ok_or(AssociatedTypeBoundError::NotImplemented {
                trait_name: trait_name.to_string(),
                impl_type: impl_type.to_string(),
                assoc_name: assoc_name.to_string(),
            })?;
        
        // Check each bound
        let mut violations = Vec::new();
        for bound in &decl.bounds {
            if !self.check_single_bound(&impl_def.concrete_type, bound) {
                violations.push(bound.clone());
            }
        }
        
        // Cache the result
        let satisfied = violations.is_empty();
        self.bound_cache.insert(key, satisfied);
        
        if satisfied {
            Ok(())
        } else {
            Err(AssociatedTypeBoundError::BoundsNotSatisfied {
                trait_name: trait_name.to_string(),
                impl_type: impl_type.to_string(),
                assoc_name: assoc_name.to_string(),
                violations,
            })
        }
    }
    
    /// Check a single bound
    fn check_single_bound(&self, concrete_type: &ShahinType, bound: &TraitBound) -> bool {
        // Simplified bound checking
        // In a real implementation, this would check if the concrete type satisfies the trait bound
        match concrete_type {
            ShahinType::Number => {
                bound.trait_name == "قابل_للطباعة" || bound.trait_name == "قابل_للجمع"
            }
            ShahinType::Float => {
                bound.trait_name == "قابل_للطباعة" || bound.trait_name == "قابل_للجمع"
            }
            ShahinType::Str => {
                bound.trait_name == "قابل_للطباعة"
            }
            ShahinType::Boolean => {
                bound.trait_name == "قابل_للطباعة"
            }
            _ => true, // Default to satisfied for other types
        }
    }
    
    /// Generate constraints from associated type bounds
    pub fn generate_constraints(
        &mut self,
        trait_name: &str,
        impl_type: &str,
        assoc_name: &str,
    ) -> Result<Vec<TypeConstraint>, AssociatedTypeBoundError> {
        let decl = self.registry.get_declaration(trait_name, assoc_name)
            .ok_or(AssociatedTypeBoundError::NotDeclared {
                trait_name: trait_name.to_string(),
                assoc_name: assoc_name.to_string(),
            })?;
        
        let mut constraints = Vec::new();
        
        for bound in &decl.bounds {
            let constraint = TypeConstraint::Trait {
                type_var: TypeVarKind::InferenceVar(0),
                trait_name: bound.trait_name.clone(),
                origin: ConstraintOrigin::TraitBound,
            };
            constraints.push(constraint);
        }
        
        Ok(constraints)
    }
    
    /// Clear the bound cache
    pub fn clear_cache(&mut self) {
        self.bound_cache.clear();
    }
    
    /// Get cache size
    pub fn cache_size(&self) -> usize {
        self.bound_cache.len()
    }
    
    /// Get the registry
    pub fn registry(&self) -> &AssociatedTypeRegistry {
        &self.registry
    }
}

/// Associated type bound error
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum AssociatedTypeBoundError {
    NotDeclared {
        trait_name: String,
        assoc_name: String,
    },
    NotImplemented {
        trait_name: String,
        impl_type: String,
        assoc_name: String,
    },
    BoundsNotSatisfied {
        trait_name: String,
        impl_type: String,
        assoc_name: String,
        violations: Vec<TraitBound>,
    },
}

impl std::fmt::Display for AssociatedTypeBoundError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            AssociatedTypeBoundError::NotDeclared { trait_name, assoc_name } => {
                write!(f, "Associated type '{}' not declared in trait '{}'", assoc_name, trait_name)
            }
            AssociatedTypeBoundError::NotImplemented { trait_name, impl_type, assoc_name } => {
                write!(f, "Associated type '{}' not implemented for '{}' in trait '{}'", 
                    assoc_name, impl_type, trait_name)
            }
            AssociatedTypeBoundError::BoundsNotSatisfied { trait_name, impl_type, assoc_name, violations } => {
                write!(f, "Associated type '{}' for '{}' in trait '{}' violates bounds: {:?}", 
                    assoc_name, impl_type, trait_name, violations)
            }
        }
    }
}

impl std::error::Error for AssociatedTypeBoundError {}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::associated_types::definitions::Span;
    
    #[test]
    fn test_bounds_checker_creation() {
        let registry = AssociatedTypeRegistry::new();
        let checker = AssociatedTypeBoundsChecker::new(registry);
        assert_eq!(checker.cache_size(), 0);
    }
    
    #[test]
    fn test_check_bounds_no_bounds() {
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
        
        let mut checker = AssociatedTypeBoundsChecker::new(registry);
        let result = checker.check_bounds("Iterator", "Vec", "Item");
        assert!(result.is_ok());
    }
    
    #[test]
    fn test_check_bounds_with_satisfied_bounds() {
        let mut registry = AssociatedTypeRegistry::new();
        let bounds = vec![
            TraitBound::new("قابل_للطباعة".to_string(), vec![]),
        ];
        let decl = AssociatedTypeDecl::new(
            "Item".to_string(),
            bounds,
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
        
        let mut checker = AssociatedTypeBoundsChecker::new(registry);
        let result = checker.check_bounds("Iterator", "Vec", "Item");
        assert!(result.is_ok());
    }
    
    #[test]
    fn test_check_bounds_not_declared() {
        let registry = AssociatedTypeRegistry::new();
        let mut checker = AssociatedTypeBoundsChecker::new(registry);
        let result = checker.check_bounds("Iterator", "Vec", "Item");
        assert!(result.is_err());
        match result.unwrap_err() {
            AssociatedTypeBoundError::NotDeclared { trait_name, assoc_name } => {
                assert_eq!(trait_name, "Iterator");
                assert_eq!(assoc_name, "Item");
            }
            _ => panic!("Expected NotDeclared error"),
        }
    }
    
    #[test]
    fn test_check_bounds_not_implemented() {
        let mut registry = AssociatedTypeRegistry::new();
        let decl = AssociatedTypeDecl::new(
            "Item".to_string(),
            vec![],
            None,
            Span::new(0, 0, 10),
        );
        registry.register_declaration("Iterator".to_string(), decl);
        
        let mut checker = AssociatedTypeBoundsChecker::new(registry);
        let result = checker.check_bounds("Iterator", "Vec", "Item");
        assert!(result.is_err());
        match result.unwrap_err() {
            AssociatedTypeBoundError::NotImplemented { trait_name, impl_type, assoc_name } => {
                assert_eq!(trait_name, "Iterator");
                assert_eq!(impl_type, "Vec");
                assert_eq!(assoc_name, "Item");
            }
            _ => panic!("Expected NotImplemented error"),
        }
    }
    
    #[test]
    fn test_generate_constraints() {
        let mut registry = AssociatedTypeRegistry::new();
        let bounds = vec![
            TraitBound::new("قابل_للطباعة".to_string(), vec![]),
            TraitBound::new("قابل_للنسخ".to_string(), vec![]),
        ];
        let decl = AssociatedTypeDecl::new(
            "Item".to_string(),
            bounds,
            None,
            Span::new(0, 0, 10),
        );
        registry.register_declaration("Iterator".to_string(), decl);
        
        let mut checker = AssociatedTypeBoundsChecker::new(registry);
        let constraints = checker.generate_constraints("Iterator", "Vec", "Item");
        assert!(constraints.is_ok());
        assert_eq!(constraints.unwrap().len(), 2);
    }
    
    #[test]
    fn test_caching() {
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
        
        let mut checker = AssociatedTypeBoundsChecker::new(registry);
        
        // First check
        let result1 = checker.check_bounds("Iterator", "Vec", "Item");
        assert!(result1.is_ok());
        assert_eq!(checker.cache_size(), 1);
        
        // Second check (should use cache)
        let result2 = checker.check_bounds("Iterator", "Vec", "Item");
        assert!(result2.is_ok());
        assert_eq!(checker.cache_size(), 1);
    }
    
    #[test]
    fn test_clear_cache() {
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
        
        let mut checker = AssociatedTypeBoundsChecker::new(registry);
        checker.check_bounds("Iterator", "Vec", "Item").unwrap();
        assert_eq!(checker.cache_size(), 1);
        
        checker.clear_cache();
        assert_eq!(checker.cache_size(), 0);
    }
    
    #[test]
    fn test_error_display() {
        let error = AssociatedTypeBoundError::NotDeclared {
            trait_name: "Iterator".to_string(),
            assoc_name: "Item".to_string(),
        };
        let display = format!("{}", error);
        assert!(display.contains("Item"));
        assert!(display.contains("Iterator"));
    }
}

// Associated Type Definitions
// Defines and manages associated type declarations and implementations

use crate::semantic::ShahinType;
use crate::type_id::CompilerTypeId;
use std::collections::HashMap;

/// Associated type declaration in a trait
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct AssociatedTypeDecl {
    pub name: String,
    pub bounds: Vec<TraitBound>,
    pub default_type: Option<ShahinType>,
    pub span: Span,
}

/// Span information for error reporting
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Span {
    pub file_id: u32,
    pub start: usize,
    pub end: usize,
}

impl Span {
    pub fn new(file_id: u32, start: usize, end: usize) -> Self {
        Self { file_id, start, end }
    }
}

/// Trait bound for associated types
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct TraitBound {
    pub trait_name: String,
    pub params: Vec<String>,
}

impl TraitBound {
    pub fn new(trait_name: String, params: Vec<String>) -> Self {
        Self { trait_name, params }
    }
}

/// Associated type implementation
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct AssociatedTypeImpl {
    pub trait_name: String,
    pub impl_type: String,
    pub assoc_name: String,
    pub concrete_type: ShahinType,
    pub span: Span,
}

impl AssociatedTypeImpl {
    pub fn new(
        trait_name: String,
        impl_type: String,
        assoc_name: String,
        concrete_type: ShahinType,
        span: Span,
    ) -> Self {
        Self {
            trait_name,
            impl_type,
            assoc_name,
            concrete_type,
            span,
        }
    }
}

impl AssociatedTypeDecl {
    pub fn new(name: String, bounds: Vec<TraitBound>, default_type: Option<ShahinType>, span: Span) -> Self {
        Self {
            name,
            bounds,
            default_type,
            span,
        }
    }
    
    /// Check if this associated type has a default type
    pub fn has_default(&self) -> bool {
        self.default_type.is_some()
    }
    
    /// Get the default type, if any
    pub fn get_default(&self) -> Option<&ShahinType> {
        self.default_type.as_ref()
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    
    #[test]
    fn test_associated_type_decl_creation() {
        let decl = AssociatedTypeDecl::new(
            "Item".to_string(),
            vec![],
            Some(ShahinType::Number),
            Span::new(0, 0, 10),
        );
        assert_eq!(decl.name, "Item");
        assert!(decl.has_default());
    }
    
    #[test]
    fn test_associated_type_decl_no_default() {
        let decl = AssociatedTypeDecl::new(
            "Item".to_string(),
            vec![],
            None,
            Span::new(0, 0, 10),
        );
        assert_eq!(decl.name, "Item");
        assert!(!decl.has_default());
    }
    
    #[test]
    fn test_trait_bound_creation() {
        let bound = TraitBound::new("قابل_للطباعة".to_string(), vec![]);
        assert_eq!(bound.trait_name, "قابل_للطباعة");
    }
    
    #[test]
    fn test_trait_bound_with_params() {
        let bound = TraitBound::new("Iterator".to_string(), vec!["T".to_string()]);
        assert_eq!(bound.trait_name, "Iterator");
        assert_eq!(bound.params.len(), 1);
    }
    
    #[test]
    fn test_associated_type_impl_creation() {
        let impl_def = AssociatedTypeImpl::new(
            "Iterator".to_string(),
            "Vec".to_string(),
            "Item".to_string(),
            ShahinType::Number,
            Span::new(0, 0, 20),
        );
        assert_eq!(impl_def.trait_name, "Iterator");
        assert_eq!(impl_def.impl_type, "Vec");
        assert_eq!(impl_def.assoc_name, "Item");
    }
    
    #[test]
    fn test_span_creation() {
        let span = Span::new(1, 10, 20);
        assert_eq!(span.file_id, 1);
        assert_eq!(span.start, 10);
        assert_eq!(span.end, 20);
    }
    
    #[test]
    fn test_associated_type_decl_with_bounds() {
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
        assert_eq!(decl.bounds.len(), 2);
    }
}

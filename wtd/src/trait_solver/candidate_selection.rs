// Candidate Selection for Trait Solver
// Selects the most specific trait implementation candidate

use crate::trait_solver::error::{TraitError, TraitGoal, Candidate};
use crate::candidate_ranking::{CandidateRelation, compare_candidates};
use std::collections::HashMap;

/// Trait implementation registry (simplified)
pub struct TraitImplRegistry {
    // trait_name -> candidates
    impls: HashMap<String, Vec<Candidate>>,
}

impl TraitImplRegistry {
    /// Create a new trait implementation registry
    pub fn new() -> Self {
        Self {
            impls: HashMap::new(),
        }
    }
    
    /// Register a trait implementation
    pub fn register_impl(&mut self, trait_name: String, candidate: Candidate) {
        self.impls
            .entry(trait_name)
            .or_insert_with(Vec::new)
            .push(candidate);
    }
    
    /// Get all candidates for a trait
    pub fn get_candidates(&self, trait_name: &str) -> Vec<Candidate> {
        self.impls
            .get(trait_name)
            .cloned()
            .unwrap_or_default()
    }
    
    /// Get candidate for a specific type and trait
    pub fn get_candidate(&self, trait_name: &str, self_type: &str) -> Option<Candidate> {
        self.impls
            .get(trait_name)
            .and_then(|candidates| {
                candidates.iter().find(|c| c.self_type == self_type).cloned()
            })
    }
}

impl Default for TraitImplRegistry {
    fn default() -> Self {
        Self::new()
    }
}

/// Candidate selector
pub struct CandidateSelector {
    impl_registry: TraitImplRegistry,
}

impl CandidateSelector {
    /// Create a new candidate selector
    pub fn new(impl_registry: TraitImplRegistry) -> Self {
        Self {
            impl_registry,
        }
    }
    
    /// Select the most specific candidate for a trait goal
    pub fn select(&self, goal: &TraitGoal) -> Result<Candidate, TraitError> {
        let candidates = self.impl_registry.get_candidates(&goal.trait_name);
        
        if candidates.is_empty() {
            return Err(TraitError::TraitNotImplemented {
                type_name: goal.self_type.clone(),
                trait_name: goal.trait_name.clone(),
            });
        }
        
        // Filter candidates that match the self type
        let matching_candidates: Vec<&Candidate> = candidates
            .iter()
            .filter(|c| c.self_type == goal.self_type)
            .collect();
        
        if matching_candidates.is_empty() {
            return Err(TraitError::TraitNotImplemented {
                type_name: goal.self_type.clone(),
                trait_name: goal.trait_name.clone(),
            });
        }
        
        // If only one candidate, return it
        if matching_candidates.len() == 1 {
            return Ok(matching_candidates[0].clone());
        }
        
        // Rank candidates by specificity
        let ranked = self.rank_candidates(matching_candidates.iter().cloned().cloned().collect());
        
        // Check for ambiguity
        if ranked.len() > 1 {
            let top_two = &ranked[0..2.min(ranked.len())];
            if top_two[0].specificity == top_two[1].specificity {
                return Err(TraitError::AmbiguousImpl {
                    goal: goal.as_key(),
                    candidates: ranked.iter().map(|c| c.impl_name.clone()).collect(),
                });
            }
        }
        
        Ok(ranked[0].clone())
    }
    
    /// Rank candidates by specificity
    pub fn rank_candidates(&self, mut candidates: Vec<Candidate>) -> Vec<Candidate> {
        // Sort by specificity (higher = more specific)
        candidates.sort_by(|a, b| b.specificity.cmp(&a.specificity));
        candidates
    }
    
    /// Detect overlapping implementations
    pub fn detect_overlap(&self, goal: &TraitGoal) -> Result<(), TraitError> {
        let candidates = self.impl_registry.get_candidates(&goal.trait_name);
        
        if candidates.len() < 2 {
            return Ok(());
        }
        
        // Check for equal specificity
        for i in 0..candidates.len() {
            for j in (i + 1)..candidates.len() {
                if candidates[i].specificity == candidates[j].specificity {
                    return Err(TraitError::AmbiguousImpl {
                        goal: goal.as_key(),
                        candidates: vec![
                            candidates[i].impl_name.clone(),
                            candidates[j].impl_name.clone(),
                        ],
                    });
                }
            }
        }
        
        Ok(())
    }
    
    /// Get the implementation registry
    pub fn registry(&self) -> &TraitImplRegistry {
        &self.impl_registry
    }
}

impl Default for CandidateSelector {
    fn default() -> Self {
        Self::new(TraitImplRegistry::new())
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    
    #[test]
    fn test_candidate_selection() {
        let mut registry = TraitImplRegistry::new();
        registry.register_impl("قابل_للطباعة".to_string(), Candidate::new(
            "impl_1".to_string(),
            "قابل_للطباعة".to_string(),
            "Number".to_string(),
            1,
        ));
        
        let selector = CandidateSelector::new(registry);
        let goal = TraitGoal::new("قابل_للطباعة".to_string(), "Number".to_string());
        let result = selector.select(&goal);
        assert!(result.is_ok());
    }
    
    #[test]
    fn test_candidate_ranking() {
        let mut registry = TraitImplRegistry::new();
        registry.register_impl("قابل_للطباعة".to_string(), Candidate::new(
            "impl_1".to_string(),
            "قابل_للطباعة".to_string(),
            "Number".to_string(),
            1,
        ));
        registry.register_impl("قابل_للطباعة".to_string(), Candidate::new(
            "impl_2".to_string(),
            "قابل_للطباعة".to_string(),
            "Float".to_string(),
            2,
        ));
        
        let selector = CandidateSelector::new(registry);
        let candidates = selector.registry().get_candidates("قابل_للطباعة");
        let ranked = selector.rank_candidates(candidates);
        
        assert_eq!(ranked.len(), 2);
        assert_eq!(ranked[0].specificity, 2);
        assert_eq!(ranked[1].specificity, 1);
    }
    
    #[test]
    fn test_no_candidate() {
        let registry = TraitImplRegistry::new();
        let selector = CandidateSelector::new(registry);
        let goal = TraitGoal::new("UnknownTrait".to_string(), "UnknownType".to_string());
        let result = selector.select(&goal);
        assert!(result.is_err());
        match result.unwrap_err() {
            TraitError::TraitNotImplemented { type_name, trait_name } => {
                assert_eq!(type_name, "UnknownType");
                assert_eq!(trait_name, "UnknownTrait");
            }
            _ => panic!("Expected TraitNotImplemented error"),
        }
    }
    
    #[test]
    fn test_ambiguous_impl() {
        let mut registry = TraitImplRegistry::new();
        // Register candidates with different specificities
        registry.register_impl("قابل_للطباعة".to_string(), Candidate::new(
            "impl_1".to_string(),
            "قابل_للطباعة".to_string(),
            "Number".to_string(),
            2, // Higher specificity
        ));
        registry.register_impl("قابل_للطباعة".to_string(), Candidate::new(
            "impl_2".to_string(),
            "قابل_للطباعة".to_string(),
            "Float".to_string(),
            1, // Lower specificity
        ));
        
        let selector = CandidateSelector::new(registry);
        let goal = TraitGoal::new("قابل_للطباعة".to_string(), "Number".to_string());
        let result = selector.select(&goal);
        // Should succeed and return the most specific implementation
        assert!(result.is_ok());
        assert_eq!(result.unwrap().specificity, 2);
    }
    
    #[test]
    fn test_detect_overlap() {
        let mut registry = TraitImplRegistry::new();
        registry.register_impl("قابل_للطباعة".to_string(), Candidate::new(
            "impl_1".to_string(),
            "قابل_للطباعة".to_string(),
            "Number".to_string(),
            1,
        ));
        registry.register_impl("قابل_للطباعة".to_string(), Candidate::new(
            "impl_2".to_string(),
            "قابل_للطباعة".to_string(),
            "Number".to_string(),
            1,
        ));
        
        let selector = CandidateSelector::new(registry);
        let goal = TraitGoal::new("قابل_للطباعة".to_string(), "Number".to_string());
        let result = selector.detect_overlap(&goal);
        // Should detect overlap since both have same specificity
        assert!(result.is_err());
    }
    
    #[test]
    fn test_get_candidate() {
        let mut registry = TraitImplRegistry::new();
        let candidate = Candidate::new(
            "impl_1".to_string(),
            "قابل_للطباعة".to_string(),
            "Number".to_string(),
            1,
        );
        registry.register_impl("قابل_للطباعة".to_string(), candidate.clone());
        
        let result = registry.get_candidate("قابل_للطباعة", "Number");
        assert!(result.is_some());
        assert_eq!(result.unwrap().impl_name, "impl_1");
    }
    
    #[test]
    fn test_multiple_traits() {
        let mut registry = TraitImplRegistry::new();
        registry.register_impl("قابل_للطباعة".to_string(), Candidate::new(
            "impl_print".to_string(),
            "قابل_للطباعة".to_string(),
            "Number".to_string(),
            1,
        ));
        registry.register_impl("قابل_للجمع".to_string(), Candidate::new(
            "impl_add".to_string(),
            "قابل_للجمع".to_string(),
            "Number".to_string(),
            1,
        ));
        
        let selector = CandidateSelector::new(registry);
        
        let goal1 = TraitGoal::new("قابل_للطباعة".to_string(), "Number".to_string());
        let result1 = selector.select(&goal1);
        assert!(result1.is_ok());
        assert_eq!(result1.unwrap().impl_name, "impl_print");
        
        let goal2 = TraitGoal::new("قابل_للجمع".to_string(), "Number".to_string());
        let result2 = selector.select(&goal2);
        assert!(result2.is_ok());
        assert_eq!(result2.unwrap().impl_name, "impl_add");
    }
}

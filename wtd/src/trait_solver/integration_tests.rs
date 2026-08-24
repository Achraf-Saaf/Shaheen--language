// Integration Tests for Trait Solver
// End-to-end tests that connect all Phase 2 components

use crate::trait_solver::{
    ObligationSolver, TraitProjection, Normalizer, CandidateSelector,
    TraitImplRegistry, TraitGoal, TraitRef, AssociatedType, Candidate,
    TraitObligation, ObligationOrigin,
};
use crate::semantic_arena::SemanticArena;

#[cfg(test)]
mod tests {
    use super::*;

    /// Integration test: Full trait solving pipeline
    #[test]
    fn test_full_trait_solving_pipeline() {
        let arena = SemanticArena::new();
        
        // Step 1: Create obligation solver
        let mut obligation_solver = ObligationSolver::new();
        obligation_solver.add_obligation(TraitObligation {
            trait_name: "قابل_للطباعة".to_string(),
            self_type: "Number".to_string(),
            origin: ObligationOrigin::ExplicitBound,
        });
        
        // Step 2: Solve obligations
        let goal = TraitGoal::new("قابل_للطباعة".to_string(), "Number".to_string());
        let solution = obligation_solver.solve_goal(&goal);
        assert!(solution.is_ok());
        assert!(solution.unwrap().satisfied);
    }

    /// Integration test: Trait projection with obligation solving
    #[test]
    fn test_projection_with_obligations() {
        let arena = SemanticArena::new();
        let mut projector = TraitProjection::new(arena);
        
        // Register an associated type
        projector.register_assoc_type("Iterator".to_string(), "Item".to_string(), "T".to_string());
        
        // Project the associated type
        let trait_ref = TraitRef::new("Iterator".to_string(), vec!["T".to_string()]);
        let result = projector.project(&trait_ref, "Item");
        assert!(result.is_ok());
    }

    /// Integration test: Normalization with trait solving
    #[test]
    fn test_normalization_with_trait_solving() {
        let arena = SemanticArena::new();
        let mut normalizer = Normalizer::new(arena);
        
        // Normalize a trait goal
        let goal = TraitGoal::new("قابل_للطباعة".to_string(), "Number".to_string());
        let normalized = normalizer.normalize(&goal);
        assert!(normalized.is_ok());
        assert_eq!(normalized.unwrap().self_type, "Number");
    }

    /// Integration test: Candidate selection with trait solving
    #[test]
    fn test_candidate_selection_with_trait_solving() {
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

    /// Integration test: Complex scenario with all components
    #[test]
    fn test_complex_trait_solving_scenario() {
        let arena1 = SemanticArena::new();
        let arena2 = SemanticArena::new();
        let arena3 = SemanticArena::new();
        
        // Setup all components
        let mut obligation_solver = ObligationSolver::new();
        let mut projector = TraitProjection::new(arena1);
        let mut normalizer = Normalizer::new(arena2);
        let mut registry = TraitImplRegistry::new();
        
        // Register trait implementation
        registry.register_impl("قابل_للطباعة".to_string(), Candidate::new(
            "impl_print".to_string(),
            "قابل_للطباعة".to_string(),
            "Number".to_string(),
            1,
        ));
        
        // Register associated type
        projector.register_assoc_type("Iterator".to_string(), "Item".to_string(), "T".to_string());
        
        // Normalize goal
        let goal = TraitGoal::new("قابل_للطباعة".to_string(), "Number".to_string());
        let normalized = normalizer.normalize(&goal);
        assert!(normalized.is_ok());
        
        // Solve obligation
        let solution = obligation_solver.solve_goal(&normalized.unwrap());
        assert!(solution.is_ok());
        
        // Select candidate
        let selector = CandidateSelector::new(registry);
        let candidate = selector.select(&goal);
        assert!(candidate.is_ok());
    }

    /// Integration test: Error handling across components
    #[test]
    fn test_error_handling_integration() {
        let arena = SemanticArena::new();
        let mut obligation_solver = ObligationSolver::new();
        
        // Try to solve for unknown trait
        let goal = TraitGoal::new("UnknownTrait".to_string(), "UnknownType".to_string());
        let result = obligation_solver.solve_goal(&goal);
        assert!(result.is_err());
    }

    /// Integration test: Caching across components
    #[test]
    fn test_caching_integration() {
        let arena1 = SemanticArena::new();
        let arena2 = SemanticArena::new();
        let mut normalizer = Normalizer::new(arena1);
        let mut projector = TraitProjection::new(arena2);
        
        // Normalize and cache
        let goal = TraitGoal::new("قابل_للطباعة".to_string(), "Number".to_string());
        let _ = normalizer.normalize(&goal);
        assert_eq!(normalizer.cache_size(), 1);
        
        // Project and cache
        let trait_ref = TraitRef::new("Iterator".to_string(), vec!["T".to_string()]);
        let _ = projector.project(&trait_ref, "Item");
        assert_eq!(projector.cache_size(), 1);
    }

    /// Integration test: Multiple trait obligations
    #[test]
    fn test_multiple_trait_obligations() {
        let mut obligation_solver = ObligationSolver::new();
        
        obligation_solver.add_obligation(TraitObligation {
            trait_name: "قابل_للطباعة".to_string(),
            self_type: "Number".to_string(),
            origin: ObligationOrigin::ExplicitBound,
        });
        
        obligation_solver.add_obligation(TraitObligation {
            trait_name: "قابل_للجمع".to_string(),
            self_type: "Number".to_string(),
            origin: ObligationOrigin::ExplicitBound,
        });
        
        let solutions = obligation_solver.solve();
        assert!(solutions.is_ok());
        assert_eq!(solutions.unwrap().len(), 2);
    }

    /// Integration test: Trait projection with normalization
    #[test]
    fn test_projection_with_normalization() {
        let arena1 = SemanticArena::new();
        let arena2 = SemanticArena::new();
        let mut projector = TraitProjection::new(arena1);
        let mut normalizer = Normalizer::new(arena2);
        
        // Normalize associated type
        let assoc_type = AssociatedType::new("Iterator".to_string(), "Item".to_string(), "Vec".to_string());
        let _ = normalizer.normalize_type(&crate::semantic::ShahinType::Generic("Vec".to_string(), vec![]));
        
        // Project
        let trait_ref = TraitRef::new("Iterator".to_string(), vec!["T".to_string()]);
        let result = projector.project(&trait_ref, "Item");
        assert!(result.is_ok());
    }

    /// Integration test: Reset and reuse components
    #[test]
    fn test_reset_and_reuse() {
        let mut obligation_solver = ObligationSolver::new();
        
        obligation_solver.add_obligation(TraitObligation {
            trait_name: "قابل_للطباعة".to_string(),
            self_type: "Number".to_string(),
            origin: ObligationOrigin::ExplicitBound,
        });
        
        assert_eq!(obligation_solver.obligation_count(), 1);
        
        obligation_solver.reset();
        assert_eq!(obligation_solver.obligation_count(), 0);
        
        // Reuse
        obligation_solver.add_obligation(TraitObligation {
            trait_name: "قابل_للطباعة".to_string(),
            self_type: "Str".to_string(),
            origin: ObligationOrigin::ExplicitBound,
        });
        
        assert_eq!(obligation_solver.obligation_count(), 1);
    }
}

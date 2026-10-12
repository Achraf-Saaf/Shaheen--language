// Obligation Solver for Trait Solver
// Solves trait obligations from type inference

use crate::trait_solver::error::{
    TraitError, TraitObligation, TraitGoal, Solution, ObligationOrigin,
};
use std::collections::HashMap;

/// Obligation solver
pub struct ObligationSolver {
    obligations: Vec<TraitObligation>,
    cache: HashMap<String, Solution>,
    // Simple trait implementation registry (for now)
    impl_registry: HashMap<String, Vec<String>>, // trait_name -> impl_names
}

impl ObligationSolver {
    /// Create a new obligation solver
    pub fn new() -> Self {
        Self {
            obligations: Vec::new(),
            cache: HashMap::new(),
            impl_registry: Self::build_default_registry(),
        }
    }
    
    /// Build default trait implementation registry
    fn build_default_registry() -> HashMap<String, Vec<String>> {
        let mut registry = HashMap::new();
        
        // Standard trait implementations
        registry.insert("قابل_للطباعة".to_string(), vec![
            "Number".to_string(),
            "Str".to_string(),
            "Boolean".to_string(),
        ]);
        
        registry.insert("قابل_للجمع".to_string(), vec![
            "Number".to_string(),
            "Float".to_string(),
        ]);
        
        registry.insert("قابل_للنسخ".to_string(), vec![
            "Number".to_string(),
            "Boolean".to_string(),
            "Char".to_string(),
        ]);
        
        registry
    }
    
    /// Add a trait obligation
    pub fn add_obligation(&mut self, obligation: TraitObligation) {
        self.obligations.push(obligation);
    }
    
    /// Solve all obligations
    pub fn solve(&mut self) -> Result<Vec<Solution>, TraitError> {
        let mut solutions = Vec::new();
        
        // Collect goals first to avoid borrow checker issues
        let goals: Vec<TraitGoal> = self.obligations.iter()
            .map(|obligation| TraitGoal::new(
                obligation.trait_name.clone(),
                obligation.self_type.clone(),
            ))
            .collect();
        
        for goal in &goals {
            let solution = self.solve_goal(goal)?;
            solutions.push(solution);
        }
        
        Ok(solutions)
    }
    
    /// Solve a single trait goal
    pub fn solve_goal(&mut self, goal: &TraitGoal) -> Result<Solution, TraitError> {
        let key = goal.as_key();
        
        // Check cache first
        if let Some(cached) = self.cache.get(&key) {
            return Ok(cached.clone());
        }
        
        // Check if the type implements the trait
        if let Some(implementors) = self.impl_registry.get(&goal.trait_name) {
            if implementors.contains(&goal.self_type) {
                let solution = Solution::satisfied(format!("impl_{}_for_{}", 
                    goal.trait_name, goal.self_type));
                self.cache.insert(key, solution.clone());
                return Ok(solution);
            }
        }
        
        // Trait not implemented
        let solutionSolution = Solution::unsatisfied();
        self.cache.insert(key, solutionSolution.clone());
        
        Err(TraitError::TraitNotImplemented {
            type_name: goal.self_type.clone(),
            trait_name: goal.trait_name.clone(),
        })
    }
    
    /// Get obligation count
    pub fn obligation_count(&self) -> usize {
        self.obligations.len()
    }
    
    /// Get all obligations
    pub fn get_obligations(&self) -> &[TraitObligation] {
        &self.obligations
    }
    
    /// Clear all obligations and cache
    pub fn reset(&mut self) {
        self.obligations.clear();
        self.cache.clear();
    }
    
    /// Register a trait implementation
    pub fn register_impl(&mut self, trait_name: String, type_name: String) {
        self.impl_registry
            .entry(trait_name)
            .or_insert_with(Vec::new)
            .push(type_name);
    }
    
    /// Check if a type implements a trait
    pub fn type_implements_trait(&self, type_name: &str, trait_name: &str) -> bool {
        if let Some(implementors) = self.impl_registry.get(trait_name) {
            implementors.contains(&type_name.to_string())
        } else {
            false
        }
    }
}

impl Default for ObligationSolver {
    fn default() -> Self {
        Self::new()
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    
    #[test]
    fn test_obligation_generation() {
        let mut solver = ObligationSolver::new();
        let obligation = TraitObligation {
            trait_name: "قابل_للطباعة".to_string(),
            self_type: "Number".to_string(),
            origin: ObligationOrigin::ExplicitBound,
        };
        solver.add_obligation(obligation);
        assert_eq!(solver.obligation_count(), 1);
    }
    
    #[test]
    fn test_obligation_solving() {
        let mut solver = ObligationSolver::new();
        let goal = TraitGoal::new("قابل_للطباعة".to_string(), "Number".to_string());
        let result = solver.solve_goal(&goal);
        assert!(result.is_ok());
        let solution = result.unwrap();
        assert!(solution.satisfied);
    }
    
    #[test]
    fn test_obligation_solving_failed() {
        let mut solver = ObligationSolver::new();
        let goal = TraitGoal::new("قابل_للطباعة".to_string(), "UnknownType".to_string());
        let result = solver.solve_goal(&goal);
        assert!(result.is_err());
        match result.unwrap_err() {
            TraitError::TraitNotImplemented { type_name, trait_name } => {
                assert_eq!(type_name, "UnknownType");
                assert_eq!(trait_name, "قابل_للطباعة");
            }
            _ => panic!("Expected TraitNotImplemented error"),
        }
    }
    
    #[test]
    fn test_solve_all() {
        let mut solver = ObligationSolver::new();
        
        solver.add_obligation(TraitObligation {
            trait_name: "قابل_للطباعة".to_string(),
            self_type: "Number".to_string(),
            origin: ObligationOrigin::ExplicitBound,
        });
        
        solver.add_obligation(TraitObligation {
            trait_name: "قابل_للجمع".to_string(),
            self_type: "Number".to_string(),
            origin: ObligationOrigin::ExplicitBound,
        });
        
        let solutions = solver.solve().unwrap();
        assert_eq!(solutions.len(), 2);
        assert!(solutions[0].satisfied);
        assert!(solutions[1].satisfied);
    }
    
    #[test]
    fn test_caching() {
        let mut solver = ObligationSolver::new();
        let goal = TraitGoal::new("قابل_للطباعة".to_string(), "Number".to_string());
        
        // First solve
        let result1 = solver.solve_goal(&goal);
        assert!(result1.is_ok());
        
        // Second solve (should use cache)
        let result2 = solver.solve_goal(&goal);
        assert!(result2.is_ok());
        
        // Results should be identical
        assert_eq!(result1.unwrap(), result2.unwrap());
    }
    
    #[test]
    fn test_reset() {
        let mut solver = ObligationSolver::new();
        
        solver.add_obligation(TraitObligation {
            trait_name: "قابل_للطباعة".to_string(),
            self_type: "Number".to_string(),
            origin: ObligationOrigin::ExplicitBound,
        });
        
        assert_eq!(solver.obligation_count(), 1);
        
        solver.reset();
        
        assert_eq!(solver.obligation_count(), 0);
    }
    
    #[test]
    fn test_register_impl() {
        let mut solver = ObligationSolver::new();
        solver.register_impl("CustomTrait".to_string(), "CustomType".to_string());
        
        let goal = TraitGoal::new("CustomTrait".to_string(), "CustomType".to_string());
        let result = solver.solve_goal(&goal);
        assert!(result.is_ok());
        assert!(result.unwrap().satisfied);
    }
    
    #[test]
    fn test_type_implements_trait() {
        let solver = ObligationSolver::new();
        
        assert!(solver.type_implements_trait("Number", "قابل_للطباعة"));
        assert!(!solver.type_implements_trait("Number", "UnknownTrait"));
        assert!(!solver.type_implements_trait("UnknownType", "قابل_للطباعة"));
    }
    
    #[test]
    fn test_trait_goal_with_params() {
        let mut solver = ObligationSolver::new();
        let goal = TraitGoal::new("Iterator".to_string(), "Vec".to_string())
            .with_params(vec!["T".to_string()]);
        
        // Iterator not in default registry, should fail
        let result = solver.solve_goal(&goal);
        assert!(result.is_err());
    }
}

// Trait Solver Error Types
// Error handling for trait solver system

use std::fmt;

/// Trait solver error
#[derive(Debug, Clone, PartialEq)]
pub enum TraitError {
    /// Trait not implemented
    TraitNotImplemented {
        type_name: String,
        trait_name: String,
    },

    /// Ambiguous trait implementation
    AmbiguousImpl {
        goal: String,
        candidates: Vec<String>,
    },

    /// Projection not found
    ProjectionNotFound {
        trait_name: String,
        assoc_name: String,
    },

    /// Normalization failed
    NormalizationFailed { goal: String, reason: String },

    /// Candidate selection failed
    CandidateSelectionFailed { goal: String, reason: String },

    /// Recursive trait obligation
    RecursiveObligation { goal: String, stack: Vec<String> },

    /// Invalid trait reference
    InvalidTraitRef { trait_name: String, reason: String },

    /// Generic parameter mismatch
    GenericParamMismatch { expected: String, found: String },
}

impl fmt::Display for TraitError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            TraitError::TraitNotImplemented {
                type_name,
                trait_name,
            } => {
                write!(
                    f,
                    "Type '{}' does not implement trait '{}'",
                    type_name, trait_name
                )
            }
            TraitError::AmbiguousImpl { goal, candidates } => {
                write!(
                    f,
                    "Ambiguous implementation for goal '{}': {:?}",
                    goal, candidates
                )
            }
            TraitError::ProjectionNotFound {
                trait_name,
                assoc_name,
            } => {
                write!(
                    f,
                    "Associated type '{}' not found in trait '{}'",
                    assoc_name, trait_name
                )
            }
            TraitError::NormalizationFailed { goal, reason } => {
                write!(f, "Failed to normalize goal '{}': {}", goal, reason)
            }
            TraitError::CandidateSelectionFailed { goal, reason } => {
                write!(
                    f,
                    "Failed to select candidate for goal '{}': {}",
                    goal, reason
                )
            }
            TraitError::RecursiveObligation { goal, stack } => {
                write!(f, "Recursive obligation for goal '{}': {:?}", goal, stack)
            }
            TraitError::InvalidTraitRef { trait_name, reason } => {
                write!(f, "Invalid trait reference '{}': {}", trait_name, reason)
            }
            TraitError::GenericParamMismatch { expected, found } => {
                write!(
                    f,
                    "Generic parameter mismatch: expected '{}', found '{}'",
                    expected, found
                )
            }
        }
    }
}

impl std::error::Error for TraitError {}

/// Trait obligation
#[derive(Debug, Clone, PartialEq)]
pub struct TraitObligation {
    /// Trait name
    pub trait_name: String,
    /// Self type
    pub self_type: String,
    /// Origin of the obligation
    pub origin: ObligationOrigin,
}

/// Origin of a trait obligation
#[derive(Debug, Clone, PartialEq)]
pub enum ObligationOrigin {
    /// Explicit trait bound
    ExplicitBound,
    /// Supertrait requirement
    Supertrait,
    /// Method call
    MethodCall,
    /// Associated type projection
    Projection,
    /// Where clause
    WhereClause,
}

/// Trait goal for solving
#[derive(Debug, Clone, PartialEq, Eq, Hash)]
pub struct TraitGoal {
    /// Trait name
    pub trait_name: String,
    /// Self type
    pub self_type: String,
    /// Generic parameters
    pub params: Vec<String>,
}

impl TraitGoal {
    /// Create a new trait goal
    pub fn new(trait_name: String, self_type: String) -> Self {
        Self {
            trait_name,
            self_type,
            params: Vec::new(),
        }
    }

    /// Add a generic parameter
    pub fn with_params(mut self, params: Vec<String>) -> Self {
        self.params = params;
        self
    }

    /// Get the goal as a string key
    pub fn as_key(&self) -> String {
        format!(
            "{}::<{}>({})",
            self.trait_name,
            self.params.join(", "),
            self.self_type
        )
    }
}

/// Solution for a trait goal
#[derive(Debug, Clone, PartialEq)]
pub struct Solution {
    /// Whether the goal is satisfied
    pub satisfied: bool,
    /// Implementation that satisfies the goal
    pub impl_name: Option<String>,
    /// Substitutions made
    pub substitutions: Vec<(String, String)>,
}

impl Solution {
    /// Create a satisfied solution
    pub fn satisfied(impl_name: String) -> Self {
        Self {
            satisfied: true,
            impl_name: Some(impl_name),
            substitutions: Vec::new(),
        }
    }

    /// Create an unsatisfied solution
    pub fn unsatisfied() -> Self {
        Self {
            satisfied: false,
            impl_name: None,
            substitutions: Vec::new(),
        }
    }

    /// Add a substitution
    pub fn with_substitution(mut self, from: String, to: String) -> Self {
        self.substitutions.push((from, to));
        self
    }
}

/// Trait reference
#[derive(Debug, Clone, PartialEq)]
pub struct TraitRef {
    /// Trait name
    pub trait_name: String,
    /// Generic parameters
    pub params: Vec<String>,
}

impl TraitRef {
    /// Create a new trait reference
    pub fn new(trait_name: String, params: Vec<String>) -> Self {
        Self { trait_name, params }
    }
}

/// Associated type
#[derive(Debug, Clone, PartialEq)]
pub struct AssociatedType {
    /// Trait name
    pub trait_name: String,
    /// Associated type name
    pub assoc_name: String,
    /// Self type
    pub self_type: String,
}

impl AssociatedType {
    /// Create a new associated type
    pub fn new(trait_name: String, assoc_name: String, self_type: String) -> Self {
        Self {
            trait_name,
            assoc_name,
            self_type,
        }
    }
}

/// Trait implementation candidate
#[derive(Debug, Clone, PartialEq)]
pub struct Candidate {
    /// Implementation name
    pub impl_name: String,
    /// Trait name
    pub trait_name: String,
    /// Self type
    pub self_type: String,
    /// Specialization level (higher = more specific)
    pub specificity: u32,
}

impl Candidate {
    /// Create a new candidate
    pub fn new(impl_name: String, trait_name: String, self_type: String, specificity: u32) -> Self {
        Self {
            impl_name,
            trait_name,
            self_type,
            specificity,
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_trait_error_display() {
        let err = TraitError::TraitNotImplemented {
            type_name: "Number".to_string(),
            trait_name: "قابل_للطباعة".to_string(),
        };

        let msg = format!("{}", err);
        assert!(msg.contains("Number"));
        assert!(msg.contains("قابل_للطباعة"));
    }

    #[test]
    fn test_trait_goal() {
        let goal = TraitGoal::new("قابل_للطباعة".to_string(), "Number".to_string());
        assert_eq!(goal.trait_name, "قابل_للطباعة");
        assert_eq!(goal.self_type, "Number");
    }

    #[test]
    fn test_trait_goal_with_params() {
        let goal = TraitGoal::new("Iterator".to_string(), "Vec".to_string())
            .with_params(vec!["T".to_string()]);
        assert_eq!(goal.params.len(), 1);
        assert_eq!(goal.params[0], "T");
    }

    #[test]
    fn test_solution_satisfied() {
        let sol = Solution::satisfied("impl_1".to_string());
        assert!(sol.satisfied);
        assert_eq!(sol.impl_name, Some("impl_1".to_string()));
    }

    #[test]
    fn test_solution_unsatisfied() {
        let sol = Solution::unsatisfied();
        assert!(!sol.satisfied);
        assert_eq!(sol.impl_name, None);
    }

    #[test]
    fn test_solution_with_substitution() {
        let sol = Solution::satisfied("impl_1".to_string())
            .with_substitution("T".to_string(), "Number".to_string());
        assert_eq!(sol.substitutions.len(), 1);
        assert_eq!(
            sol.substitutions[0],
            ("T".to_string(), "Number".to_string())
        );
    }

    #[test]
    fn test_trait_ref() {
        let trait_ref = TraitRef::new("Iterator".to_string(), vec!["T".to_string()]);
        assert_eq!(trait_ref.trait_name, "Iterator");
        assert_eq!(trait_ref.params.len(), 1);
    }

    #[test]
    fn test_associated_type() {
        let assoc = AssociatedType::new(
            "Iterator".to_string(),
            "Item".to_string(),
            "Vec".to_string(),
        );
        assert_eq!(assoc.trait_name, "Iterator");
        assert_eq!(assoc.assoc_name, "Item");
        assert_eq!(assoc.self_type, "Vec");
    }

    #[test]
    fn test_candidate() {
        let candidate = Candidate::new(
            "impl_1".to_string(),
            "قابل_للطباعة".to_string(),
            "Number".to_string(),
            1,
        );
        assert_eq!(candidate.impl_name, "impl_1");
        assert_eq!(candidate.specificity, 1);
    }
}

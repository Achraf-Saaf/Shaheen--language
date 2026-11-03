// I9.4.3 — Partial Order Ranking for Trait Impl Specialization
//
// This module implements RFC-style partial order ranking for trait impl candidates.
// Instead of a linear ranking (Concrete > Generic > Default), we use a dominance graph
// where A > B if A is more specialized than B (match(A) ⊂ match(B)).
//
// Architecture:
// - Candidate Collection → Filtering → Partial Order Ranking → Winner
// - No hidden tie breakers (source order, Vec index, etc.)
// - Deterministic ambiguity detection

use crate::arena_to_mir::{Candidate, CandidateRank};

/// Relation between two candidates in the partial order.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum CandidateRelation {
    /// A is more specialized than B (match(A) ⊂ match(B))
    MoreSpecific,
    /// A is less specialized than B (match(B) ⊂ match(A))
    LessSpecific,
    /// A and B are equivalent (same specialization)
    Equivalent,
    /// A and B are incomparable (neither is more specialized)
    Incomparable,
}

/// Compare two candidates to determine their partial order relation.
///
/// I9.4.3: This implements RFC-style specialization rules.
/// The comparison is based on:
/// 1. CandidateRank (ExactConcrete > MoreSpecializedGeneric > LessSpecializedGeneric > DefaultMethod)
/// 2. For generic candidates: bounds specificity (bounded > unbounded)
/// 3. No hidden tie breakers (source order, Vec index, etc.)
pub fn compare_candidates(a: &Candidate, b: &Candidate) -> CandidateRelation {
    // First, compare by CandidateRank (linear order within each category)
    // Note: CandidateRank enum ordering is: ExactConcrete < ConcreteWithSatisfiedBounds <
    // MoreSpecializedGeneric < LessSpecializedGeneric < DefaultMethod
    // So "less" in enum order means "more specific"
    match a.rank.cmp(&b.rank) {
        std::cmp::Ordering::Less => return CandidateRelation::MoreSpecific,
        std::cmp::Ordering::Greater => return CandidateRelation::LessSpecific,
        std::cmp::Ordering::Equal => {
            // Same rank: need more nuanced comparison
            // For now, treat same-rank candidates as equivalent
            // I9.4.3 will extend this with bound specificity analysis
            CandidateRelation::Equivalent
        }
    }
}

/// Build a dominance graph from candidates.
///
/// Returns a matrix where dominance[i][j] = true if candidate i is more specific than candidate j.
fn build_dominance_graph(candidates: &[Candidate]) -> Vec<Vec<bool>> {
    let n = candidates.len();
    let mut dominance = vec![vec![false; n]; n];

    for i in 0..n {
        for j in 0..n {
            if i != j {
                dominance[i][j] = matches!(
                    compare_candidates(&candidates[i], &candidates[j]),
                    CandidateRelation::MoreSpecific
                );
            }
        }
    }

    dominance
}

/// Find maximal candidates in the dominance graph.
///
/// A candidate is maximal if no other candidate dominates it.
fn find_maximal(dominance: &[Vec<bool>]) -> Vec<usize> {
    let n = dominance.len();
    let mut maximal = Vec::new();

    for i in 0..n {
        let is_dominated = (0..n).any(|j| dominance[j][i]);
        if !is_dominated {
            maximal.push(i);
        }
    }

    maximal
}

/// Select the winner from candidates using partial order ranking.
///
/// I9.4.3: This replaces linear ranking with dominance graph analysis.
///
/// Returns:
/// - Ok(winner) if there is a single maximal candidate
/// - Err(Ambiguous) if there are multiple maximal candidates
/// - Err(NoCandidates) if there are no candidates
pub fn select_winner_partial_order(
    candidates: Vec<Candidate>,
) -> Result<Candidate, SelectionError> {
    if candidates.is_empty() {
        return Err(SelectionError::NoCandidates);
    }

    let dominance = build_dominance_graph(&candidates);
    let maximal_indices = find_maximal(&dominance);

    match maximal_indices.len() {
        0 => Err(SelectionError::NoCandidates),
        1 => Ok(candidates[maximal_indices[0]].clone()),
        n => {
            let names = maximal_indices
                .iter()
                .map(|&i| candidates[i].mir_name.clone())
                .collect();
            Err(SelectionError::Ambiguous {
                best_rank: candidates[maximal_indices[0]].rank,
                count: n,
                names,
            })
        }
    }
}

/// Failure modes when selecting among ranked candidates.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum SelectionError {
    NoCandidates,
    /// Two or more candidates tied at the best rank — coherence violation.
    Ambiguous {
        best_rank: CandidateRank,
        count: usize,
        names: Vec<String>,
    },
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::arena_to_mir::{CandidateRank, CandidateSource};

    fn make_candidate(rank: CandidateRank, mir_name: &str) -> Candidate {
        Candidate {
            rank,
            mir_name: mir_name.to_string(),
            source: CandidateSource::GenericImpl,
            declared_at: 0,
        }
    }

    #[test]
    fn test_compare_candidates_exact_concrete_more_specific() {
        let concrete = make_candidate(CandidateRank::ExactConcrete, "concrete");
        let generic = make_candidate(CandidateRank::LessSpecializedGeneric, "generic");

        let relation = compare_candidates(&concrete, &generic);
        assert_eq!(relation, CandidateRelation::MoreSpecific);
    }

    #[test]
    fn test_compare_candidates_generic_less_specific() {
        let concrete = make_candidate(CandidateRank::ExactConcrete, "concrete");
        let generic = make_candidate(CandidateRank::LessSpecializedGeneric, "generic");

        let relation = compare_candidates(&generic, &concrete);
        assert_eq!(relation, CandidateRelation::LessSpecific);
    }

    #[test]
    fn test_compare_candidates_same_rank_equivalent() {
        let generic1 = make_candidate(CandidateRank::LessSpecializedGeneric, "generic1");
        let generic2 = make_candidate(CandidateRank::LessSpecializedGeneric, "generic2");

        let relation = compare_candidates(&generic1, &generic2);
        assert_eq!(relation, CandidateRelation::Equivalent);
    }

    #[test]
    fn test_select_winner_single_maximal() {
        let candidates = vec![
            make_candidate(CandidateRank::DefaultMethod, "default"),
            make_candidate(CandidateRank::LessSpecializedGeneric, "generic"),
            make_candidate(CandidateRank::ExactConcrete, "concrete"),
        ];

        let winner = select_winner_partial_order(candidates);
        assert!(winner.is_ok());
        assert_eq!(winner.unwrap().rank, CandidateRank::ExactConcrete);
    }

    #[test]
    fn test_select_winner_ambiguous() {
        // Two candidates with same rank (Equivalent relation)
        let candidates = vec![
            make_candidate(CandidateRank::LessSpecializedGeneric, "generic1"),
            make_candidate(CandidateRank::LessSpecializedGeneric, "generic2"),
        ];

        let result = select_winner_partial_order(candidates);
        assert!(matches!(result, Err(SelectionError::Ambiguous { .. })));
    }

    #[test]
    fn test_select_winner_no_candidates() {
        let candidates: Vec<Candidate> = vec![];
        let result = select_winner_partial_order(candidates);
        assert!(matches!(result, Err(SelectionError::NoCandidates)));
    }

    #[test]
    fn test_deterministic_ambiguity() {
        // Ambiguity must be deterministic regardless of input order
        let candidate1 = make_candidate(CandidateRank::LessSpecializedGeneric, "generic1");
        let candidate2 = make_candidate(CandidateRank::LessSpecializedGeneric, "generic2");

        // Order 1: [candidate1, candidate2]
        let result1 = select_winner_partial_order(vec![candidate1.clone(), candidate2.clone()]);

        // Order 2: [candidate2, candidate1]
        let result2 = select_winner_partial_order(vec![candidate2.clone(), candidate1.clone()]);

        // Both should be Ambiguous
        assert!(matches!(result1, Err(SelectionError::Ambiguous { .. })));
        assert!(matches!(result2, Err(SelectionError::Ambiguous { .. })));
    }

    #[test]
    fn test_narrower_pattern_wins() {
        // I9.4.3: impl<T: Printable> should beat impl<T> (bounded > unbounded)
        // For now, this is a placeholder test
        // Full implementation requires bound specificity analysis in compare_candidates

        let unbounded = make_candidate(CandidateRank::LessSpecializedGeneric, "unbounded");
        let bounded = make_candidate(CandidateRank::MoreSpecializedGeneric, "bounded");

        // Currently, MoreSpecializedGeneric > LessSpecializedGeneric by rank
        // This test will be extended when bound specificity is implemented
        let relation = compare_candidates(&bounded, &unbounded);
        assert_eq!(relation, CandidateRelation::MoreSpecific);
    }

    #[test]
    fn test_incomparable_bounds() {
        // I9.4.3: T: Printable vs T: Displayable (no relation between traits)
        // Should result in Ambiguous
        // For now, this is a placeholder test
        // Full implementation requires trait hierarchy analysis

        let printable_bound = make_candidate(CandidateRank::LessSpecializedGeneric, "printable");
        let displayable_bound =
            make_candidate(CandidateRank::LessSpecializedGeneric, "displayable");

        // Currently, same rank = Equivalent
        // This test will be extended when trait hierarchy is implemented
        let relation = compare_candidates(&printable_bound, &displayable_bound);
        assert_eq!(relation, CandidateRelation::Equivalent);
    }

    #[test]
    fn test_no_hidden_tie_breaker() {
        // I9.4.3: No hidden tie breakers (source order, Vec index, etc.)
        // declared_at field must not affect ranking
        let candidate1 = Candidate {
            rank: CandidateRank::LessSpecializedGeneric,
            mir_name: "candidate1".to_string(),
            source: crate::arena_to_mir::CandidateSource::GenericImpl,
            declared_at: 100, // High declared_at
        };

        let candidate2 = Candidate {
            rank: CandidateRank::LessSpecializedGeneric,
            mir_name: "candidate2".to_string(),
            source: crate::arena_to_mir::CandidateSource::GenericImpl,
            declared_at: 0, // Low declared_at
        };

        // declared_at should not affect comparison
        let relation = compare_candidates(&candidate1, &candidate2);
        assert_eq!(relation, CandidateRelation::Equivalent);
    }
}

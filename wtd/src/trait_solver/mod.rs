// Trait Solver Module
// Trait solving and obligation resolution

pub mod error;
pub mod obligation_solver;
pub mod trait_projection;
pub mod normalization;
pub mod candidate_selection;
pub mod integration_tests;

pub use error::{
    TraitError, TraitObligation, TraitGoal, Solution, ObligationOrigin,
    TraitRef, AssociatedType, Candidate,
};
pub use obligation_solver::ObligationSolver;
pub use trait_projection::TraitProjection;
pub use normalization::Normalizer;
pub use candidate_selection::{CandidateSelector, TraitImplRegistry};

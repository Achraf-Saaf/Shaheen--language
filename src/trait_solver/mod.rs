// Trait Solver Module
// Trait solving and obligation resolution

pub mod error;
pub mod obligation_solver;

pub use error::{
    AssociatedType, Candidate, ObligationOrigin, Solution, TraitError, TraitGoal, TraitObligation,
    TraitRef,
};
pub use obligation_solver::ObligationSolver;

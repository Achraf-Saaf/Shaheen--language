// Trait Solver Module
// Trait solving and obligation resolution

pub mod error;
pub mod obligation_solver;

pub use error::{
    TraitError, TraitObligation, TraitGoal, Solution, ObligationOrigin,
    TraitRef, AssociatedType, Candidate,
};
pub use obligation_solver::ObligationSolver;

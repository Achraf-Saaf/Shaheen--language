//! Effect System for Shahin - comprehensive side-effect tracking.
//!
//! This module provides:
//! - effect.rs: Hierarchical effect definitions
//! - lattice.rs: Lattice operations for effect types
//! - inference.rs: Effect inference engine
//! - verifier.rs: Effect verification

mod effect;
mod lattice;

pub mod callgraph;

pub use effect::{EffectKind, EffectSet, EffectSignature};
pub use lattice::{EffectLattice, LatticeElement};

/// Effect inference for MIR functions
pub struct EffectInference;

impl EffectInference {
    /// Create a new effect inference engine
    pub fn new() -> Self {
        EffectInference
    }
    
    /// Infer effects for a function (placeholder)
    pub fn infer(&self) -> EffectSet {
        EffectSet::pure()
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    
    #[test]
    fn test_effect_module_integration() {
        let set = EffectSet::pure();
        assert!(set.is_pure());
    }
}
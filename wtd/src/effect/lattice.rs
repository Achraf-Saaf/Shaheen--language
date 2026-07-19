//! Effect Lattice for Shahin.
//!
//! Provides lattice operations for effect type system:
//! - Join (least upper bound)
//! - Meet (greatest lower bound)
//! - Partial order relationships

use super::effect::EffectKind;

/// Effect lattice operations
pub trait EffectLattice {
    /// Find the least upper bound (join) of two effects
    fn join(&self, other: &Self) -> Self;
    
    /// Find the greatest lower bound (meet)
    fn meet(&self, other: &Self) -> Self;
    
    /// Check if one effect is less than or equal to another
    fn leq(&self, other: &Self) -> bool;
}

/// Lattice element for effects
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub struct LatticeElement {
    pub kind: EffectKind,
}

impl LatticeElement {
    /// Create a new lattice element
    pub fn new(kind: EffectKind) -> Self {
        LatticeElement { kind }
    }
}

impl EffectLattice for LatticeElement {
    fn join(&self, other: &Self) -> Self {
        // The join is the maximum effect
        if self.kind >= other.kind {
            LatticeElement::new(self.kind)
        } else {
            LatticeElement::new(other.kind)
        }
    }
    
    fn meet(&self, other: &Self) -> Self {
        // The meet is the minimum effect
        if self.kind <= other.kind {
            LatticeElement::new(self.kind)
        } else {
            LatticeElement::new(other.kind)
        }
    }
    
    fn leq(&self, other: &Self) -> bool {
        self.kind <= other.kind
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    
    #[test]
    fn test_effect_join() {
        let pure = LatticeElement::new(EffectKind::Pure);
        let read = LatticeElement::new(EffectKind::Read);
        let write = LatticeElement::new(EffectKind::Write);
        
        assert_eq!(pure.join(&read).kind, EffectKind::Read);
        assert_eq!(read.join(&write).kind, EffectKind::Write);
    }
    
    #[test]
    fn test_effect_meet() {
        let pure = LatticeElement::new(EffectKind::Pure);
        let read = LatticeElement::new(EffectKind::Read);
        
        assert_eq!(pure.meet(&read).kind, EffectKind::Pure);
        assert_eq!(read.meet(&pure).kind, EffectKind::Pure);
    }
    
    #[test]
    fn test_effect_ordering() {
        let pure = LatticeElement::new(EffectKind::Pure);
        let read = LatticeElement::new(EffectKind::Read);
        let write = LatticeElement::new(EffectKind::Write);
        
        assert!(pure.leq(&read));
        assert!(read.leq(&write));
        assert!(pure.leq(&write));
    }
}
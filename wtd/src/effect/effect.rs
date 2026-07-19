//! Hierarchical Effect Definitions for Shahin.
//!
//! Defines effect types that track side-effects at compile time with a hierarchical model:
//! - Pure: No side effects
//! - Read: Reads memory without mutation
//! - Write: Writes memory (requires &mut)
//! - Alloc: Memory allocation
//! - Dealloc: Memory deallocation
//! - IO: Input/output operations
//! - Throw: Exception throwing
//! - Coroutine: Suspension points
//! - Kernel: Kernel-level operations
//! - SIMD: SIMD/vector operations
//! - DMA: Direct Memory Access operations
//! - Interrupt: Interrupt handling operations

use std::fmt;

/// Effect kind - the base effect categories with hierarchical ordering
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub enum EffectKind {
    /// No observable side effects (base of hierarchy)
    Pure,
    /// Reads memory (immutable borrow)
    Read,
    /// Writes memory (mutable borrow)
    Write,
    /// Memory allocation
    Alloc,
    /// Memory deallocation
    Dealloc,
    /// Input/output operations
    IO,
    /// Exception throwing
    Throw,
    /// Suspension points (coroutines)
    Coroutine,
    /// Kernel-level operations (system calls, privileged operations)
    Kernel,
    /// SIMD/vector operations (hardware acceleration)
    SIMD,
    /// Direct Memory Access operations (DMA transfers)
    DMA,
    /// Interrupt handling operations (ISR, interrupt management)
    Interrupt,
}

impl fmt::Display for EffectKind {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            EffectKind::Pure => write!(f, "خالص"),
            EffectKind::Read => write!(f, "قراءة"),
            EffectKind::Write => write!(f, "كتابة"),
            EffectKind::Alloc => write!(f, "تخصيص"),
            EffectKind::Dealloc => write!(f, "تحرير"),
            EffectKind::IO => write!(f, "إدخال_إخراج"),
            EffectKind::Throw => write!(f, "رمي"),
            EffectKind::Coroutine => write!(f, "تعليق"),
            EffectKind::Kernel => write!(f, "نواة"),
            EffectKind::SIMD => write!(f, "simd"),
            EffectKind::DMA => write!(f, "dma"),
            EffectKind::Interrupt => write!(f, "مقاطعة"),
        }
    }
}

/// Effect set - combining multiple effects
#[derive(Debug, Clone, Default)]
pub struct EffectSet {
    /// Individual effects
    effects: Vec<EffectKind>,
}

impl EffectSet {
    /// Create an empty effect set
    pub fn new() -> Self {
        EffectSet { effects: Vec::new() }
    }
    
    /// Create a pure effect set
    pub fn pure() -> Self {
        EffectSet { effects: vec![EffectKind::Pure] }
    }
    
    /// Add an effect
    pub fn add(&mut self, effect: EffectKind) {
        if !self.effects.contains(&effect) {
            self.effects.push(effect);
        }
    }
    
    /// Check if the set has an effect
    pub fn has(&self, effect: EffectKind) -> bool {
        self.effects.contains(&effect)
    }
    
    /// Union of two effect sets
    pub fn union(&mut self, other: &EffectSet) {
        for effect in &other.effects {
            self.add(*effect);
        }
    }
    
    /// Get all effects
    pub fn effects(&self) -> &[EffectKind] {
        &self.effects
    }
    
    /// Check if pure
    pub fn is_pure(&self) -> bool {
        self.effects.len() == 1 && self.effects[0] == EffectKind::Pure
    }
}

/// Effect signature for a function
#[derive(Debug, Clone)]
pub struct EffectSignature {
    /// The maximum effect this function can have
    pub max_effect: EffectKind,
    /// All effects in the set
    pub effects: EffectSet,
}

impl Default for EffectSignature {
    fn default() -> Self {
        EffectSignature {
            max_effect: EffectKind::Pure,
            effects: EffectSet::pure(),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    
    #[test]
    fn test_effect_kind_ordering() {
        assert!(EffectKind::Pure < EffectKind::Read);
        assert!(EffectKind::Read < EffectKind::Write);
        assert!(EffectKind::Write < EffectKind::IO);
        assert!(EffectKind::IO < EffectKind::Kernel);
        assert!(EffectKind::Kernel < EffectKind::SIMD);
        assert!(EffectKind::SIMD < EffectKind::DMA);
        assert!(EffectKind::DMA < EffectKind::Interrupt);
    }
    
    #[test]
    fn test_effect_set_pure() {
        let set = EffectSet::pure();
        assert!(set.is_pure());
        assert!(set.has(EffectKind::Pure));
    }
    
    #[test]
    fn test_effect_set_union() {
        let mut set1 = EffectSet::pure();
        let mut set2 = EffectSet::new();
        set2.add(EffectKind::Read);
        
        set1.union(&set2);
        assert!(set1.has(EffectKind::Pure));
        assert!(set1.has(EffectKind::Read));
    }
    
    #[test]
    fn test_hierarchical_effects() {
        let mut set = EffectSet::new();
        set.add(EffectKind::Kernel);
        set.add(EffectKind::SIMD);
        set.add(EffectKind::DMA);
        set.add(EffectKind::Interrupt);
        
        assert!(set.has(EffectKind::Kernel));
        assert!(set.has(EffectKind::SIMD));
        assert!(set.has(EffectKind::DMA));
        assert!(set.has(EffectKind::Interrupt));
    }
}
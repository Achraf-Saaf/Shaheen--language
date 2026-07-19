//! Effect system skeleton for Shahin.
//!
//! Tracks side-effects at the function level:
//!   - `Pure`: No side effects (pure computation)
//!   - `Mutable`: Mutates local state
//!   - `Unsafe`: Unsafe operations
//!   - `IO`: Input/output operations
//!
//! Phase 0: Structure only — no execution (to be wired into the arena passes later).

use crate::intern::SymbolId;
use std::collections::HashMap;

/// The effect a function may have.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub enum Effect {
    /// No side effects — deterministic, referentially transparent.
    Pure,
    /// Mutates local state (variables, fields).
    Mutable,
    /// Performs unsafe operations.
    Unsafe,
    /// Input/output (printing, file read, network).
    IO,
}

impl Effect {
    /// Returns true if `self` is a subset of `other`'s effects.
    pub fn is_subset_of(&self, other: &Effect) -> bool {
        *self <= *other
    }
}

impl std::fmt::Display for Effect {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            Effect::Pure => write!(f, "خالص"),
            Effect::Mutable => write!(f, "متغير"),
            Effect::Unsafe => write!(f, "غير_آمن"),
            Effect::IO => write!(f, "إدخال_إخراج"),
        }
    }
}

/// Effect signature of a function: the maximum effect it may have.
#[derive(Debug, Clone)]
pub struct EffectSignature {
    pub effect: Effect,
}

/// Registry of function effect signatures.
#[derive(Debug, Clone)]
pub struct EffectRegistry {
    functions: HashMap<SymbolId, EffectSignature>,
}

impl EffectRegistry {
    pub fn new() -> Self {
        EffectRegistry {
            functions: HashMap::new(),
        }
    }

    pub fn register(&mut self, name: SymbolId, effect: Effect) {
        self.functions.insert(name, EffectSignature { effect });
    }

    pub fn get(&self, name: SymbolId) -> Option<&EffectSignature> {
        self.functions.get(&name)
    }

    pub fn set_effect(&mut self, name: SymbolId, effect: Effect) {
        self.functions.insert(name, EffectSignature { effect });
    }

    pub fn iter(&self) -> impl Iterator<Item = (&SymbolId, &EffectSignature)> {
        self.functions.iter()
    }
}

impl Default for EffectRegistry {
    fn default() -> Self {
        Self::new()
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::intern::InternPool;

    #[test]
    fn test_effect_ordering() {
        assert!(Effect::Pure < Effect::Mutable);
        assert!(Effect::Mutable < Effect::Unsafe);
        assert!(Effect::Unsafe < Effect::IO);
        assert!(Effect::Pure.is_subset_of(&Effect::IO));
    }

    #[test]
    fn test_effect_registry() {
        let mut reg = EffectRegistry::new();
        let mut pool = InternPool::new();
        let name = pool.intern("foo");
        reg.register(name, Effect::Pure);
        assert_eq!(reg.get(name).unwrap().effect, Effect::Pure);
        reg.set_effect(name, Effect::IO);
        assert_eq!(reg.get(name).unwrap().effect, Effect::IO);
    }

    #[test]
    fn test_effect_display() {
        assert_eq!(format!("{}", Effect::Pure), "خالص");
        assert_eq!(format!("{}", Effect::Mutable), "متغير");
    }
}

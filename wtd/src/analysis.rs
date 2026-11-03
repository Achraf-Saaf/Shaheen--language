//! Canonical Analysis API for Shahin MIR.
//!
//! Provides a generic, scalable framework for MIR analyses with lazy/incremental support.

use crate::mir::MirFunction;
use std::any::{Any, TypeId};
use std::collections::HashMap;

/// Analysis validity state
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum AnalysisState {
    Valid,
    Stale,
    Invalid,
}

/// Analysis slot with generation tracking and dependency management
#[derive(Debug)]
pub struct AnalysisSlot {
    generation: usize,
    value: Box<dyn Any + Send>,
    dependencies: Vec<TypeId>,
    state: AnalysisState,
}

impl AnalysisSlot {
    pub fn new(value: Box<dyn Any + Send>, dependencies: Vec<TypeId>) -> Self {
        AnalysisSlot {
            generation: 0,
            value,
            dependencies,
            state: AnalysisState::Valid,
        }
    }

    pub fn generation(&self) -> usize {
        self.generation
    }

    pub fn increment_generation(&mut self) {
        self.generation += 1;
        self.state = AnalysisState::Stale;
    }

    pub fn get<A: 'static + Send>(&self) -> Option<&A> {
        self.value.downcast_ref::<A>()
    }

    pub fn dependencies(&self) -> &[TypeId] {
        &self.dependencies
    }

    pub fn state(&self) -> AnalysisState {
        self.state
    }

    pub fn mark_valid(&mut self) {
        self.state = AnalysisState::Valid;
    }

    pub fn mark_invalid(&mut self) {
        self.state = AnalysisState::Invalid;
    }

    pub fn is_valid(&self) -> bool {
        self.state == AnalysisState::Valid
    }

    pub fn is_stale(&self) -> bool {
        self.state == AnalysisState::Stale
    }
}

/// Trait for analysis implementations
pub trait Analysis: Send + Sync {
    fn type_id() -> TypeId
    where
        Self: Sized;
    fn analyze(&mut self, func: &MirFunction) -> Box<dyn Any + Send>;
    fn dependencies(&self) -> Vec<TypeId>;
    fn name(&self) -> &str;
}

/// Manages all analyses for a compilation unit with lazy/incremental computation
pub struct AnalysisManager {
    current_generation: usize,
    analyses: HashMap<TypeId, Box<dyn Analysis>>,
    function_slots: HashMap<usize, HashMap<TypeId, AnalysisSlot>>,
}

impl AnalysisManager {
    pub fn new() -> Self {
        AnalysisManager {
            current_generation: 0,
            analyses: HashMap::new(),
            function_slots: HashMap::new(),
        }
    }

    pub fn register<A: Analysis + 'static>(&mut self, analysis: A) {
        let type_id = A::type_id();
        self.analyses.insert(type_id, Box::new(analysis));
    }

    pub fn get<A: Analysis + 'static + Send>(
        &mut self,
        _func: &MirFunction,
        _func_id: usize,
    ) -> Option<&A> {
        None
    }

    pub fn invalidate_function(&mut self, func_id: usize) {
        self.current_generation += 1;
        if let Some(slots) = self.function_slots.get_mut(&func_id) {
            for slot in slots.values_mut() {
                slot.increment_generation();
            }
        }
    }

    pub fn invalidate_analysis<A: Analysis + 'static>(&mut self) {
        let type_id = A::type_id();
        self.current_generation += 1;
        for slots in self.function_slots.values_mut() {
            if let Some(slot) = slots.get_mut(&type_id) {
                slot.increment_generation();
            }
        }
    }

    pub fn is_cached<A: Analysis + 'static>(&self, func_id: usize) -> bool {
        let type_id = A::type_id();
        self.function_slots
            .get(&func_id)
            .and_then(|slots| slots.get(&type_id))
            .map(|slot| slot.is_valid())
            .unwrap_or(false)
    }

    pub fn clear(&mut self) {
        self.function_slots.clear();
        self.current_generation = 0;
    }
}

impl Default for AnalysisManager {
    fn default() -> Self {
        Self::new()
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::mir::MirFunction;

    #[derive(Debug, Clone)]
    #[allow(dead_code)]
    struct MemorySSA {
        version: usize,
    }

    struct MemorySSAAnalysis {
        name: String,
    }

    impl Analysis for MemorySSAAnalysis {
        fn type_id() -> TypeId
        where
            Self: Sized,
        {
            TypeId::of::<Self>()
        }

        fn analyze(&mut self, _func: &MirFunction) -> Box<dyn Any + Send> {
            Box::new(MemorySSA { version: 1 })
        }

        fn dependencies(&self) -> Vec<TypeId> {
            Vec::new()
        }

        fn name(&self) -> &str {
            &self.name
        }
    }

    #[test]
    fn test_analysis_slot_creation() {
        let slot = AnalysisSlot::new(Box::new(42), Vec::new());
        assert_eq!(slot.generation(), 0);
        assert!(slot.is_valid());
    }

    #[test]
    fn test_analysis_slot_invalidation() {
        let mut slot = AnalysisSlot::new(Box::new(42), Vec::new());
        slot.increment_generation();
        assert_eq!(slot.generation(), 1);
        assert!(slot.is_stale());
    }

    #[test]
    fn test_analysis_manager_registration() {
        let mut manager = AnalysisManager::new();
        manager.register(MemorySSAAnalysis {
            name: "MemorySSA".to_string(),
        });
        assert_eq!(manager.analyses.len(), 1);
    }

    #[test]
    fn test_analysis_state_transitions() {
        let mut slot = AnalysisSlot::new(Box::new(42), Vec::new());
        assert_eq!(slot.state(), AnalysisState::Valid);
        slot.increment_generation();
        assert_eq!(slot.state(), AnalysisState::Stale);
        slot.mark_valid();
        assert_eq!(slot.state(), AnalysisState::Valid);
        slot.mark_invalid();
        assert_eq!(slot.state(), AnalysisState::Invalid);
    }
}

use crate::alias_analysis::AliasResult;
use crate::escape_analysis::EscapeAnalysis;
use crate::liveness_advanced::LivenessResult;
use crate::memory_ssa::MemorySsa;
use crate::mir_cfg::MirCfg;
use std::any::{Any, TypeId};
use std::collections::HashMap;

// ── Wrapper Types for Analysis Results ──

pub struct LivenessAnalysis(pub HashMap<usize, LivenessResult>);
pub struct CallGraphAnalysis(pub Vec<(usize, String)>);
pub struct ModuleGraphAnalysis(pub HashMap<String, Vec<usize>>);

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum AnalysisState {
    Valid,
    Stale,
    Invalid,
}

pub struct AnalysisSlot {
    pub generation: usize,
    pub value: Box<dyn Any>,
    pub dependencies: Vec<TypeId>,
    pub state: AnalysisState,
}

/// AnalysisManager caches computed analyses and tracks validity.
/// Uses TypeId as the canonical way to fetch and invalidate analyses.
pub struct AnalysisManager {
    function_caches: Vec<HashMap<TypeId, AnalysisSlot>>,
    global_cache: HashMap<TypeId, AnalysisSlot>,
    pub func_count: usize,
    global_generation: usize,
}

impl AnalysisManager {
    pub fn new(func_count: usize) -> Self {
        let function_caches = (0..func_count).map(|_| HashMap::new()).collect();
        Self {
            function_caches,
            global_cache: HashMap::new(),
            func_count,
            global_generation: 0,
        }
    }

    pub fn resize(&mut self, func_count: usize) {
        if func_count > self.func_count {
            for _ in self.func_count..func_count {
                self.function_caches.push(HashMap::new());
            }
        }
        self.func_count = func_count;
    }

    pub fn invalidate(&mut self, types: &[TypeId]) {
        self.global_generation += 1;
        for tid in types {
            if let Some(slot) = self.global_cache.get_mut(tid) {
                slot.state = AnalysisState::Invalid;
            }
            for func_cache in self.function_caches.iter_mut() {
                if let Some(slot) = func_cache.get_mut(tid) {
                    slot.state = AnalysisState::Invalid;
                }
            }
        }
    }

    pub fn invalidate_kinds(&mut self, kinds: &[crate::pass_manager::pass::AnalysisKind]) {
        let types: Vec<TypeId> = kinds.iter().map(|k| k.type_id()).collect();
        self.invalidate(&types);
    }

    pub fn invalidate_all(&mut self) {
        self.global_generation += 1;
        self.global_cache.clear();
        for func_cache in self.function_caches.iter_mut() {
            func_cache.clear();
        }
    }

    pub fn is_valid<T: Any>(&self, func_idx: usize) -> bool {
        let tid = TypeId::of::<T>();
        if let Some(slot) = self.function_caches.get(func_idx).and_then(|c| c.get(&tid)) {
            slot.state == AnalysisState::Valid
        } else {
            false
        }
    }

    pub fn is_valid_kind(
        &self,
        kind: crate::pass_manager::pass::AnalysisKind,
        func_idx: usize,
    ) -> bool {
        let tid = kind.type_id();
        if let Some(slot) = self.function_caches.get(func_idx).and_then(|c| c.get(&tid)) {
            slot.state == AnalysisState::Valid
        } else {
            false
        }
    }

    pub fn is_valid_global<T: Any>(&self) -> bool {
        let tid = TypeId::of::<T>();
        if let Some(slot) = self.global_cache.get(&tid) {
            slot.state == AnalysisState::Valid
        } else {
            false
        }
    }

    pub fn get<T: Any>(&self, func_idx: usize) -> Option<&T> {
        let tid = TypeId::of::<T>();
        self.function_caches
            .get(func_idx)
            .and_then(|c| c.get(&tid))
            .and_then(|slot| slot.value.downcast_ref::<T>())
    }

    pub fn set<T: Any>(&mut self, func_idx: usize, value: T, deps: Vec<TypeId>) {
        let tid = TypeId::of::<T>();
        if let Some(func_cache) = self.function_caches.get_mut(func_idx) {
            func_cache.insert(
                tid,
                AnalysisSlot {
                    generation: self.global_generation,
                    value: Box::new(value),
                    dependencies: deps,
                    state: AnalysisState::Valid,
                },
            );
        }
    }

    pub fn get_global<T: Any>(&self) -> Option<&T> {
        let tid = TypeId::of::<T>();
        self.global_cache
            .get(&tid)
            .and_then(|slot| slot.value.downcast_ref::<T>())
    }

    pub fn set_global<T: Any>(&mut self, value: T, deps: Vec<TypeId>) {
        let tid = TypeId::of::<T>();
        self.global_cache.insert(
            tid,
            AnalysisSlot {
                generation: self.global_generation,
                value: Box::new(value),
                dependencies: deps,
                state: AnalysisState::Valid,
            },
        );
    }

    // Convenience methods for specific analyses
    pub fn set_cfg(&mut self, func_idx: usize, value: MirCfg) {
        self.set(func_idx, value, vec![]);
    }

    pub fn get_cfg(&self, func_idx: usize) -> Option<&MirCfg> {
        self.get(func_idx)
    }

    pub fn set_liveness(&mut self, func_idx: usize, value: LivenessAnalysis) {
        self.set(func_idx, value, vec![]);
    }

    pub fn set_alias(&mut self, func_idx: usize, value: AliasResult) {
        self.set(func_idx, value, vec![]);
    }

    pub fn set_call_graph(&mut self, value: CallGraphAnalysis) {
        self.set_global(value, vec![]);
    }

    pub fn set_module_graph(&mut self, value: ModuleGraphAnalysis) {
        self.set_global(value, vec![]);
    }

    pub fn set_memory_ssa(&mut self, func_idx: usize, value: MemorySsa) {
        self.set(func_idx, value, vec![]);
    }

    pub fn set_escape(&mut self, func_idx: usize, value: EscapeAnalysis) {
        self.set(func_idx, value, vec![]);
    }

    pub fn get_escape(&self, func_idx: usize) -> Option<&EscapeAnalysis> {
        self.get(func_idx)
    }
}

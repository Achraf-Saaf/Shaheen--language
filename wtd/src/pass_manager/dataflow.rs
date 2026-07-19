use std::collections::HashMap;
use crate::mir::{BlockId, MirFunction};
use crate::mir_cfg::MirCfg;

/// A generalized framework for Data Flow Analysis.
/// Supports both Forward and Backward analyses.

/// Trait for a Forward Data Flow Analysis (e.g., Reaching Definitions, Alias Analysis).
pub trait ForwardAnalysis<Fact: Clone + Eq> {
    /// Initial fact for the entry block
    fn entry_fact(&self) -> Fact;
    
    /// Initial fact for all other blocks
    fn initial_fact(&self) -> Fact;
    
    /// The meet/join operator (e.g., Union or Intersection)
    fn meet(&self, facts: &mut impl Iterator<Item = Fact>) -> Fact;
    
    /// The transfer function for a basic block: OUT[b] = f_b(IN[b])
    fn transfer(&self, block_id: BlockId, in_fact: &Fact, mir: &MirFunction) -> Fact;
}

/// Trait for a Backward Data Flow Analysis (e.g., Liveness Analysis).
pub trait BackwardAnalysis<Fact: Clone + Eq> {
    /// Initial fact for the exit block(s)
    fn exit_fact(&self) -> Fact;
    
    /// Initial fact for all other blocks
    fn initial_fact(&self) -> Fact;
    
    /// The meet/join operator (e.g., Union or Intersection)
    fn meet(&self, facts: &mut impl Iterator<Item = Fact>) -> Fact;
    
    /// The transfer function for a basic block: IN[b] = f_b(OUT[b])
    fn transfer(&self, block_id: BlockId, out_fact: &Fact, mir: &MirFunction) -> Fact;
}

/// A generic iterative solver for Data Flow Analysis.
pub struct DataFlowSolver;

impl DataFlowSolver {
    /// Solve a forward data flow problem
    pub fn solve_forward<Fact: Clone + Eq, A: ForwardAnalysis<Fact>>(
        analysis: &A,
        mir: &MirFunction,
        cfg: &MirCfg,
    ) -> (HashMap<BlockId, Fact>, HashMap<BlockId, Fact>) {
        let mut in_facts = HashMap::new();
        let mut out_facts = HashMap::new();
        
        // Initialize
        for &block in &cfg.reachable {
            if block == cfg.entry {
                out_facts.insert(block, analysis.entry_fact());
            } else {
                out_facts.insert(block, analysis.initial_fact());
            }
            in_facts.insert(block, analysis.initial_fact());
        }
        
        // Iterative fixed-point solver
        let mut changed = true;
        while changed {
            changed = false;
            
            // Should preferably iterate in reverse post-order for forward analysis,
            // but arbitrary order works (just slower).
            for &block in &cfg.reachable {
                if block == cfg.entry {
                    in_facts.insert(block, analysis.entry_fact());
                } else {
                    let preds = cfg.preds.get(&block).map(|v| v.as_slice()).unwrap_or(&[]);
                    let pred_facts: Vec<Fact> = preds.iter()
                        .filter_map(|p| out_facts.get(p))
                        .cloned()
                        .collect();
                    if !pred_facts.is_empty() {
                        let mut iter = pred_facts.into_iter();
                        in_facts.insert(block, analysis.meet(&mut iter));
                    }
                }
                
                let old_out = out_facts.get(&block).cloned().unwrap_or_else(|| analysis.initial_fact());
                let new_out = analysis.transfer(block, in_facts.get(&block).unwrap(), mir);
                
                if new_out != old_out {
                    out_facts.insert(block, new_out);
                    changed = true;
                }
            }
        }
        
        (in_facts, out_facts)
    }

    /// Solve a backward data flow problem
    pub fn solve_backward<Fact: Clone + Eq, A: BackwardAnalysis<Fact>>(
        analysis: &A,
        mir: &MirFunction,
        cfg: &MirCfg,
    ) -> (HashMap<BlockId, Fact>, HashMap<BlockId, Fact>) {
        let mut in_facts = HashMap::new();
        let mut out_facts = HashMap::new();
        
        // Initialize
        for &block in &cfg.reachable {
            // Find if it's an exit block (no successors)
            let succs = cfg.succs.get(&block).map(|v| v.as_slice()).unwrap_or(&[]);
            if succs.is_empty() || block == mir.return_block.unwrap_or(usize::MAX) {
                in_facts.insert(block, analysis.exit_fact());
            } else {
                in_facts.insert(block, analysis.initial_fact());
            }
            out_facts.insert(block, analysis.initial_fact());
        }
        
        // Iterative fixed-point solver
        let mut changed = true;
        
        let mut sorted_blocks: Vec<BlockId> = cfg.reachable.iter().copied().collect();
        sorted_blocks.sort(); // Iterate by block ID to have deterministic backward traversal
        
        while changed {
            changed = false;
            
            // Iterating backwards
            for &block in sorted_blocks.iter().rev() {
                let succs = cfg.succs.get(&block).map(|v| v.as_slice()).unwrap_or(&[]);
                
                if succs.is_empty() || block == mir.return_block.unwrap_or(usize::MAX) {
                    out_facts.insert(block, analysis.exit_fact());
                } else {
                    let succ_facts: Vec<Fact> = succs.iter()
                        .filter_map(|s| in_facts.get(s))
                        .cloned()
                        .collect();
                    if !succ_facts.is_empty() {
                        let mut iter = succ_facts.into_iter();
                        out_facts.insert(block, analysis.meet(&mut iter));
                    }
                }
                
                let old_in = in_facts.get(&block).cloned().unwrap_or_else(|| analysis.initial_fact());
                let new_in = analysis.transfer(block, out_facts.get(&block).unwrap(), mir);
                
                if new_in != old_in {
                    in_facts.insert(block, new_in);
                    changed = true;
                }
            }
        }
        
        (in_facts, out_facts)
    }
}

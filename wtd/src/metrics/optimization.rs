use crate::mir::MirFunction;

#[derive(Debug, Clone, Default)]
pub struct OptimizationReport {
    pub before_blocks: usize,
    pub before_instructions: usize,
    pub after_blocks: usize,
    pub after_instructions: usize,
    // Per-pass stats
    pub constant_folding_removed: usize,
    pub dce_removed: usize,
    pub cfg_simplified_blocks: usize,
    pub copy_propagation_applied: usize,
}

impl OptimizationReport {
    pub fn before(functions: &[MirFunction]) -> Self {
        let mut r = Self::default();
        for f in functions {
            r.before_blocks += f.blocks.len();
            for b in &f.blocks {
                r.before_instructions += b.instructions.len();
            }
        }
        r
    }
    pub fn after(&mut self, functions: &[MirFunction]) {
        for f in functions {
            self.after_blocks += f.blocks.len();
            for b in &f.blocks {
                self.after_instructions += b.instructions.len();
            }
        }
    }
    pub fn instruction_reduction_pct(&self) -> f64 {
        if self.before_instructions == 0 {
            return 0.0;
        }
        ((self.before_instructions - self.after_instructions) as f64
            / self.before_instructions as f64)
            * 100.0
    }
    pub fn block_reduction_pct(&self) -> f64 {
        if self.before_blocks == 0 {
            return 0.0;
        }
        ((self.before_blocks - self.after_blocks) as f64 / self.before_blocks as f64) * 100.0
    }
}

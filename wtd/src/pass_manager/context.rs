use crate::metrics::CompilerMetrics;
use crate::mir::{BlockId, DropId, MirFunction};
use crate::ownership_gate::GateReport;

/// Debug flags for controlling pass dumping and stopping
#[derive(Debug, Clone, Default)]
pub struct DebugFlags {
    /// Dump MIR before running the named pass
    pub dump_before: Option<String>,
    /// Dump MIR after running the named pass
    pub dump_after: Option<String>,
    /// Stop compilation after the named pass
    pub stop_after: Option<String>,
    /// Enable verbose diagnostic output
    pub verbose: bool,
}

/// Shared context passed to every pass in the pipeline.
/// Analagous to LLVM's `AnalysisManager` + `ModuleAnalysisManager` combined.
pub struct PassContext<'a> {
    /// MIR functions being compiled
    pub mir_functions: &'a mut Vec<MirFunction>,
    /// Compiler metrics collector
    pub metrics: &'a mut CompilerMetrics,
    /// Accumulated diagnostic messages
    pub diagnostics: &'a mut Vec<String>,
    /// Debug flags controlling dump/stop behavior
    pub debug_flags: &'a DebugFlags,
    /// Name of the currently executing pass (set by the manager)
    pub current_pass: String,
    /// Phase or pipeline name for grouping
    pub pipeline_stage: String,
    /// The M6 Ownership Gate tri-state authority channel (contract §1.1 / AC-2):
    /// published by `OwnershipForward::run_pass`; the driver consumes
    /// `verdict` here — NOT `PassResult.success`.
    pub ownership_gate_report: Option<GateReport>,
}

impl<'a> PassContext<'a> {
    pub fn new(
        mir_functions: &'a mut Vec<MirFunction>,
        metrics: &'a mut CompilerMetrics,
        diagnostics: &'a mut Vec<String>,
        debug_flags: &'a DebugFlags,
    ) -> Self {
        Self {
            mir_functions,
            metrics,
            diagnostics,
            debug_flags,
            current_pass: String::new(),
            pipeline_stage: String::new(),
            ownership_gate_report: None,
        }
    }

    /// Dump MIR in JSON format for debugging
    pub fn dump_mir(&self) {
        for func in self.mir_functions.iter() {
            println!("{}", func.to_json());
        }
    }

    /// Check if we should stop after the current pass
    pub fn should_stop(&self) -> bool {
        self.debug_flags
            .stop_after
            .as_ref()
            .is_some_and(|name| name == &self.current_pass)
    }

    /// Check if we should dump before the current pass
    pub fn should_dump_before(&self) -> bool {
        self.debug_flags
            .dump_before
            .as_ref()
            .is_some_and(|name| name == &self.current_pass)
    }

    /// Check if we should dump after the current pass
    pub fn should_dump_after(&self) -> bool {
        self.debug_flags
            .dump_after
            .as_ref()
            .is_some_and(|name| name == &self.current_pass)
    }

    /// Snapshot every function's emitted destruction sites as
    /// `(DropId, BlockId)` for the generic whole-block-removal guard
    /// (owner condition 3).
    ///
    /// This is the **single source of truth** shared by EVERY pass-execution
    /// entry point (`PassManager::run_pass_internal` and `Pipeline::run`), so no
    /// executor can silently omit the guard (G1). Take this immediately before
    /// running a pass; pair it with [`Self::retire_whole_block_removals`] after.
    pub fn snapshot_drop_sites(&self) -> Vec<Vec<(DropId, BlockId)>> {
        self.mir_functions
            .iter()
            .map(|f| f.drop_block_map())
            .collect()
    }

    /// Apply the generic whole-block-removal guard (owner condition 3) after a
    /// pass has run, given the pre-pass snapshot from
    /// [`Self::snapshot_drop_sites`].
    ///
    /// A site is retired **iff its identity AND its block both vanished**. An
    /// intra-block loss (block still present) is deliberately NOT retired, so it
    /// remains an evidence gap. Idempotent with any explicit retirement the pass
    /// performed itself. Every executor must call this — see G1.
    pub fn retire_whole_block_removals(&mut self, before: &[Vec<(DropId, BlockId)>]) {
        for (func, snapshot) in self.mir_functions.iter_mut().zip(before.iter()) {
            if !snapshot.is_empty() {
                let _ = func.retire_whole_block_removals(snapshot);
            }
        }
    }
}

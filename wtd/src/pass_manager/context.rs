use crate::metrics::CompilerMetrics;
use crate::mir::MirFunction;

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
    /// Type context for MIR types
    pub type_context: Option<&'a mut crate::type_context::TypeContext>,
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
}

impl<'a> PassContext<'a> {
    pub fn new(
        mir_functions: &'a mut Vec<MirFunction>,
        type_context: Option<&'a mut crate::type_context::TypeContext>,
        metrics: &'a mut CompilerMetrics,
        diagnostics: &'a mut Vec<String>,
        debug_flags: &'a DebugFlags,
    ) -> Self {
        Self {
            mir_functions,
            type_context,
            metrics,
            diagnostics,
            debug_flags,
            current_pass: String::new(),
            pipeline_stage: String::new(),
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
}

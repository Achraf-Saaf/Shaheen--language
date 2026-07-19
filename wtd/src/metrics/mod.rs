pub mod counters;
pub mod json;
pub mod memory;
pub mod optimization;
pub mod report;
pub mod timer;

use crate::ast::Program;
use crate::ast_arena::Node;
use crate::intern::Arena;
use crate::mir::MirFunction;
use counters::CompilerCounters;
use memory::MemoryMetrics;
use optimization::OptimizationReport;
use timer::{PhaseTimers, Stopwatch};

/// Central metrics collection for a single compilation run
#[derive(Debug, Clone)]
pub struct CompilerMetrics {
    pub timers: PhaseTimers,
    pub memory: MemoryMetrics,
    pub counters: CompilerCounters,
    pub optimization: OptimizationReport,
    /// Per-pass timing: (pass_name, elapsed_ms)
    pub pass_timings: Vec<(String, f64)>,
}

impl CompilerMetrics {
    pub fn new() -> Self {
        Self {
            timers: PhaseTimers::default(),
            memory: MemoryMetrics::default(),
            counters: CompilerCounters::default(),
            optimization: OptimizationReport::default(),
            pass_timings: Vec::new(),
        }
    }

    /// Record timing by providing a stopwatch that was started at phase start
    pub fn record_timing(&mut self, field: &mut f64, sw: &Stopwatch) {
        *field = sw.elapsed_ms();
    }

    /// Collect counters from AST Program
    pub fn collect_from_program(&mut self, program: &Program) {
        self.counters = CompilerCounters::from_program(program);
    }

    /// Collect counters from Arena
    pub fn collect_from_arena(&mut self, arena: &Arena<Node>) {
        let arena_counters = CompilerCounters::from_arena(arena);
        self.counters.arena_nodes = arena_counters.arena_nodes;
    }

    /// Collect counters from MIR functions
    pub fn collect_from_mir(&mut self, functions: &[MirFunction]) {
        let mir_counters = CompilerCounters::from_mir(functions);
        self.counters.functions = mir_counters.functions;
        self.counters.basic_blocks = mir_counters.basic_blocks;
        self.counters.mir_instructions = mir_counters.mir_instructions;
    }

    /// Set optimization before-snapshot
    pub fn opt_before(&mut self, functions: &[MirFunction]) {
        self.optimization = OptimizationReport::before(functions);
    }

    /// Set optimization after-snapshot
    pub fn opt_after(&mut self, functions: &[MirFunction]) {
        self.optimization.after(functions);
    }

    /// Record per-pass optimization stats
    pub fn opt_record_pass(&mut self, name: &str, removed: usize) {
        match name {
            "constant_folding" => self.optimization.constant_folding_removed += removed,
            "dce" => self.optimization.dce_removed += removed,
            "cfg_simplify" => self.optimization.cfg_simplified_blocks += removed,
            "copy_propagation" => self.optimization.copy_propagation_applied += removed,
            _ => {}
        }
    }

    /// Record per-pass timing
    pub fn record_timing_for_pass(&mut self, pass_name: &str, elapsed_ms: f64) {
        self.pass_timings.push((pass_name.to_string(), elapsed_ms));
    }

    /// Set total time
    pub fn set_total(&mut self, sw: &Stopwatch) {
        self.timers.total_ms = sw.elapsed_ms();
    }

    /// Render text report
    pub fn report(&self) -> String {
        report::format_metrics_report(self, false)
    }

    /// Render profile report (with % bar chart)
    pub fn profile(&self) -> String {
        report::format_metrics_report(self, true)
    }

    /// Render JSON
    pub fn to_json(&self) -> String {
        json::metrics_to_json(self)
    }
}

impl Default for CompilerMetrics {
    fn default() -> Self {
        Self::new()
    }
}

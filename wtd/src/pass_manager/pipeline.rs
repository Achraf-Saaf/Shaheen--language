use crate::pass_manager::{
    analysis::{CallGraphAnalysis, LivenessAnalysis, ModuleGraphAnalysis},
    pass::{AnalysisKind, Pass, PassKind},
    AnalysisManager, PassContext, PipelineResult,
};
use std::time::Instant;

/// A pipeline is an ordered sequence of passes with dependency resolution.
/// Each pass's required analyses are auto-satisfied before execution.
pub struct Pipeline {
    name: String,
    passes: Vec<Box<dyn Pass>>,
}

impl Pipeline {
    pub fn new(name: &str) -> Self {
        Self {
            name: name.to_string(),
            passes: Vec::new(),
        }
    }

    pub fn name(&self) -> &str { &self.name }
    pub fn add(&mut self, pass: Box<dyn Pass>) { self.passes.push(pass); }
    pub fn len(&self) -> usize { self.passes.len() }
    pub fn passes(&self) -> &[Box<dyn Pass>] { &self.passes }
    pub fn is_empty(&self) -> bool { self.passes.is_empty() }

    /// Run the pipeline, auto-resolving dependencies and collecting timing
    pub fn run(
        &self,
        ctx: &mut PassContext,
        analyses: &mut AnalysisManager,
    ) -> PipelineResult {
        let mut result = PipelineResult::new();

        for pass in &self.passes {
            let pass_name = pass.name().to_string();
            ctx.current_pass = pass_name.clone();

            // Auto-satisfy analysis dependencies
            for dep in pass.dependencies() {
                // Find the matching AnalysisKind for this TypeId
                if dep == AnalysisKind::Cfg.type_id() || dep == AnalysisKind::Dominators.type_id() || dep == AnalysisKind::LoopInfo.type_id() {
                    run_analysis_pass(AnalysisKind::Cfg, ctx, analyses);
                } else if dep == AnalysisKind::CallGraph.type_id() {
                    run_analysis_pass(AnalysisKind::CallGraph, ctx, analyses);
                } else if dep == AnalysisKind::ModuleGraph.type_id() {
                    run_analysis_pass(AnalysisKind::ModuleGraph, ctx, analyses);
                } else if dep == AnalysisKind::Liveness.type_id() {
                    run_analysis_pass(AnalysisKind::Liveness, ctx, analyses);
                } else if dep == AnalysisKind::AliasAnalysis.type_id() {
                    run_analysis_pass(AnalysisKind::AliasAnalysis, ctx, analyses);
                } else if dep == AnalysisKind::MemorySSA.type_id() {
                    run_analysis_pass(AnalysisKind::MemorySSA, ctx, analyses);
                } else if dep == AnalysisKind::EscapeAnalysis.type_id() {
                    run_analysis_pass(AnalysisKind::EscapeAnalysis, ctx, analyses);
                }
            }

            // Dump before pass
            if ctx.should_dump_before() {
                println!("\n── Dump before '{}' ──", pass_name);
                ctx.dump_mir();
            }

            // Execute pass
            let start = Instant::now();
            let mut p_result = pass.run_pass(ctx, analyses);
            p_result.stats.elapsed_ms = start.elapsed().as_secs_f64() * 1000.0;

            // Invalidate analyses that this pass modifies
            if p_result.changed {
                analyses.invalidate(&pass.invalidates());
            }

            // Dump after pass
            if ctx.should_dump_after() {
                println!("\n── Dump after '{}' ──", pass_name);
                ctx.dump_mir();
            }

            // Record in metrics
            ctx.metrics.record_timing_for_pass(&pass_name, p_result.stats.elapsed_ms);

            let success = p_result.success;
            result.add(&pass_name, p_result);

            // Stop if requested
            if ctx.should_stop() {
                println!("\n⏹  Stopped after '{}' (--stop-after)", pass_name);
                break;
            }

            // Stop on errors (for non-analysis passes)
            if !success && pass.kind() != PassKind::Analysis {
                break;
            }
        }

        result
    }
}

// ── Helper: run an analysis on demand ──

fn run_analysis_pass(kind: AnalysisKind, ctx: &mut PassContext, analyses: &mut AnalysisManager) {
    match kind {
        AnalysisKind::Cfg | AnalysisKind::Dominators | AnalysisKind::LoopInfo => {
            for (i, func) in ctx.mir_functions.iter().enumerate() {
                if !analyses.is_valid_kind(AnalysisKind::Cfg, i) {
                    let cfg = crate::mir_cfg::MirCfg::build(func);
                    analyses.set_cfg(i, cfg);
                }
            }
        }
        AnalysisKind::CallGraph => {
            let mut edges = Vec::new();
            for (i, func) in ctx.mir_functions.iter().enumerate() {
                for block in &func.blocks {
                    if let crate::mir::Terminator::Call { ref func, .. } = &block.terminator {
                        if let crate::mir::Operand::Constant(_, crate::mir::Constant::String(n)) = func {
                            edges.push((i, n.clone()));
                        }
                    }
                }
            }
            analyses.set_call_graph(CallGraphAnalysis(edges));
        }
        AnalysisKind::ModuleGraph => {
            let mut mg = std::collections::HashMap::new();
            let indices: Vec<usize> = (0..ctx.mir_functions.len()).collect();
            mg.insert("main".to_string(), indices);
            analyses.set_module_graph(ModuleGraphAnalysis(mg));
        }
        AnalysisKind::Liveness => {
            for (i, func) in ctx.mir_functions.iter().enumerate() {
                if !analyses.is_valid_kind(AnalysisKind::Liveness, i) {
                    let mut la = crate::liveness_advanced::LivenessAnalyzer::new();
                    la.analyze(func);
                    let results = la.into_results();
                    analyses.set_liveness(i, LivenessAnalysis(results));
                }
            }
        }
        AnalysisKind::AliasAnalysis => {
            for (i, func) in ctx.mir_functions.iter().enumerate() {
                if !analyses.is_valid_kind(AnalysisKind::AliasAnalysis, i) {
                    let alias = crate::alias_analysis::analyze_alias(func);
                    analyses.set_alias(i, alias);
                }
            }
        }
        AnalysisKind::MemorySSA => {
            // MemorySSA depends on CFG
            run_analysis_pass(AnalysisKind::Cfg, ctx, analyses);
            for (i, func) in ctx.mir_functions.iter().enumerate() {
                if !analyses.is_valid_kind(AnalysisKind::MemorySSA, i) {
                    if let Some(cfg) = analyses.get_cfg(i) {
                        let mssa = crate::memory_ssa::MemorySsa::build(func, cfg);
                        analyses.set_memory_ssa(i, mssa);
                    }
                }
            }
        }
        AnalysisKind::EscapeAnalysis => {
            for (i, func) in ctx.mir_functions.iter().enumerate() {
                if !analyses.is_valid_kind(AnalysisKind::EscapeAnalysis, i) {
                    let mut ea = crate::escape_analysis::EscapeAnalysis::new();
                    ea.analyze(func);
                    analyses.set_escape(i, ea);
                }
            }
        }
    }
}

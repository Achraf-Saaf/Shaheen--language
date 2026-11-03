use crate::pass_manager::{
    analysis::{CallGraphAnalysis, LivenessAnalysis, ModuleGraphAnalysis},
    pass::{AnalysisKind, Pass},
    AnalysisManager, PassContext, PassResult, Pipeline, PipelineResult,
};
use std::collections::HashMap;
use std::time::Instant;

/// The PassManager orchestrates all passes and pipelines.
///
/// Responsibilities:
/// - Register passes (by name) and pipelines (by name)
/// - Run a named pipeline, auto-resolving analysis dependencies
/// - Run a single named pass (with dependency resolution)
/// - Track and report per-pass timing via CompilerMetrics
/// - Support debug flags (dump-before, dump-after, stop-after)
///
/// Design inspired by LLVM's PassManager + AnalysisManager separation.
pub struct PassManager {
    passes: HashMap<String, Box<dyn Pass>>,
    pipelines: HashMap<String, Pipeline>,
    pub analyses: AnalysisManager,
    run_count: usize,
}

impl PassManager {
    pub fn new(func_count: usize) -> Self {
        Self {
            passes: HashMap::new(),
            pipelines: HashMap::new(),
            analyses: AnalysisManager::new(func_count),
            run_count: 0,
        }
    }

    /// Register a single pass
    pub fn register_pass(&mut self, pass: Box<dyn Pass>) {
        let name = pass.name().to_string();
        self.passes.insert(name, pass);
    }

    /// Register a pipeline
    pub fn register_pipeline(&mut self, pipeline: Pipeline) {
        let name = pipeline.name().to_string();
        self.pipelines.insert(name, pipeline);
    }

    /// Run a named pipeline
    pub fn run_pipeline(&mut self, name: &str, ctx: &mut PassContext) -> PipelineResult {
        let pass_names: Vec<String> = self
            .pipelines
            .get(name)
            .unwrap_or_else(|| panic!("Pipeline '{}' not found", name))
            .passes()
            .iter()
            .map(|p| p.name().to_string())
            .collect();

        self.analyses.resize(ctx.mir_functions.len());

        let mut result = PipelineResult::new();

        for pass_name in &pass_names {
            let pass_result = self.run_pass_internal(pass_name, ctx);
            let success = pass_result.success;
            result.add(pass_name, pass_result);
            if !success {
                result.success = false;
                break;
            }
        }

        result
    }

    /// Run a single named pass
    pub fn run_pass(&mut self, name: &str, ctx: &mut PassContext) -> PassResult {
        self.analyses.resize(ctx.mir_functions.len());
        self.run_pass_internal(name, ctx)
    }

    /// Internal: run a single pass by name (borrow-safe)
    fn run_pass_internal(&mut self, name: &str, ctx: &mut PassContext) -> PassResult {
        // Clone the pass name for ctx
        ctx.current_pass = name.to_string();

        // Look up dependencies and invalidations from the registered pass
        let (deps, invalid) = {
            let pass = self
                .passes
                .get(name)
                .unwrap_or_else(|| panic!("Pass '{}' not found", name));
            (pass.dependencies().to_vec(), pass.invalidates().to_vec())
        };

        // Auto-satisfy analysis dependencies
        for _dep in &deps {
            // Note: dep is TypeId, we need to find matching AnalysisKind
            // For now, just run all analyses
            self.analyses.resize(ctx.mir_functions.len());
        }

        // Dump before pass
        if ctx.should_dump_before() {
            println!("\n── Dump before '{}' ──", name);
            ctx.dump_mir();
        }

        // Generic whole-block-removal guard (owner condition 3): snapshot every
        // function's destruction sites before the pass, so a site removed with
        // its (now gone) block can be retired explicitly — never silently. The
        // guard lives on `PassContext` so EVERY executor shares one definition
        // (G1); an intra-block instruction loss is NOT retired and stays a gap.
        let drop_before = ctx.snapshot_drop_sites();

        // Execute pass
        let start = Instant::now();
        let mut pass_result = {
            let pass = self
                .passes
                .get(name)
                .unwrap_or_else(|| panic!("Pass '{}' not found", name));
            pass.run_pass(ctx, &mut self.analyses)
        };
        pass_result.stats.elapsed_ms = start.elapsed().as_secs_f64() * 1000.0;

        // Retire the whole-block removals this pass observed (idempotent with
        // any explicit retirement the pass performed itself).
        ctx.retire_whole_block_removals(&drop_before);

        // Invalidate analyses that this pass modifies
        if pass_result.changed {
            self.analyses.invalidate(&invalid);
        }

        // Dump after pass
        if ctx.should_dump_after() {
            println!("\n── Dump after '{}' ──", name);
            ctx.dump_mir();
        }

        // Record in metrics
        ctx.metrics
            .record_timing_for_pass(name, pass_result.stats.elapsed_ms);
        self.run_count += 1;
        pass_result
    }

    /// Run an analysis pass (auto-cached)
    pub fn run_analysis(&mut self, kind: AnalysisKind, ctx: &mut PassContext) {
        match kind {
            AnalysisKind::Cfg | AnalysisKind::Dominators | AnalysisKind::LoopInfo => {
                for i in 0..ctx.mir_functions.len() {
                    if !self.analyses.is_valid_kind(AnalysisKind::Cfg, i) {
                        let cfg = crate::mir_cfg::MirCfg::build(&ctx.mir_functions[i]);
                        self.analyses.set_cfg(i, cfg);
                    }
                }
            }
            AnalysisKind::CallGraph => {
                let mut edges = Vec::new();
                for (i, func) in ctx.mir_functions.iter().enumerate() {
                    for block in &func.blocks {
                        if let crate::mir::Terminator::Call { ref func, .. } = &block.terminator {
                            if let crate::mir::Operand::Constant(
                                _,
                                crate::mir::Constant::String(n),
                            ) = func
                            {
                                edges.push((i, n.clone()));
                            }
                        }
                    }
                }
                self.analyses.set_call_graph(CallGraphAnalysis(edges));
            }
            AnalysisKind::ModuleGraph => {
                let mut mg = std::collections::HashMap::new();
                let indices: Vec<usize> = (0..ctx.mir_functions.len()).collect();
                mg.insert("main".to_string(), indices);
                self.analyses.set_module_graph(ModuleGraphAnalysis(mg));
            }
            AnalysisKind::Liveness => {
                for (i, func) in ctx.mir_functions.iter().enumerate() {
                    if !self.analyses.is_valid_kind(AnalysisKind::Liveness, i) {
                        let mut la = crate::liveness_advanced::LivenessAnalyzer::new();
                        la.analyze(func);
                        let results = la.into_results();
                        self.analyses.set_liveness(i, LivenessAnalysis(results));
                    }
                }
            }
            AnalysisKind::AliasAnalysis => {
                for (i, func) in ctx.mir_functions.iter().enumerate() {
                    if !self.analyses.is_valid_kind(AnalysisKind::AliasAnalysis, i) {
                        let alias = crate::alias_analysis::analyze_alias(func);
                        self.analyses.set_alias(i, alias);
                    }
                }
            }
            AnalysisKind::MemorySSA => {
                // MemorySSA depends on CFG and Dominators
                self.run_analysis(AnalysisKind::Cfg, ctx);

                for i in 0..ctx.mir_functions.len() {
                    if !self.analyses.is_valid_kind(AnalysisKind::MemorySSA, i) {
                        let func = &ctx.mir_functions[i];
                        let cfg = self.analyses.get_cfg(i).unwrap();
                        let mssa = crate::memory_ssa::MemorySsa::build(func, cfg);
                        self.analyses.set_memory_ssa(i, mssa);
                    }
                }
            }
            AnalysisKind::EscapeAnalysis => {
                for i in 0..ctx.mir_functions.len() {
                    if !self.analyses.is_valid_kind(AnalysisKind::EscapeAnalysis, i) {
                        let mut ea = crate::escape_analysis::EscapeAnalysis::new();
                        ea.analyze(&ctx.mir_functions[i]);
                        self.analyses.set_escape(i, ea);
                    }
                }
            }
        }
    }

    pub fn run_count(&self) -> usize {
        self.run_count
    }

    /// Register built-in passes and pipelines
    pub fn register_default_pipelines(&mut self) {
        self.register_pass(crate::pass_manager::create_mir_canonicalize_pass_boxed());
        self.register_pass(crate::pass_manager::create_mir_validation_pass_boxed());
        self.register_pass(crate::pass_manager::create_constant_fold_pass_boxed());
        self.register_pass(crate::pass_manager::create_dce_pass_boxed());
        self.register_pass(crate::pass_manager::create_copy_propagation_pass_boxed());
        self.register_pass(crate::pass_manager::create_mir_to_ir_pass_boxed());
        self.register_pass(crate::pass_manager::create_gvn_pass_boxed());
        self.register_pass(crate::pass_manager::create_licm_pass_boxed());

        self.register_pipeline(crate::pass_manager::create_validation_pipeline());
        self.register_pipeline(crate::pass_manager::create_canonicalize_pipeline());
        self.register_pipeline(crate::pass_manager::create_optimize_pipeline());
        self.register_pipeline(crate::pass_manager::create_full_pipeline());
    }
}

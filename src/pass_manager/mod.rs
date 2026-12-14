pub mod analysis;
pub mod context;
pub mod dataflow;
pub mod manager;
pub mod pass;
pub mod pipeline;
pub mod result;

pub use analysis::AnalysisManager;
pub use context::{DebugFlags, PassContext};
pub use dataflow::{BackwardAnalysis, DataFlowSolver, ForwardAnalysis};
pub use manager::PassManager;
pub use pass::{AnalysisKind, FnPass, Pass, PassKind};
pub use pipeline::Pipeline;
pub use result::{PassResult, PassStats, PipelineResult};

// ═══════════════════════════════════════════════
//  Pass factory functions — return Box<dyn Pass> for type erasure
// ═══════════════════════════════════════════════

/// Create the MIR validation pass
pub fn create_mir_validation_pass_boxed() -> Box<dyn Pass> {
    Box::new(FnPass::new(
        "mir-validate",
        PassKind::Validation,
        |ctx, _analyses| {
            let functions = ctx.mir_functions.as_slice();
            let results = crate::mir_validator::validate_all_mir(functions);
            let mut errors = Vec::new();
            let mut warnings = Vec::new();
            for (name_opt, result) in &results {
                let name = name_opt.as_deref().unwrap_or("<unknown>");
                if !result.valid {
                    for e in &result.errors {
                        errors.push(format!("{}: {}", name, e.message));
                    }
                }
                for w in &result.warnings {
                    warnings.push(format!("{}: {}", name, w));
                }
            }
            if errors.is_empty() {
                PassResult::ok()
            } else {
                PassResult {
                    success: false,
                    changed: false,
                    stats: PassStats::default(),
                    errors,
                    warnings,
                }
            }
        },
    ))
}

/// Create constant folding pass
pub fn create_constant_fold_pass_boxed() -> Box<dyn Pass> {
    Box::new(FnPass::new(
        "constant-fold",
        PassKind::Optimization,
        |ctx, _analyses| {
            let mut removed = 0usize;
            for func in ctx.mir_functions.iter_mut() {
                removed += crate::mir_optimize::constant_folding(&mut func.blocks);
            }
            if removed > 0 {
                let mut stats = PassStats::default();
                stats.constants_folded = removed;
                stats.instructions_removed = removed;
                PassResult::ok_changed(stats)
            } else {
                PassResult::ok()
            }
        },
    ))
}

/// Create DCE (dead code elimination) pass
pub fn create_dce_pass_boxed() -> Box<dyn Pass> {
    Box::new(
        FnPass::new("dce", PassKind::Optimization, |ctx, _analyses| {
            let mut removed = 0usize;
            for func in ctx.mir_functions.iter_mut() {
                let (removed_here, removed_drop_ids, index_shifts) =
                    crate::mir_optimize::dead_code_elimination_reporting_indexed(&mut func.blocks);
                removed += removed_here;
                // Stage 1A (MIR-RECORD-LOCATION-SYNC-CONTRACT-01): apply the
                // explicit per-block instruction-index shift map to every
                // location-keyed record so a record is never left at a stale
                // statement index after DCE. A record whose serving
                // instruction DCE removed is marked orphaned (fail-closed),
                // never silently rebound to a neighbouring instruction.
                if !index_shifts.is_empty() {
                    func.apply_dce_index_shifts(&index_shifts);
                }
                // P2, owner condition 3: a destruction site removed with its
                // unreachable block is EXPLICITLY retired (never silent), so
                // the gate reports a legitimate removal instead of a false
                // 1:1 evidence gap.
                if !removed_drop_ids.is_empty() {
                    func.retire_drops(&removed_drop_ids, crate::mir::DropRetireReason::Unreachable);
                }
                // Stage 1B (Design C / C1-3): DCE's Phase-1 `retain` removes
                // unreachable blocks WITHOUT renumbering, leaving id gaps that
                // break the gate's `id == index` coordinate assumption. Densify
                // block ids here — strictly *after* the Stage 1A statement
                // shifts, which are keyed by the pre-renumber block id — and
                // migrate every location-keyed record (C1-4).
                crate::mir_canonicalize::renumber_blocks(func);
            }
            if removed > 0 {
                let mut stats = PassStats::default();
                stats.dead_blocks_eliminated = removed;
                stats.blocks_removed = removed;
                PassResult::ok_changed(stats)
            } else {
                PassResult::ok()
            }
        })
        .with_deps(vec![AnalysisKind::Cfg])
        .with_invalidate(vec![
            AnalysisKind::Cfg,
            AnalysisKind::Dominators,
            AnalysisKind::LoopInfo,
        ]),
    )
}

/// Create copy propagation pass
pub fn create_copy_propagation_pass_boxed() -> Box<dyn Pass> {
    Box::new(
        FnPass::new(
            "copy-propagation",
            PassKind::Optimization,
            |ctx, _analyses| {
                let mut propagated = 0usize;
                for func in ctx.mir_functions.iter_mut() {
                    propagated += crate::mir_optimize::copy_propagation(&mut func.blocks);
                }
                if propagated > 0 {
                    let mut stats = PassStats::default();
                    stats.copies_propagated = propagated;
                    PassResult::ok_changed(stats)
                } else {
                    PassResult::ok()
                }
            },
        )
        .with_invalidate(vec![AnalysisKind::Cfg]),
    )
}

/// Create the MIR canonicalizer pass
pub fn create_mir_canonicalize_pass_boxed() -> Box<dyn Pass> {
    Box::new(FnPass::new(
        "canonicalize",
        PassKind::Transform,
        |ctx, _analyses| {
            let mut changed = 0usize;
            for func in ctx.mir_functions.iter_mut() {
                changed += crate::mir_canonicalize::canonicalize(func);
            }
            if changed > 0 {
                let mut stats = PassStats::default();
                stats.constants_folded = changed;
                PassResult::ok_changed(stats)
            } else {
                PassResult::ok()
            }
        },
    ))
}

/// Create MIR → IR codegen pass (marker)
pub fn create_mir_to_ir_pass_boxed() -> Box<dyn Pass> {
    Box::new(FnPass::new(
        "mir-to-ir",
        PassKind::CodeGen,
        |_ctx, _analyses| PassResult::ok(),
    ))
}

/// Create GVN (Global Value Numbering) pass
pub fn create_gvn_pass_boxed() -> Box<dyn Pass> {
    Box::new(
        FnPass::new("gvn", PassKind::Optimization, |ctx, _analyses| {
            // optimizer module exposes `global_value_numbering`.
            let mut funcs = ctx.mir_functions.clone();
            let changed = crate::mir_optimize::global_value_numbering(&mut funcs);

            if changed > 0 {
                let mut stats = PassStats::default();
                stats.substitutions_made = changed;
                PassResult::ok_changed(stats)
            } else {
                PassResult::ok()
            }
        })
        .with_deps(vec![AnalysisKind::Cfg])
        .with_requires(vec!["CFG", "Dominators"])
        .with_preserves(vec![
            "CFG structure",
            "Ownership semantics",
            "Type information",
            "Semantic equivalence",
            "Spans",
        ])
        .with_contract("spec/passes/gvn.md"),
    )
}

/// Create LICM (Loop Invariant Code Motion) pass
pub fn create_licm_pass_boxed() -> Box<dyn Pass> {
    Box::new(
        FnPass::new("licm", PassKind::Optimization, |ctx, _analyses| {
            let mut changed = 0usize;
            for func in ctx.mir_functions.iter_mut() {
                let cfg = crate::mir_cfg::MirCfg::build(func);
                changed += crate::mir_optimize::loop_invariant_code_motion(func, &cfg);
            }
            if changed > 0 {
                let mut stats = PassStats::default();
                stats.instructions_moved = changed;
                PassResult::ok_changed(stats)
            } else {
                PassResult::ok()
            }
        })
        .with_deps(vec![
            AnalysisKind::Cfg,
            AnalysisKind::Dominators,
            AnalysisKind::LoopInfo,
        ]),
    )
}

// ═══════════════════════════════════════════════
//  Pipeline factory functions
// ═══════════════════════════════════════════════

/// Create a standalone validation pipeline
pub fn create_validation_pipeline() -> Pipeline {
    let mut p = Pipeline::new("validate");
    p.add(create_mir_validation_pass_boxed());
    p
}

/// Create an optimization pipeline
pub fn create_optimize_pipeline() -> Pipeline {
    let mut p = Pipeline::new("optimize");
    p.add(create_constant_fold_pass_boxed());
    p.add(create_dce_pass_boxed());
    p.add(create_copy_propagation_pass_boxed());
    p
}

/// Create the full compilation pipeline
pub fn create_full_pipeline() -> Pipeline {
    let mut p = Pipeline::new("full");
    p.add(create_mir_canonicalize_pass_boxed());
    p.add(create_mir_validation_pass_boxed());
    p.add(create_constant_fold_pass_boxed());
    p.add(create_dce_pass_boxed());
    p.add(create_copy_propagation_pass_boxed());
    p.add(create_gvn_pass_boxed());
    p.add(create_licm_pass_boxed());
    p.add(create_mir_validation_pass_boxed());
    p.add(create_mir_to_ir_pass_boxed());
    p
}

/// Create canonicalize → validate pipeline
pub fn create_canonicalize_pipeline() -> Pipeline {
    let mut p = Pipeline::new("canonicalize");
    p.add(create_mir_canonicalize_pass_boxed());
    p.add(create_mir_validation_pass_boxed());
    p
}

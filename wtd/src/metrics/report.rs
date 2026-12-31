use crate::metrics::CompilerMetrics;

pub fn format_metrics_report(metrics: &CompilerMetrics, profile: bool) -> String {
    let mut out = String::new();
    out.push_str("\n═══════════════════════════════════════════════\n");
    out.push_str("         Compiler Performance Report          \n");
    out.push_str("═══════════════════════════════════════════════\n");

    // Phase timers
    out.push_str("\n── Phase Timers ──\n");
    push_timer(
        &mut out,
        "Lexer",
        metrics.timers.lexer_ms,
        metrics.timers.total_ms,
    );
    push_timer(
        &mut out,
        "Parser",
        metrics.timers.parser_ms,
        metrics.timers.total_ms,
    );
    push_timer(
        &mut out,
        "AST Validation",
        metrics.timers.ast_validation_ms,
        metrics.timers.total_ms,
    );
    push_timer(
        &mut out,
        "Normalization",
        metrics.timers.normalization_ms,
        metrics.timers.total_ms,
    );
    push_timer(
        &mut out,
        "Semantic Analysis",
        metrics.timers.semantic_ms,
        metrics.timers.total_ms,
    );
    push_timer(
        &mut out,
        "Arena Convert",
        metrics.timers.arena_convert_ms,
        metrics.timers.total_ms,
    );
    push_timer(
        &mut out,
        "ArenaToMIR",
        metrics.timers.arena_to_mir_ms,
        metrics.timers.total_ms,
    );
    push_timer(
        &mut out,
        "MIR Validation",
        metrics.timers.mir_validation_ms,
        metrics.timers.total_ms,
    );
    push_timer(
        &mut out,
        "MIR Optimize",
        metrics.timers.mir_optimize_ms,
        metrics.timers.total_ms,
    );
    push_timer(
        &mut out,
        "MIR→IR",
        metrics.timers.mir_to_ir_ms,
        metrics.timers.total_ms,
    );
    push_timer(
        &mut out,
        "LLVM Compile",
        metrics.timers.llvm_compile_ms,
        metrics.timers.total_ms,
    );
    out.push_str(&format!(
        "  {:<22} {:>8.1} ms\n",
        "─────────────────────", "──────────"
    ));
    out.push_str(&format!(
        "  {:<22} {:>8.1} ms   100%\n",
        "Total", metrics.timers.total_ms
    ));

    // Profile (% breakdown)
    if profile && metrics.timers.total_ms > 0.0 {
        out.push_str("\n── Compiler Profile ──\n");
        push_pct(
            &mut out,
            "Lexer",
            metrics.timers.lexer_ms,
            metrics.timers.total_ms,
        );
        push_pct(
            &mut out,
            "Parser",
            metrics.timers.parser_ms,
            metrics.timers.total_ms,
        );
        push_pct(
            &mut out,
            "Semantic",
            metrics.timers.semantic_ms,
            metrics.timers.total_ms,
        );
        push_pct(
            &mut out,
            "ArenaToMIR",
            metrics.timers.arena_to_mir_ms,
            metrics.timers.total_ms,
        );
        push_pct(
            &mut out,
            "MIR→IR",
            metrics.timers.mir_to_ir_ms,
            metrics.timers.total_ms,
        );
        push_pct(
            &mut out,
            "LLVM",
            metrics.timers.llvm_compile_ms,
            metrics.timers.total_ms,
        );
    }

    // Compiler Counters
    out.push_str("\n── Compiler Counters ──\n");
    out.push_str(&format!(
        "  {:<22} {:>8}\n",
        "Tokens", metrics.counters.tokens
    ));
    out.push_str(&format!(
        "  {:<22} {:>8}\n",
        "AST Nodes", metrics.counters.ast_nodes
    ));
    out.push_str(&format!(
        "  {:<22} {:>8}\n",
        "Arena Nodes", metrics.counters.arena_nodes
    ));
    out.push_str(&format!(
        "  {:<22} {:>8}\n",
        "Functions", metrics.counters.functions
    ));
    out.push_str(&format!(
        "  {:<22} {:>8}\n",
        "Structs", metrics.counters.structs
    ));
    out.push_str(&format!(
        "  {:<22} {:>8}\n",
        "Enums", metrics.counters.enums
    ));
    out.push_str(&format!(
        "  {:<22} {:>8}\n",
        "Variables", metrics.counters.variables
    ));
    out.push_str(&format!(
        "  {:<22} {:>8}\n",
        "Basic Blocks", metrics.counters.basic_blocks
    ));
    out.push_str(&format!(
        "  {:<22} {:>8}\n",
        "MIR Instructions", metrics.counters.mir_instructions
    ));

    // Memory
    out.push_str("\n── Memory ──\n");
    out.push_str(&format!(
        "  {:<22} {:>8} MB\n",
        "Peak Heap",
        format!("{:.2}", metrics.memory.peak_heap_mb())
    ));
    out.push_str(&format!(
        "  {:<22} {:>8} MB\n",
        "Total Estimated",
        format!("{:.2}", metrics.memory.total_mb())
    ));

    // Optimization Report
    if metrics.optimization.before_instructions > 0 {
        out.push_str("\n── Optimization Report ──\n");
        out.push_str(&format!(
            "  {:<22} {:>8} blocks, {:>8} instr\n",
            "Before", metrics.optimization.before_blocks, metrics.optimization.before_instructions
        ));
        out.push_str(&format!(
            "  {:<22} {:>8} blocks, {:>8} instr\n",
            "After", metrics.optimization.after_blocks, metrics.optimization.after_instructions
        ));
        out.push_str(&format!(
            "  {:<22} {:>8.1}%\n",
            "Instr Reduction",
            metrics.optimization.instruction_reduction_pct()
        ));
        out.push_str(&format!(
            "  {:<22} {:>8.1}%\n",
            "Block Reduction",
            metrics.optimization.block_reduction_pct()
        ));

        if metrics.optimization.constant_folding_removed > 0 {
            out.push_str(&format!("  ── Per Pass ──\n"));
            out.push_str(&format!(
                "  Constant Folding        removed {:>5} instr\n",
                metrics.optimization.constant_folding_removed
            ));
            out.push_str(&format!(
                "  DCE                     removed {:>5} instr\n",
                metrics.optimization.dce_removed
            ));
            out.push_str(&format!(
                "  CFG Simplify            merged {:>5} blocks\n",
                metrics.optimization.cfg_simplified_blocks
            ));
            out.push_str(&format!(
                "  Copy Propagation        applied {:>5} times\n",
                metrics.optimization.copy_propagation_applied
            ));
        }
    }

    out.push_str("═══════════════════════════════════════════════\n");
    out
}

fn push_timer(out: &mut String, name: &str, ms: f64, total: f64) {
    let pct = if total > 0.0 { ms / total * 100.0 } else { 0.0 };
    out.push_str(&format!("  {:<22} {:>8.1} ms  {:>5.1}%\n", name, ms, pct));
}

fn push_pct(out: &mut String, name: &str, ms: f64, total: f64) {
    let pct = if total > 0.0 { ms / total * 100.0 } else { 0.0 };
    let bar_len = (pct / 5.0) as usize;
    let bar = "█".repeat(bar_len);
    out.push_str(&format!("  {:<12} {:>5.1}% {}\n", name, pct, bar));
}

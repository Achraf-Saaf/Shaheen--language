use crate::metrics::CompilerMetrics;

fn kv(key: &str, val: impl std::fmt::Display) -> String {
    format!("  \"{}\": {}", key, val)
}

fn kvf(key: &str, val: f64) -> String {
    if val == (val as i64) as f64 {
        format!("  \"{}\": {:.1}", key, val)
    } else {
        format!("  \"{}\": {:.3}", key, val)
    }
}

pub fn metrics_to_json(metrics: &CompilerMetrics) -> String {
    let mut lines: Vec<String> = Vec::new();
    lines.push("{".to_string());

    // Phase timers
    lines.push(kvf("lexer_ms", metrics.timers.lexer_ms));
    lines.push(kvf("parser_ms", metrics.timers.parser_ms));
    lines.push(kvf("ast_validation_ms", metrics.timers.ast_validation_ms));
    lines.push(kvf("normalization_ms", metrics.timers.normalization_ms));
    lines.push(kvf("semantic_ms", metrics.timers.semantic_ms));
    lines.push(kvf("arena_convert_ms", metrics.timers.arena_convert_ms));
    lines.push(kvf("arena_to_mir_ms", metrics.timers.arena_to_mir_ms));
    lines.push(kvf("mir_validation_ms", metrics.timers.mir_validation_ms));
    lines.push(kvf("mir_optimize_ms", metrics.timers.mir_optimize_ms));
    lines.push(kvf("mir_to_ir_ms", metrics.timers.mir_to_ir_ms));
    lines.push(kvf("llvm_compile_ms", metrics.timers.llvm_compile_ms));
    lines.push(kvf("total_ms", metrics.timers.total_ms));

    // Counters
    lines.push(kv("tokens", metrics.counters.tokens));
    lines.push(kv("ast_nodes", metrics.counters.ast_nodes));
    lines.push(kv("arena_nodes", metrics.counters.arena_nodes));
    lines.push(kv("functions", metrics.counters.functions));
    lines.push(kv("structs", metrics.counters.structs));
    lines.push(kv("basic_blocks", metrics.counters.basic_blocks));
    lines.push(kv("mir_instructions", metrics.counters.mir_instructions));

    // Memory
    lines.push(kv("peak_heap_bytes", metrics.memory.peak_heap_bytes));
    lines.push(kvf("peak_heap_mb", metrics.memory.peak_heap_mb()));

    // Optimization
    lines.push(kv("opt_before_blocks", metrics.optimization.before_blocks));
    lines.push(kv(
        "opt_before_instr",
        metrics.optimization.before_instructions,
    ));
    lines.push(kv("opt_after_blocks", metrics.optimization.after_blocks));
    lines.push(kv(
        "opt_after_instr",
        metrics.optimization.after_instructions,
    ));
    lines.push(kvf(
        "opt_instr_reduction_pct",
        metrics.optimization.instruction_reduction_pct(),
    ));

    lines.push("}".to_string());

    let last = lines.len() - 1;
    for i in 0..last {
        lines[i].push(',');
    }

    lines.join("\n") + "\n"
}

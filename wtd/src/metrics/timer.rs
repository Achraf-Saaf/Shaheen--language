use std::time::Instant;

#[derive(Debug, Clone, Default)]
pub struct PhaseTimers {
    pub lexer_ms: f64,
    pub parser_ms: f64,
    pub ast_validation_ms: f64,
    pub normalization_ms: f64,
    pub semantic_ms: f64,
    pub arena_convert_ms: f64,
    pub arena_to_mir_ms: f64,
    pub mir_validation_ms: f64,
    pub mir_optimize_ms: f64,
    pub mir_to_ir_ms: f64,
    pub llvm_compile_ms: f64,
    pub total_ms: f64,
}

/// Simple stopwatch: create, call `elapsed_ms()` when done
pub struct Stopwatch {
    start: Instant,
}

impl Stopwatch {
    pub fn start() -> Self {
        Self {
            start: Instant::now(),
        }
    }
    pub fn elapsed_ms(&self) -> f64 {
        self.start.elapsed().as_secs_f64() * 1000.0
    }
}

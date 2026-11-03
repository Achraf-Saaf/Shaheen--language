use std::time::Instant;

/// Statistics collected during a single pass execution
#[derive(Debug, Clone, Default)]
pub struct PassStats {
    pub elapsed_ms: f64,
    pub instructions_removed: usize,
    pub instructions_added: usize,
    pub blocks_changed: usize,
    pub blocks_removed: usize,
    pub constants_folded: usize,
    pub copies_propagated: usize,
    pub dead_blocks_eliminated: usize,
    pub dead_instructions_eliminated: usize,
    pub substitutions_made: usize,
    pub instructions_moved: usize,
}

impl PassStats {
    pub fn combined(&self, other: &PassStats) -> PassStats {
        PassStats {
            elapsed_ms: self.elapsed_ms + other.elapsed_ms,
            instructions_removed: self.instructions_removed + other.instructions_removed,
            instructions_added: self.instructions_added + other.instructions_added,
            blocks_changed: self.blocks_changed + other.blocks_changed,
            blocks_removed: self.blocks_removed + other.blocks_removed,
            constants_folded: self.constants_folded + other.constants_folded,
            copies_propagated: self.copies_propagated + other.copies_propagated,
            dead_blocks_eliminated: self.dead_blocks_eliminated + other.dead_blocks_eliminated,
            dead_instructions_eliminated: self.dead_instructions_eliminated
                + other.dead_instructions_eliminated,
            substitutions_made: self.substitutions_made + other.substitutions_made,
            instructions_moved: self.instructions_moved + other.instructions_moved,
        }
    }

    pub fn format(&self, pass_name: &str) -> String {
        let mut parts = Vec::new();
        if self.instructions_removed > 0 {
            parts.push(format!("-{} instr", self.instructions_removed));
        }
        if self.instructions_added > 0 {
            parts.push(format!("+{} instr", self.instructions_added));
        }
        if self.blocks_changed > 0 {
            parts.push(format!("~{} blocks", self.blocks_changed));
        }
        if self.blocks_removed > 0 {
            parts.push(format!("-{} blocks", self.blocks_removed));
        }
        if self.constants_folded > 0 {
            parts.push(format!("{} folded", self.constants_folded));
        }
        if self.copies_propagated > 0 {
            parts.push(format!("{} propagated", self.copies_propagated));
        }
        if self.dead_blocks_eliminated > 0 {
            parts.push(format!("-{} dead blocks", self.dead_blocks_eliminated));
        }
        if self.dead_instructions_eliminated > 0 {
            parts.push(format!("-{} dead instr", self.dead_instructions_eliminated));
        }
        if self.substitutions_made > 0 {
            parts.push(format!("{} gvn", self.substitutions_made));
        }
        if self.instructions_moved > 0 {
            parts.push(format!("{} licm", self.instructions_moved));
        }

        if parts.is_empty() {
            format!("  {:<30} {:>8.2} ms", pass_name, self.elapsed_ms)
        } else {
            format!(
                "  {:<30} {:>8.2} ms  ({})",
                pass_name,
                self.elapsed_ms,
                parts.join(", ")
            )
        }
    }
}

/// Result of executing a single pass
#[derive(Debug)]
pub struct PassResult {
    pub success: bool,
    pub changed: bool,
    pub stats: PassStats,
    pub errors: Vec<String>,
    pub warnings: Vec<String>,
}

impl PassResult {
    pub fn ok() -> Self {
        Self {
            success: true,
            changed: false,
            stats: PassStats::default(),
            errors: Vec::new(),
            warnings: Vec::new(),
        }
    }

    pub fn ok_changed(stats: PassStats) -> Self {
        Self {
            success: true,
            changed: true,
            stats,
            errors: Vec::new(),
            warnings: Vec::new(),
        }
    }

    pub fn error(msg: &str) -> Self {
        Self {
            success: false,
            changed: false,
            stats: PassStats::default(),
            errors: vec![msg.to_string()],
            warnings: Vec::new(),
        }
    }

    pub fn with_timing(mut self, start: Instant) -> Self {
        self.stats.elapsed_ms = start.elapsed().as_secs_f64() * 1000.0;
        self
    }
}

/// Top-level result after running a full pipeline
#[derive(Debug, Default)]
pub struct PipelineResult {
    pub success: bool,
    pub pass_results: Vec<(String, PassResult)>,
}

impl PipelineResult {
    pub fn new() -> Self {
        Self::default()
    }

    pub fn add(&mut self, name: &str, result: PassResult) {
        if !result.success {
            self.success = false;
        }
        self.pass_results.push((name.to_string(), result));
    }

    /// Print per-pass timing and stats
    pub fn print_report(&self) {
        println!("\n── Pass Pipeline Report ──");
        let mut total_ms = 0.0;
        for (name, result) in &self.pass_results {
            println!("{}", result.stats.format(name));
            total_ms += result.stats.elapsed_ms;
            for err in &result.errors {
                println!("    ❌ {}", err);
            }
            for warn in &result.warnings {
                println!("    ⚠️  {}", warn);
            }
        }
        println!(
            "  {:<30} {:>8.2} ms",
            "──────────────────────────────", "──────────"
        );
        println!("  {:<30} {:>8.2} ms", "Total Pipeline", total_ms);
    }
}

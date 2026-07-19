// ═══════════════════════════════════════════════════════════════════════
// Shahin Error Recovery Framework
// Enables compiler to continue after errors instead of stopping
// ═══════════════════════════════════════════════════════════════════════

use crate::diagnostic::Diagnostic;
use crate::diagnostic_collector::DiagnosticCollector;

// ═══════════════════════════════════════════════════════════════════════
// Recovery Strategy
// ═══════════════════════════════════════════════════════════════════════

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum RecoveryStrategy {
    /// Skip the current token/statement and continue
    Skip,
    /// Insert a synthetic token/statement to recover
    InsertSynthetic,
    /// Replace the erroneous token with a valid one
    Replace,
    /// Synchronize to a known synchronization point
    Synchronize,
    /// Continue with best-effort analysis
    BestEffort,
}

// ═══════════════════════════════════════════════════════════════════════
// Recovery Context
// ═══════════════════════════════════════════════════════════════════════

pub struct RecoveryContext {
    pub max_errors: usize,
    pub error_count: usize,
    pub strategy: RecoveryStrategy,
    pub continue_on_error: bool,
}

impl RecoveryContext {
    pub fn new() -> Self {
        Self {
            max_errors: 100,
            error_count: 0,
            strategy: RecoveryStrategy::Synchronize,
            continue_on_error: true,
        }
    }

    pub fn with_max_errors(mut self, max: usize) -> Self {
        self.max_errors = max;
        self
    }

    pub fn with_strategy(mut self, strategy: RecoveryStrategy) -> Self {
        self.strategy = strategy;
        self
    }

    pub fn should_continue(&self) -> bool {
        self.continue_on_error && self.error_count < self.max_errors
    }

    pub fn increment_error(&mut self) {
        self.error_count += 1;
    }

    pub fn is_fatal(&self) -> bool {
        self.error_count >= self.max_errors
    }
}

impl Default for RecoveryContext {
    fn default() -> Self {
        Self::new()
    }
}

// ═══════════════════════════════════════════════════════════════════════
// Recovery Result
// ═══════════════════════════════════════════════════════════════════════

pub enum RecoveryResult<T> {
    /// Successfully recovered with a value
    Ok(T),
    /// Failed to recover, but compilation can continue
    Recovered(T),
    /// Fatal error - cannot continue
    Fatal,
}

impl<T> RecoveryResult<T> {
    pub fn is_ok(&self) -> bool {
        matches!(self, RecoveryResult::Ok(_))
    }

    pub fn is_recovered(&self) -> bool {
        matches!(self, RecoveryResult::Recovered(_))
    }

    pub fn is_fatal(&self) -> bool {
        matches!(self, RecoveryResult::Fatal)
    }

    pub fn map<U, F>(self, f: F) -> RecoveryResult<U>
    where
        F: FnOnce(T) -> U,
    {
        match self {
            RecoveryResult::Ok(v) => RecoveryResult::Ok(f(v)),
            RecoveryResult::Recovered(v) => RecoveryResult::Recovered(f(v)),
            RecoveryResult::Fatal => RecoveryResult::Fatal,
        }
    }
}

// ═══════════════════════════════════════════════════════════════════════
// Parser Recovery
// ═══════════════════════════════════════════════════════════════════════

pub struct ParserRecovery {
    context: RecoveryContext,
    sync_points: Vec<String>,
}

impl ParserRecovery {
    pub fn new() -> Self {
        Self {
            context: RecoveryContext::new(),
            sync_points: vec![
                ";".to_string(),
                "}".to_string(),
                ")".to_string(),
                "]".to_string(),
                "داله".to_string(),
                "متغير".to_string(),
                "إذا".to_string(),
                "بينما".to_string(),
                "لـ".to_string(),
                "ارجع".to_string(),
            ],
        }
    }

    pub fn with_context(mut self, context: RecoveryContext) -> Self {
        self.context = context;
        self
    }

    /// Find the nearest synchronization point
    pub fn find_sync_point(&self, tokens: &[String], current_pos: usize) -> Option<usize> {
        for i in current_pos..tokens.len() {
            if self.sync_points.contains(&tokens[i]) {
                return Some(i);
            }
        }
        None
    }

    /// Skip tokens until synchronization point
    pub fn skip_to_sync(&self, tokens: &[String], current_pos: usize) -> usize {
        if let Some(sync_pos) = self.find_sync_point(tokens, current_pos) {
            sync_pos
        } else {
            tokens.len() // Skip to end
        }
    }

    /// Emit error and decide whether to continue
    pub fn handle_error(
        &mut self,
        diagnostic: Diagnostic,
        collector: &mut DiagnosticCollector,
    ) -> bool {
        collector.emit(diagnostic);
        self.context.increment_error();
        self.context.should_continue()
    }

    /// Check if we should abort parsing
    pub fn should_abort(&self) -> bool {
        !self.context.should_continue()
    }
}

impl Default for ParserRecovery {
    fn default() -> Self {
        Self::new()
    }
}

// ═══════════════════════════════════════════════════════════════════════
// Semantic Recovery
// ═══════════════════════════════════════════════════════════════════════

pub struct SemanticRecovery {
    context: RecoveryContext,
    use_best_effort_types: bool,
}

impl SemanticRecovery {
    pub fn new() -> Self {
        Self {
            context: RecoveryContext::new(),
            use_best_effort_types: true,
        }
    }

    pub fn with_context(mut self, context: RecoveryContext) -> Self {
        self.context = context;
        self
    }

    pub fn with_best_effort_types(mut self, enabled: bool) -> Self {
        self.use_best_effort_types = enabled;
        self
    }

    /// Handle undefined variable by creating a placeholder
    pub fn handle_undefined_variable(
        &mut self,
        _name: &str,
        diagnostic: Diagnostic,
        collector: &mut DiagnosticCollector,
    ) -> bool {
        collector.emit(diagnostic);
        self.context.increment_error();

        if self.use_best_effort_types {
            // Create a placeholder variable to allow analysis to continue
            // In a real implementation, this would add to the symbol table
            true
        } else {
            self.context.should_continue()
        }
    }

    /// Handle type mismatch by using best-effort type
    pub fn handle_type_mismatch(
        &mut self,
        diagnostic: Diagnostic,
        collector: &mut DiagnosticCollector,
    ) -> bool {
        collector.emit(diagnostic);
        self.context.increment_error();

        if self.use_best_effort_types {
            // Continue with a unified type (e.g., Any)
            true
        } else {
            self.context.should_continue()
        }
    }

    pub fn should_abort(&self) -> bool {
        !self.context.should_continue()
    }
}

impl Default for SemanticRecovery {
    fn default() -> Self {
        Self::new()
    }
}

// ═══════════════════════════════════════════════════════════════════════
// Ownership Recovery
// ═══════════════════════════════════════════════════════════════════════

pub struct OwnershipRecovery {
    context: RecoveryContext,
    allow_unsafe_recovery: bool,
}

impl OwnershipRecovery {
    pub fn new() -> Self {
        Self {
            context: RecoveryContext::new(),
            allow_unsafe_recovery: false,
        }
    }

    pub fn with_context(mut self, context: RecoveryContext) -> Self {
        self.context = context;
        self
    }

    pub fn with_unsafe_recovery(mut self, enabled: bool) -> Self {
        self.allow_unsafe_recovery = enabled;
        self
    }

    /// Handle use-after-move by inserting implicit clone
    pub fn handle_use_after_move(
        &mut self,
        diagnostic: Diagnostic,
        collector: &mut DiagnosticCollector,
    ) -> bool {
        collector.emit(diagnostic);
        self.context.increment_error();

        if self.allow_unsafe_recovery {
            // Insert implicit clone (unsafe, but allows analysis to continue)
            true
        } else {
            self.context.should_continue()
        }
    }

    /// Handle borrow checker error by allowing unsafe borrow
    pub fn handle_borrow_error(
        &mut self,
        diagnostic: Diagnostic,
        collector: &mut DiagnosticCollector,
    ) -> bool {
        collector.emit(diagnostic);
        self.context.increment_error();

        if self.allow_unsafe_recovery {
            // Allow unsafe borrow for analysis purposes
            true
        } else {
            self.context.should_continue()
        }
    }

    pub fn should_abort(&self) -> bool {
        !self.context.should_continue()
    }
}

impl Default for OwnershipRecovery {
    fn default() -> Self {
        Self::new()
    }
}

// ═══════════════════════════════════════════════════════════════════════
// MIR Recovery
// ═══════════════════════════════════════════════════════════════════════

pub struct MirRecovery {
    context: RecoveryContext,
    allow_invalid_mir: bool,
}

impl MirRecovery {
    pub fn new() -> Self {
        Self {
            context: RecoveryContext::new(),
            allow_invalid_mir: false,
        }
    }

    pub fn with_context(mut self, context: RecoveryContext) -> Self {
        self.context = context;
        self
    }

    pub fn with_invalid_mir(mut self, enabled: bool) -> Self {
        self.allow_invalid_mir = enabled;
        self
    }

    /// Handle invalid MIR block by replacing with nop
    pub fn handle_invalid_block(
        &mut self,
        diagnostic: Diagnostic,
        collector: &mut DiagnosticCollector,
    ) -> bool {
        collector.emit(diagnostic);
        self.context.increment_error();

        if self.allow_invalid_mir {
            // Replace with nop block to continue
            true
        } else {
            self.context.should_continue()
        }
    }

    /// Handle invalid terminator by using unreachable
    pub fn handle_invalid_terminator(
        &mut self,
        diagnostic: Diagnostic,
        collector: &mut DiagnosticCollector,
    ) -> bool {
        collector.emit(diagnostic);
        self.context.increment_error();

        if self.allow_invalid_mir {
            // Replace with unreachable terminator
            true
        } else {
            self.context.should_continue()
        }
    }

    pub fn should_abort(&self) -> bool {
        !self.context.should_continue()
    }
}

impl Default for MirRecovery {
    fn default() -> Self {
        Self::new()
    }
}

// ═══════════════════════════════════════════════════════════════════════
// Unified Recovery Manager
// ═══════════════════════════════════════════════════════════════════════

pub struct RecoveryManager {
    parser: ParserRecovery,
    semantic: SemanticRecovery,
    ownership: OwnershipRecovery,
    mir: MirRecovery,
    collector: DiagnosticCollector,
}

impl RecoveryManager {
    pub fn new() -> Self {
        Self {
            parser: ParserRecovery::new(),
            semantic: SemanticRecovery::new(),
            ownership: OwnershipRecovery::new(),
            mir: MirRecovery::new(),
            collector: DiagnosticCollector::new(),
        }
    }

    pub fn with_parser_recovery(mut self, recovery: ParserRecovery) -> Self {
        self.parser = recovery;
        self
    }

    pub fn with_semantic_recovery(mut self, recovery: SemanticRecovery) -> Self {
        self.semantic = recovery;
        self
    }

    pub fn with_ownership_recovery(mut self, recovery: OwnershipRecovery) -> Self {
        self.ownership = recovery;
        self
    }

    pub fn with_mir_recovery(mut self, recovery: MirRecovery) -> Self {
        self.mir = recovery;
        self
    }

    pub fn collector(&mut self) -> &mut DiagnosticCollector {
        &mut self.collector
    }

    pub fn parser_recovery(&mut self) -> &mut ParserRecovery {
        &mut self.parser
    }

    pub fn semantic_recovery(&mut self) -> &mut SemanticRecovery {
        &mut self.semantic
    }

    pub fn ownership_recovery(&mut self) -> &mut OwnershipRecovery {
        &mut self.ownership
    }

    pub fn mir_recovery(&mut self) -> &mut MirRecovery {
        &mut self.mir
    }

    /// Check if compilation should continue
    pub fn should_continue(&self) -> bool {
        self.parser.context.should_continue()
            && self.semantic.context.should_continue()
            && self.ownership.context.should_continue()
            && self.mir.context.should_continue()
    }

    /// Get total error count
    pub fn total_errors(&self) -> usize {
        self.parser.context.error_count
            + self.semantic.context.error_count
            + self.ownership.context.error_count
            + self.mir.context.error_count
    }
}

impl Default for RecoveryManager {
    fn default() -> Self {
        Self::new()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_recovery_context() {
        let ctx = RecoveryContext::new();
        assert!(ctx.should_continue());
        assert!(!ctx.is_fatal());
    }

    #[test]
    fn test_recovery_context_max_errors() {
        let ctx = RecoveryContext::new().with_max_errors(5);
        assert_eq!(ctx.max_errors, 5);
    }

    #[test]
    fn test_recovery_result() {
        let ok: RecoveryResult<i32> = RecoveryResult::Ok(42);
        assert!(ok.is_ok());
        assert!(!ok.is_recovered());
        assert!(!ok.is_fatal());

        let recovered: RecoveryResult<i32> = RecoveryResult::Recovered(42);
        assert!(!recovered.is_ok());
        assert!(recovered.is_recovered());
        assert!(!recovered.is_fatal());

        let fatal: RecoveryResult<i32> = RecoveryResult::Fatal;
        assert!(!fatal.is_ok());
        assert!(!fatal.is_recovered());
        assert!(fatal.is_fatal());
    }

    #[test]
    fn test_parser_recovery_sync_points() {
        let recovery = ParserRecovery::new();
        let tokens = vec![
            "متغير".to_string(),
            "س".to_string(),
            "=".to_string(),
            "10".to_string(),
            ";".to_string(),
        ];

        let sync_pos = recovery.find_sync_point(&tokens, 0);
        assert_eq!(sync_pos, Some(0)); // "متغير" is a sync point
    }

    #[test]
    fn test_parser_recovery_skip_to_sync() {
        let recovery = ParserRecovery::new();
        let tokens = vec![
            "invalid".to_string(),
            "tokens".to_string(),
            "here".to_string(),
            ";".to_string(),
        ];

        let new_pos = recovery.skip_to_sync(&tokens, 0);
        assert_eq!(new_pos, 3); // Position of ";"
    }

    #[test]
    fn test_recovery_manager() {
        let manager = RecoveryManager::new();
        assert!(manager.should_continue());
        assert_eq!(manager.total_errors(), 0);
    }
}

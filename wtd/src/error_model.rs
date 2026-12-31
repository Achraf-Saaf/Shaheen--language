//! Error Model - Structured compiler errors linked to invariants.
//!
//! Every compiler error is represented as a structured object linked to:
//! - The invariant it violates
//! - The compiler stage where it occurred
//! - The source that detected it
//! - Recovery strategy
//! - Documentation reference
//!
//! B2: Error Model - كل Error مرتبط بـ Invariant

/// Error severity level.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
pub enum ErrorSeverity {
    /// Error - compilation cannot continue.
    Error,
    /// Warning - compilation can continue but should be fixed.
    Warning,
    /// Info - informational message.
    Info,
}

/// Confidence level for recovery suggestions.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
pub enum RecoveryConfidence {
    /// High confidence - recovery is likely to work.
    High,
    /// Medium confidence - recovery may work.
    Medium,
    /// Low confidence - recovery is experimental.
    Low,
}

/// Compiler stage where error occurred.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ErrorStage {
    /// Lexer stage.
    Lexer,
    /// Parser stage.
    Parser,
    /// Name Resolution stage.
    NameResolution,
    /// Semantic Analysis stage.
    Semantic,
    /// Trait Resolution stage.
    TraitResolution,
    /// MIR Generation stage.
    MIR,
    /// Borrow Checking stage.
    BorrowChecker,
    /// NLL stage.
    NLL,
    /// LLVM Code Generation stage.
    LLVM,
    /// Runtime stage.
    Runtime,
    /// Compilation-level validation stage (security/memory/determinism validators).
    Compilation,
}

/// Source that detected the error.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ErrorSource {
    /// Lexer detected the error.
    Lexer,
    /// Parser detected the error.
    Parser,
    /// Semantic Analyzer detected the error.
    Semantic,
    /// Borrow Checker detected the error.
    BorrowChecker,
    /// MIR Validator detected the error.
    MirValidator,
    /// NLL Validator detected the error.
    NllValidator,
    /// LLVM Validator detected the error.
    LlvmValidator,
    /// Security Validator detected the error.
    SecurityValidator,
    /// Memory Validator detected the error.
    MemoryValidator,
    /// Determinism Validator detected the error.
    DeterminismValidator,
    /// Runtime detected the error.
    Runtime,
}

/// Recovery strategy for the error.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum RecoveryStrategy {
    /// No recovery available.
    None,
    /// Add explicit type annotation.
    ExplicitTypeAnnotation,
    /// Add missing import.
    AddImport,
    /// Fix function signature.
    FixFunctionSignature,
    /// Add trait bound.
    AddTraitBound,
    /// Implement trait.
    ImplementTrait,
    /// Fix ownership/borrow.
    FixOwnershipBorrow,
    /// Add lifetime annotation.
    AddLifetimeAnnotation,
    /// Custom recovery message.
    Custom(String),
}

/// Structured compiler error.
#[derive(Debug, Clone)]
pub struct CompilerError {
    /// Error ID (e.g., "E20003").
    pub id: String,
    /// Invariant violated by this error.
    pub invariant: String,
    /// Stage where error occurred.
    pub stage: ErrorStage,
    /// Severity level.
    pub severity: ErrorSeverity,
    /// Source that detected the error.
    pub source: ErrorSource,
    /// Human-readable error message.
    pub message: String,
    /// Recovery strategy suggestion.
    pub recovery: RecoveryStrategy,
    /// Confidence in recovery suggestion.
    pub recovery_confidence: RecoveryConfidence,
    /// Documentation reference (e.g., "docs/errors/E20003.md").
    pub documentation: String,
    /// Span information (file, line, column).
    pub span: Option<ErrorSpan>,
}

/// Error span information.
#[derive(Debug, Clone)]
pub struct ErrorSpan {
    pub file: String,
    pub start_line: usize,
    pub start_column: usize,
    pub end_line: usize,
    pub end_column: usize,
}

impl CompilerError {
    /// Create a new compiler error.
    pub fn new(
        id: String,
        invariant: String,
        stage: ErrorStage,
        severity: ErrorSeverity,
        source: ErrorSource,
        message: String,
        recovery: RecoveryStrategy,
        recovery_confidence: RecoveryConfidence,
        documentation: String,
    ) -> Self {
        CompilerError {
            id,
            invariant,
            stage,
            severity,
            source,
            message,
            recovery,
            recovery_confidence,
            documentation,
            span: None,
        }
    }

    /// Add span information to the error.
    pub fn with_span(mut self, span: ErrorSpan) -> Self {
        self.span = Some(span);
        self
    }

    /// Format the error for display.
    pub fn format(&self) -> String {
        let severity_str = match self.severity {
            ErrorSeverity::Error => "error",
            ErrorSeverity::Warning => "warning",
            ErrorSeverity::Info => "info",
        };

        let recovery_str = match &self.recovery {
            RecoveryStrategy::None => "No recovery available".to_string(),
            RecoveryStrategy::Custom(msg) => msg.clone(),
            _ => format!("{:?}", self.recovery),
        };

        format!(
            "{}[{}]: {}\n  Invariant: {}\n  Stage: {:?}\n  Source: {:?}\n  Recovery: {} (confidence: {:?})\n  Documentation: {}",
            severity_str, self.id, self.message, self.invariant, self.stage, self.source, recovery_str, self.recovery_confidence, self.documentation
        )
    }
}

/// Error collection for a compilation session.
#[derive(Debug, Clone)]
pub struct ErrorCollection {
    pub errors: Vec<CompilerError>,
}

impl ErrorCollection {
    pub fn new() -> Self {
        ErrorCollection { errors: Vec::new() }
    }

    pub fn add_error(&mut self, error: CompilerError) {
        self.errors.push(error);
    }

    pub fn has_errors(&self) -> bool {
        self.errors
            .iter()
            .any(|e| e.severity == ErrorSeverity::Error)
    }

    pub fn has_warnings(&self) -> bool {
        self.errors
            .iter()
            .any(|e| e.severity == ErrorSeverity::Warning)
    }

    pub fn error_count(&self) -> usize {
        self.errors
            .iter()
            .filter(|e| e.severity == ErrorSeverity::Error)
            .count()
    }

    pub fn warning_count(&self) -> usize {
        self.errors
            .iter()
            .filter(|e| e.severity == ErrorSeverity::Warning)
            .count()
    }

    pub fn format(&self) -> String {
        self.errors
            .iter()
            .map(|e| e.format())
            .collect::<Vec<_>>()
            .join("\n\n")
    }
}

impl Default for ErrorCollection {
    fn default() -> Self {
        Self::new()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_compiler_error_creation() {
        let error = CompilerError::new(
            "E20003".to_string(),
            "INV-SEM-02".to_string(),
            ErrorStage::Semantic,
            ErrorSeverity::Error,
            ErrorSource::Semantic,
            "Type inference failed".to_string(),
            RecoveryStrategy::ExplicitTypeAnnotation,
            RecoveryConfidence::High,
            "docs/errors/E20003.md".to_string(),
        );

        assert_eq!(error.id, "E20003");
        assert_eq!(error.invariant, "INV-SEM-02");
        assert_eq!(error.stage, ErrorStage::Semantic);
        assert_eq!(error.severity, ErrorSeverity::Error);
    }

    #[test]
    fn test_compiler_error_with_span() {
        let error = CompilerError::new(
            "E20003".to_string(),
            "INV-SEM-02".to_string(),
            ErrorStage::Semantic,
            ErrorSeverity::Error,
            ErrorSource::Semantic,
            "Type inference failed".to_string(),
            RecoveryStrategy::ExplicitTypeAnnotation,
            RecoveryConfidence::High,
            "docs/errors/E20003.md".to_string(),
        )
        .with_span(ErrorSpan {
            file: "test.sha".to_string(),
            start_line: 10,
            start_column: 5,
            end_line: 10,
            end_column: 15,
        });

        assert!(error.span.is_some());
        assert_eq!(error.span.as_ref().unwrap().file, "test.sha");
    }

    #[test]
    fn test_error_collection() {
        let mut collection = ErrorCollection::new();

        collection.add_error(CompilerError::new(
            "E20003".to_string(),
            "INV-SEM-02".to_string(),
            ErrorStage::Semantic,
            ErrorSeverity::Error,
            ErrorSource::Semantic,
            "Type inference failed".to_string(),
            RecoveryStrategy::ExplicitTypeAnnotation,
            RecoveryConfidence::High,
            "docs/errors/E20003.md".to_string(),
        ));

        collection.add_error(CompilerError::new(
            "W10001".to_string(),
            "INV-SEM-01".to_string(),
            ErrorStage::Semantic,
            ErrorSeverity::Warning,
            ErrorSource::Semantic,
            "Unused variable".to_string(),
            RecoveryStrategy::None,
            RecoveryConfidence::High,
            "docs/errors/W10001.md".to_string(),
        ));

        assert_eq!(collection.error_count(), 1);
        assert_eq!(collection.warning_count(), 1);
        assert!(collection.has_errors());
        assert!(collection.has_warnings());
    }
}

// ═══════════════════════════════════════════════════════════════════════
// Shahin Diagnostics Engine - Core Infrastructure
// ═══════════════════════════════════════════════════════════════════════

use crate::ast::Span;
#[cfg(test)]
use crate::ast::Position;
use std::fmt;

// ═══════════════════════════════════════════════════════════════════════
// Error Severity
// ═══════════════════════════════════════════════════════════════════════

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum Severity {
    Error,
    Warning,
    Note,
    Help,
}

impl Severity {
    pub fn as_str(self) -> &'static str {
        match self {
            Severity::Error => "error",
            Severity::Warning => "warning",
            Severity::Note => "note",
            Severity::Help => "help",
        }
    }
}

// ═══════════════════════════════════════════════════════════════════════
// Diagnostic Category
// ═══════════════════════════════════════════════════════════════════════

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum DiagnosticCategory {
    Parser,
    Semantic,
    Ownership,
    Borrow,
    Lifetime,
    Type,
    MIR,
    SSA,
    Optimization,
    Backend,
    Lint,
    Compiler,
}

impl DiagnosticCategory {
    pub fn as_str(self) -> &'static str {
        match self {
            DiagnosticCategory::Parser => "parser",
            DiagnosticCategory::Semantic => "semantic",
            DiagnosticCategory::Ownership => "ownership",
            DiagnosticCategory::Borrow => "borrow",
            DiagnosticCategory::Lifetime => "lifetime",
            DiagnosticCategory::Type => "type",
            DiagnosticCategory::MIR => "mir",
            DiagnosticCategory::SSA => "ssa",
            DiagnosticCategory::Optimization => "optimization",
            DiagnosticCategory::Backend => "backend",
            DiagnosticCategory::Lint => "lint",
            DiagnosticCategory::Compiler => "compiler",
        }
    }
}

// ═══════════════════════════════════════════════════════════════════════
// Error Code
// ═══════════════════════════════════════════════════════════════════════

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub struct ErrorCode {
    pub code: u16,
    pub category: DiagnosticCategory,
}

impl ErrorCode {
    pub const fn new(code: u16, category: DiagnosticCategory) -> Self {
        Self { code, category }
    }

    pub const fn parser(code: u16) -> Self {
        Self::new(code, DiagnosticCategory::Parser)
    }

    pub const fn semantic(code: u16) -> Self {
        Self::new(code, DiagnosticCategory::Semantic)
    }

    pub const fn ownership(code: u16) -> Self {
        Self::new(code, DiagnosticCategory::Ownership)
    }

    pub const fn borrow(code: u16) -> Self {
        Self::new(code, DiagnosticCategory::Borrow)
    }

    pub const fn type_error(code: u16) -> Self {
        Self::new(code, DiagnosticCategory::Type)
    }

    pub const fn mir(code: u16) -> Self {
        Self::new(code, DiagnosticCategory::MIR)
    }

    pub const fn backend(code: u16) -> Self {
        Self::new(code, DiagnosticCategory::Backend)
    }

    pub const fn lint(code: u16) -> Self {
        Self::new(code, DiagnosticCategory::Lint)
    }

    pub const fn compiler(code: u16) -> Self {
        Self::new(code, DiagnosticCategory::Compiler)
    }

    pub fn as_str(self) -> String {
        let prefix = match self.category {
            DiagnosticCategory::Parser => "E1",
            DiagnosticCategory::Semantic => "E2",
            DiagnosticCategory::Ownership => "E3",
            DiagnosticCategory::Borrow => "E3",
            DiagnosticCategory::Lifetime => "E3",
            DiagnosticCategory::Type => "E2",
            DiagnosticCategory::MIR => "E4",
            DiagnosticCategory::SSA => "E4",
            DiagnosticCategory::Optimization => "E4",
            DiagnosticCategory::Backend => "E5",
            DiagnosticCategory::Lint => "W1",
            DiagnosticCategory::Compiler => "C1",
        };
        format!("{}{:04}", prefix, self.code)
    }
}

impl fmt::Display for ErrorCode {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "{}", self.as_str())
    }
}

// ═══════════════════════════════════════════════════════════════════════
// Label - Secondary spans with messages
// ═══════════════════════════════════════════════════════════════════════

#[derive(Clone, Debug)]
pub struct Label {
    pub span: Span,
    pub message: String,
    pub style: LabelStyle,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum LabelStyle {
    Primary,
    Secondary,
    Suggestion,
}

impl Label {
    pub fn new(span: Span, message: impl Into<String>) -> Self {
        Self {
            span,
            message: message.into(),
            style: LabelStyle::Secondary,
        }
    }

    pub fn primary(span: Span, message: impl Into<String>) -> Self {
        Self {
            span,
            message: message.into(),
            style: LabelStyle::Primary,
        }
    }

    pub fn suggestion(span: Span, message: impl Into<String>) -> Self {
        Self {
            span,
            message: message.into(),
            style: LabelStyle::Suggestion,
        }
    }
}

// ═══════════════════════════════════════════════════════════════════════
// Suggestion - Code fixes
// ═══════════════════════════════════════════════════════════════════════

#[derive(Clone, Debug)]
pub struct Suggestion {
    pub span: Option<Span>,
    pub message: String,
    pub suggestion_code: String,
    pub applicability: Applicability,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Applicability {
    MachineApplicable,
    HasPlaceholders,
    MaybeIncorrect,
    Unspecified,
}

impl Suggestion {
    pub fn new(
        message: impl Into<String>,
        suggestion_code: impl Into<String>,
    ) -> Self {
        Self {
            span: None,
            message: message.into(),
            suggestion_code: suggestion_code.into(),
            applicability: Applicability::Unspecified,
        }
    }

    pub fn with_span(mut self, span: Span) -> Self {
        self.span = Some(span);
        self
    }

    pub fn with_applicability(mut self, applicability: Applicability) -> Self {
        self.applicability = applicability;
        self
    }
}

// ═══════════════════════════════════════════════════════════════════════
// Diagnostic - The core diagnostic structure
// ═══════════════════════════════════════════════════════════════════════

#[derive(Clone, Debug)]
pub struct Diagnostic {
    pub code: ErrorCode,
    pub severity: Severity,
    pub message: String,
    pub primary_span: Option<Span>,
    pub labels: Vec<Label>,
    pub notes: Vec<String>,
    pub suggestions: Vec<Suggestion>,
    pub category: DiagnosticCategory,
    pub file_id: Option<usize>,
}

impl Diagnostic {
    pub fn new(code: ErrorCode, message: impl Into<String>) -> Self {
        Self {
            code,
            severity: Severity::Error,
            message: message.into(),
            primary_span: None,
            labels: Vec::new(),
            notes: Vec::new(),
            suggestions: Vec::new(),
            category: code.category,
            file_id: None,
        }
    }

    pub fn warning(code: ErrorCode, message: impl Into<String>) -> Self {
        Self {
            code,
            severity: Severity::Warning,
            message: message.into(),
            primary_span: None,
            labels: Vec::new(),
            notes: Vec::new(),
            suggestions: Vec::new(),
            category: code.category,
            file_id: None,
        }
    }

    pub fn note(code: ErrorCode, message: impl Into<String>) -> Self {
        Self {
            code,
            severity: Severity::Note,
            message: message.into(),
            primary_span: None,
            labels: Vec::new(),
            notes: Vec::new(),
            suggestions: Vec::new(),
            category: code.category,
            file_id: None,
        }
    }

    pub fn with_primary_span(mut self, span: Span) -> Self {
        self.primary_span = Some(span);
        self
    }

    pub fn with_label(mut self, label: Label) -> Self {
        self.labels.push(label);
        self
    }

    pub fn with_note(mut self, note: impl Into<String>) -> Self {
        self.notes.push(note.into());
        self
    }

    pub fn with_suggestion(mut self, suggestion: Suggestion) -> Self {
        self.suggestions.push(suggestion);
        self
    }

    pub fn with_file_id(mut self, file_id: usize) -> Self {
        self.file_id = Some(file_id);
        self
    }
}

// ═══════════════════════════════════════════════════════════════════════
// DiagnosticBuilder - Fluent API for building diagnostics
// ═══════════════════════════════════════════════════════════════════════

pub struct DiagnosticBuilder {
    diagnostic: Diagnostic,
}

impl DiagnosticBuilder {
    pub fn new(code: ErrorCode, message: impl Into<String>) -> Self {
        Self {
            diagnostic: Diagnostic::new(code, message),
        }
    }

    pub fn warning(code: ErrorCode, message: impl Into<String>) -> Self {
        Self {
            diagnostic: Diagnostic::warning(code, message),
        }
    }

    pub fn note(code: ErrorCode, message: impl Into<String>) -> Self {
        Self {
            diagnostic: Diagnostic::note(code, message),
        }
    }

    pub fn primary_span(mut self, span: Span) -> Self {
        self.diagnostic.primary_span = Some(span);
        self
    }

    pub fn label(mut self, span: Span, message: impl Into<String>) -> Self {
        self.diagnostic.labels.push(Label::new(span, message));
        self
    }

    pub fn primary_label(mut self, span: Span, message: impl Into<String>) -> Self {
        self.diagnostic.labels.push(Label::primary(span, message));
        self
    }

    pub fn suggestion_label(mut self, span: Span, message: impl Into<String>) -> Self {
        self.diagnostic.labels.push(Label::suggestion(span, message));
        self
    }

    pub fn with_note(mut self, note: impl Into<String>) -> Self {
        self.diagnostic.notes.push(note.into());
        self
    }

    pub fn suggestion(
        mut self,
        message: impl Into<String>,
        suggestion_code: impl Into<String>,
    ) -> Self {
        self.diagnostic.suggestions.push(Suggestion::new(message, suggestion_code));
        self
    }

    pub fn suggestion_with_span(
        mut self,
        span: Span,
        message: impl Into<String>,
        suggestion_code: impl Into<String>,
    ) -> Self {
        self.diagnostic
            .suggestions
            .push(Suggestion::new(message, suggestion_code).with_span(span));
        self
    }

    pub fn file_id(mut self, file_id: usize) -> Self {
        self.diagnostic.file_id = Some(file_id);
        self
    }

    pub fn build(self) -> Diagnostic {
        self.diagnostic
    }
}

impl From<DiagnosticBuilder> for Diagnostic {
    fn from(builder: DiagnosticBuilder) -> Self {
        builder.build()
    }
}

// ═══════════════════════════════════════════════════════════════════════
// Predefined Error Codes (will be expanded)
// ═══════════════════════════════════════════════════════════════════════

pub mod error_codes {
    use super::ErrorCode;

    // Parser errors (E1000-E1999)
    pub const PARSE_UNEXPECTED_TOKEN: ErrorCode = ErrorCode::parser(1);
    pub const PARSE_INVALID_SYNTAX: ErrorCode = ErrorCode::parser(2);
    pub const PARSE_UNEXPECTED_EOF: ErrorCode = ErrorCode::parser(3);
    pub const PARSE_INVALID_ESCAPE: ErrorCode = ErrorCode::parser(4);
    pub const PARSE_INVALID_NUMBER: ErrorCode = ErrorCode::parser(5);

    // Semantic errors (E2000-E2999)
    pub const SEM_UNDEFINED_VARIABLE: ErrorCode = ErrorCode::semantic(1);
    pub const SEM_ALREADY_DEFINED: ErrorCode = ErrorCode::semantic(2);
    pub const SEM_TYPE_MISMATCH: ErrorCode = ErrorCode::semantic(3);
    pub const SEM_INVALID_OPERATION: ErrorCode = ErrorCode::semantic(4);
    pub const SEM_INVALID_ARGUMENT: ErrorCode = ErrorCode::semantic(5);
    pub const SEM_RETURN_OUTSIDE_FUNCTION: ErrorCode = ErrorCode::semantic(6);
    pub const SEM_INVALID_BREAK: ErrorCode = ErrorCode::semantic(7);
    pub const SEM_INVALID_CONTINUE: ErrorCode = ErrorCode::semantic(8);
    pub const SEM_MISSING_RETURN_VALUE: ErrorCode = ErrorCode::semantic(9);
    pub const SEM_INVALID_FUNCTION_CALL: ErrorCode = ErrorCode::semantic(10);
    pub const SEM_INVALID_SWITCH: ErrorCode = ErrorCode::semantic(11);
    pub const SEM_DUPLICATE_CASE: ErrorCode = ErrorCode::semantic(12);
    pub const SEM_DUPLICATE_IMPL: ErrorCode = ErrorCode::semantic(13);

    // A3 [M-3]: unresolved generic-type inference. Renders E20018.
    // semantic(18) is the first number unused in the E2xxxx render space
    // (used: semantic 1-13,20-23; type_error 1-17,100-164). It is a
    // SEMANTIC-category code, distinct from the colliding E20001
    // (SEM_UNDEFINED_VARIABLE == trait TRAIT_NOT_IMPLEMENTED error). A valid
    // program must never reach MIR monomorphization on this path: the code is
    // emitted at the semantic layer (coded channel, Arabic message) as the
    // last barrier BEFORE ArenaToMir, then STOP — no MIR specialization, no
    // ICE, no Unknown back door.
    pub const SEM_GENERIC_INFERENCE: ErrorCode = ErrorCode::semantic(18);

    // Object safety errors (E2000-E2999)
    pub const OBJECT_SAFETY_GENERIC_METHOD: ErrorCode = ErrorCode::semantic(20);
    pub const OBJECT_SAFETY_SELF_BY_VALUE: ErrorCode = ErrorCode::semantic(21);
    pub const OBJECT_SAFETY_SELF_RETURN: ErrorCode = ErrorCode::semantic(22);
    pub const OBJECT_SAFETY_ASSOCIATED_TYPE: ErrorCode = ErrorCode::semantic(23);

    // Ownership errors (E3000-E3999)
    pub const OWN_CANNOT_MOVE: ErrorCode = ErrorCode::ownership(1);
    pub const OWN_CANNOT_BORROW: ErrorCode = ErrorCode::ownership(2);
    pub const OWN_USE_AFTER_MOVE: ErrorCode = ErrorCode::ownership(3);
    pub const OWN_CANNOT_DEREFERENCE: ErrorCode = ErrorCode::ownership(4);
    pub const OWN_INVALID_TYPE_CAST: ErrorCode = ErrorCode::ownership(5);
    pub const OWN_OPTIONAL_UNWRAP_REQUIRED: ErrorCode = ErrorCode::ownership(6);
    pub const OWN_INVALID_INDEX: ErrorCode = ErrorCode::ownership(7);
    pub const OWN_INDEX_OUT_OF_BOUNDS: ErrorCode = ErrorCode::ownership(8);
    pub const OWN_DIVISION_BY_ZERO: ErrorCode = ErrorCode::ownership(9);

    // MIR errors (E4000-E4999)
    pub const MIR_INVALID_BLOCK: ErrorCode = ErrorCode::mir(1);
    pub const MIR_INVALID_TERMINATOR: ErrorCode = ErrorCode::mir(2);
    pub const MIR_INVALID_PLACE: ErrorCode = ErrorCode::mir(3);
    pub const MIR_INVALID_RVALUE: ErrorCode = ErrorCode::mir(4);

    // Backend errors (E5000-E5999)
    pub const BACKEND_LLVM_ERROR: ErrorCode = ErrorCode::backend(1);
    pub const BACKEND_CODEGEN_ERROR: ErrorCode = ErrorCode::backend(2);
    pub const BACKEND_LINK_ERROR: ErrorCode = ErrorCode::backend(3);

    // Lint warnings (W1000-W1999)
    pub const LINT_UNUSED_VARIABLE: ErrorCode = ErrorCode::lint(1);
    pub const LINT_UNUSED_FUNCTION: ErrorCode = ErrorCode::lint(2);
    pub const LINT_DEAD_CODE: ErrorCode = ErrorCode::lint(3);
    pub const LINT_UNUSED_BORROW: ErrorCode = ErrorCode::lint(4);

    // Compiler internal errors (C1000-C1999)
    pub const COMPILER_MISSING_SIGNATURE: ErrorCode = ErrorCode::compiler(1);
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_error_code_formatting() {
        let code = error_codes::SEM_UNDEFINED_VARIABLE;
        assert_eq!(code.as_str(), "E20001");
    }

    #[test]
    fn test_diagnostic_builder() {
        let span = Span {
            start: Position { line: 1, column: 5 },
            end: Position { line: 1, column: 10 },
        };

        let diagnostic = DiagnosticBuilder::new(error_codes::SEM_UNDEFINED_VARIABLE, "variable not found")
            .primary_span(span.clone())
            .with_note("variables must be declared before use")
            .suggestion("declare the variable", "let x = 42;")
            .build();

        assert_eq!(diagnostic.code, error_codes::SEM_UNDEFINED_VARIABLE);
        assert_eq!(diagnostic.severity, Severity::Error);
        assert_eq!(diagnostic.message, "variable not found");
        assert_eq!(diagnostic.primary_span, Some(span));
        assert_eq!(diagnostic.notes.len(), 1);
        assert_eq!(diagnostic.suggestions.len(), 1);
    }

    #[test]
    fn test_warning_diagnostic() {
        let diagnostic = Diagnostic::warning(error_codes::LINT_UNUSED_VARIABLE, "unused variable");
        assert_eq!(diagnostic.severity, Severity::Warning);
    }

    #[test]
    fn test_label_styles() {
        let span = Span {
            start: Position { line: 1, column: 1 },
            end: Position { line: 1, column: 5 },
        };

        let primary = Label::primary(span.clone(), "primary");
        assert_eq!(primary.style, LabelStyle::Primary);

        let secondary = Label::new(span.clone(), "secondary");
        assert_eq!(secondary.style, LabelStyle::Secondary);

        let suggestion = Label::suggestion(span, "suggestion");
        assert_eq!(suggestion.style, LabelStyle::Suggestion);
    }
}

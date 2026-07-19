// T2.3: Error Builder
// Fluent API for constructing diagnostics and ICE errors

use crate::diagnostics::diagnostic::{Diagnostic, DiagnosticSpan, RelatedDiagnostic, DiagnosticLevel};
use crate::diagnostics::ice::{Ice, IceSpan, CompilerStage, CompilerPipeline};
use crate::diagnostics::codes::IceCode;
use std::path::PathBuf;

/// Builder for creating user-facing diagnostics
pub struct DiagnosticBuilder {
    diagnostic: Diagnostic,
}

impl DiagnosticBuilder {
    /// Start building a new diagnostic
    pub fn new(level: DiagnosticLevel, message: impl Into<String>) -> Self {
        DiagnosticBuilder {
            diagnostic: Diagnostic::new(level, message),
        }
    }
    
    /// Build an error
    pub fn error(message: impl Into<String>) -> Self {
        Self::new(DiagnosticLevel::Error, message)
    }
    
    /// Build a warning
    pub fn warning(message: impl Into<String>) -> Self {
        Self::new(DiagnosticLevel::Warning, message)
    }
    
    /// Build a note
    pub fn note(message: impl Into<String>) -> Self {
        Self::new(DiagnosticLevel::Note, message)
    }
    
    /// Set the error code
    pub fn code(mut self, code: impl Into<String>) -> Self {
        self.diagnostic.code = Some(code.into());
        self
    }
    
    /// Set the source file
    pub fn file(mut self, file: impl Into<PathBuf>) -> Self {
        self.diagnostic.source_file = Some(file.into());
        self
    }
    
    /// Set the span
    pub fn span(mut self, span: DiagnosticSpan) -> Self {
        self.diagnostic.span = Some(span);
        self
    }
    
    /// Add a suggestion
    pub fn suggestion(mut self, suggestion: impl Into<String>) -> Self {
        self.diagnostic.suggestions.push(suggestion.into());
        self
    }
    
    /// Add a related diagnostic
    pub fn related(mut self, related: RelatedDiagnostic) -> Self {
        self.diagnostic.related.push(related);
        self
    }
    
    /// Build the diagnostic
    pub fn build(self) -> Diagnostic {
        self.diagnostic
    }
}

/// Builder for creating ICE errors
pub struct IceBuilder {
    ice: Ice,
}

impl IceBuilder {
    /// Start building a new ICE
    pub fn new(code: IceCode, stage: CompilerStage, reason: impl Into<String>) -> Self {
        IceBuilder {
            ice: Ice::new(code, stage, reason),
        }
    }
    
    /// Set the source file
    pub fn file(mut self, file: impl Into<PathBuf>) -> Self {
        self.ice = self.ice.with_source_file(file);
        self
    }
    
    /// Set the span
    pub fn span(mut self, span: IceSpan) -> Self {
        self.ice = self.ice.with_span(span);
        self
    }
    
    /// Set a suggestion
    pub fn suggestion(mut self, suggestion: impl Into<String>) -> Self {
        self.ice = self.ice.with_suggestion(suggestion);
        self
    }
    
    /// Set the bug report URL
    pub fn bug_report_url(mut self, url: impl Into<String>) -> Self {
        self.ice = self.ice.with_bug_report_url(url);
        self
    }
    
    /// Set the compiler pipeline
    pub fn pipeline(mut self, pipeline: CompilerPipeline) -> Self {
        self.ice = self.ice.with_pipeline(pipeline);
        self
    }
    
    /// Build the ICE
    pub fn build(self) -> Ice {
        self.ice
    }
    
    /// Build and convert to Diagnostic
    pub fn build_diagnostic(self) -> Diagnostic {
        Diagnostic::from_ice(&self.ice)
    }
}

/// Convenience macro for creating ICE errors
#[macro_export]
macro_rules! ice {
    ($code:expr, $stage:expr, $reason:expr) => {
        $crate::diagnostics::error_builder::IceBuilder::new($code, $stage, $reason)
    };
    ($code:expr, $stage:expr, $reason:expr, $($field:ident $value:expr),+) => {
        $crate::diagnostics::error_builder::IceBuilder::new($code, $stage, $reason)
            $(.$field($value))+
    };
}

/// Convenience macro for creating diagnostics
#[macro_export]
macro_rules! diag {
    ($level:expr, $message:expr) => {
        $crate::diagnostics::error_builder::DiagnosticBuilder::new($level, $message)
    };
    ($level:expr, $message:expr, $($field:ident $value:expr),+) => {
        $crate::diagnostics::error_builder::DiagnosticBuilder::new($level, $message)
            $(.$field($value))+
    };
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_diagnostic_builder() {
        let diag = DiagnosticBuilder::error("Type mismatch")
            .code("E0001")
            .file("test.sha")
            .suggestion("Check types")
            .build();
        
        assert_eq!(diag.level, DiagnosticLevel::Error);
        assert_eq!(diag.code, Some("E0001".to_string()));
        assert_eq!(diag.suggestions.len(), 1);
    }

    #[test]
    fn test_ice_builder() {
        let ice = IceBuilder::new(IceCode::UnexpectedTypeId, CompilerStage::SemanticAnalysis, "Type ID not found")
            .file("test.sha")
            .suggestion("Check type inference")
            .build();
        
        assert_eq!(ice.code_str(), "ICE0200");
        assert!(ice.source_file.is_some());
        assert_eq!(ice.suggestion.is_some(), true);
    }

    #[test]
    fn test_ice_builder_diagnostic() {
        let diag = IceBuilder::new(IceCode::UnexpectedToken, CompilerStage::Lexer, "Unexpected token")
            .build_diagnostic();
        
        assert_eq!(diag.level, DiagnosticLevel::Ice);
        assert!(diag.is_ice);
    }
}

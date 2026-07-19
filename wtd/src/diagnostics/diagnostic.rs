// T2.3: General Diagnostic Structure
// User-facing diagnostics (errors, warnings, notes) vs internal ICE

use crate::diagnostics::ice::Ice;
use std::path::PathBuf;

/// Diagnostic severity level
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
pub enum DiagnosticLevel {
    Note,
    Warning,
    Error,
    Ice, // Internal Compiler Error
}

/// General diagnostic
#[derive(Debug, Clone)]
pub struct Diagnostic {
    pub level: DiagnosticLevel,
    pub code: Option<String>,
    pub message: String,
    pub source_file: Option<PathBuf>,
    pub span: Option<DiagnosticSpan>,
    pub suggestions: Vec<String>,
    pub related: Vec<RelatedDiagnostic>,
    pub is_ice: bool,
}

/// Span information for diagnostics
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct DiagnosticSpan {
    pub start_line: usize,
    pub end_line: usize,
    pub start_column: usize,
    pub end_column: usize,
    pub source_snippet: String,
    pub highlight: Option<SpanHighlight>,
}

/// How to highlight the span
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum SpanHighlight {
    Underline,
    Squiggly,
    Primary,
    Secondary,
}

/// Related diagnostic (notes, help, etc.)
#[derive(Debug, Clone)]
pub struct RelatedDiagnostic {
    pub level: DiagnosticLevel,
    pub message: String,
    pub span: Option<DiagnosticSpan>,
}

impl Diagnostic {
    /// Create a new diagnostic
    pub fn new(level: DiagnosticLevel, message: impl Into<String>) -> Self {
        Diagnostic {
            level,
            code: None,
            message: message.into(),
            source_file: None,
            span: None,
            suggestions: Vec::new(),
            related: Vec::new(),
            is_ice: false,
        }
    }
    
    /// Create an error diagnostic
    pub fn error(message: impl Into<String>) -> Self {
        Self::new(DiagnosticLevel::Error, message)
    }
    
    /// Create a warning diagnostic
    pub fn warning(message: impl Into<String>) -> Self {
        Self::new(DiagnosticLevel::Warning, message)
    }
    
    /// Create a note diagnostic
    pub fn note(message: impl Into<String>) -> Self {
        Self::new(DiagnosticLevel::Note, message)
    }
    
    /// Create an ICE diagnostic from an Ice struct
    pub fn from_ice(ice: &Ice) -> Self {
        let mut diag = Self::new(DiagnosticLevel::Ice, ice.reason.clone());
        diag.code = Some(ice.code_str());
        diag.source_file = ice.source_file.clone();
        
        if let Some(ice_span) = &ice.span {
            diag.span = Some(DiagnosticSpan {
                start_line: ice_span.start_line,
                end_line: ice_span.end_line,
                start_column: ice_span.start_column,
                end_column: ice_span.end_column,
                source_snippet: ice_span.source_snippet.clone(),
                highlight: Some(SpanHighlight::Primary),
            });
        }
        
        if let Some(suggestion) = &ice.suggestion {
            diag.suggestions.push(suggestion.clone());
        }
        
        diag.is_ice = true;
        diag
    }
    
    /// Set the diagnostic code
    pub fn with_code(mut self, code: impl Into<String>) -> Self {
        self.code = Some(code.into());
        self
    }
    
    /// Set the source file
    pub fn with_source_file(mut self, file: impl Into<PathBuf>) -> Self {
        self.source_file = Some(file.into());
        self
    }
    
    /// Set the span
    pub fn with_span(mut self, span: DiagnosticSpan) -> Self {
        self.span = Some(span);
        self
    }
    
    /// Add a suggestion
    pub fn with_suggestion(mut self, suggestion: impl Into<String>) -> Self {
        self.suggestions.push(suggestion.into());
        self
    }
    
    /// Add a related diagnostic
    pub fn with_related(mut self, related: RelatedDiagnostic) -> Self {
        self.related.push(related);
        self
    }
}

impl DiagnosticSpan {
    /// Create a new span
    pub fn new(start_line: usize, end_line: usize, start_column: usize, end_column: usize, source_snippet: impl Into<String>) -> Self {
        DiagnosticSpan {
            start_line,
            end_line,
            start_column,
            end_column,
            source_snippet: source_snippet.into(),
            highlight: None,
        }
    }
    
    /// Set the highlight style
    pub fn with_highlight(mut self, highlight: SpanHighlight) -> Self {
        self.highlight = Some(highlight);
        self
    }
}

impl RelatedDiagnostic {
    /// Create a new related diagnostic
    pub fn new(level: DiagnosticLevel, message: impl Into<String>) -> Self {
        RelatedDiagnostic {
            level,
            message: message.into(),
            span: None,
        }
    }
    
    /// Set the span
    pub fn with_span(mut self, span: DiagnosticSpan) -> Self {
        self.span = Some(span);
        self
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_diagnostic_creation() {
        let diag = Diagnostic::error("Type mismatch");
        
        assert_eq!(diag.level, DiagnosticLevel::Error);
        assert_eq!(diag.message, "Type mismatch");
    }

    #[test]
    fn test_diagnostic_builder() {
        let diag = Diagnostic::warning("Unused variable")
            .with_code("W0001")
            .with_source_file("test.sha")
            .with_suggestion("Remove the variable");
        
        assert_eq!(diag.code, Some("W0001".to_string()));
        assert!(diag.source_file.is_some());
        assert_eq!(diag.suggestions.len(), 1);
    }

    #[test]
    fn test_diagnostic_from_ice() {
        use crate::diagnostics::IceCode;
        use crate::diagnostics::CompilerStage;
        
        let ice = Ice::new(IceCode::UnexpectedTypeId, CompilerStage::SemanticAnalysis, "Type ID not found")
            .with_source_file("test.sha");
        
        let diag = Diagnostic::from_ice(&ice);
        
        assert_eq!(diag.level, DiagnosticLevel::Ice);
        assert_eq!(diag.code, Some("ICE0200".to_string()));
        assert!(diag.is_ice);
    }
}

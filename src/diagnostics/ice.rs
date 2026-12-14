// T2.3: Internal Compiler Error Structure
// Comprehensive ICE reporting with Stage, Reason, Source File, Span, Suggestion, Bug Report URL

use crate::diagnostics::codes::IceCode;
use std::path::PathBuf;

/// Internal Compiler Error
#[derive(Debug, Clone)]
pub struct Ice {
    pub code: IceCode,
    pub stage: CompilerStage,
    pub reason: String,
    pub source_file: Option<PathBuf>,
    pub span: Option<IceSpan>,
    pub suggestion: Option<String>,
    pub bug_report_url: Option<String>,
    pub compiler_version: String,
    pub pipeline: CompilerPipeline,
}

/// Compiler stage where ICE occurred
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum CompilerStage {
    Lexer,
    Parser,
    SemanticAnalysis,
    MIR,
    LLVM,
    Arena,
    General,
}

/// Compiler pipeline variant
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum CompilerPipeline {
    Arena,
    Legacy,
}

/// Span information for ICE
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct IceSpan {
    pub start_line: usize,
    pub end_line: usize,
    pub start_column: usize,
    pub end_column: usize,
    pub source_snippet: String,
}

impl Ice {
    /// Create a new ICE
    pub fn new(code: IceCode, stage: CompilerStage, reason: impl Into<String>) -> Self {
        Ice {
            code,
            stage,
            reason: reason.into(),
            source_file: None,
            span: None,
            suggestion: None,
            bug_report_url: None,
            compiler_version: env!("CARGO_PKG_VERSION").to_string(),
            pipeline: CompilerPipeline::Arena,
        }
    }

    /// Set the source file
    pub fn with_source_file(mut self, file: impl Into<PathBuf>) -> Self {
        self.source_file = Some(file.into());
        self
    }

    /// Set the span
    pub fn with_span(mut self, span: IceSpan) -> Self {
        self.span = Some(span);
        self
    }

    /// Set a suggestion
    pub fn with_suggestion(mut self, suggestion: impl Into<String>) -> Self {
        self.suggestion = Some(suggestion.into());
        self
    }

    /// Set the bug report URL
    pub fn with_bug_report_url(mut self, url: impl Into<String>) -> Self {
        self.bug_report_url = Some(url.into());
        self
    }

    /// Set the compiler pipeline
    pub fn with_pipeline(mut self, pipeline: CompilerPipeline) -> Self {
        self.pipeline = pipeline;
        self
    }

    /// Get the formatted ICE code
    pub fn code_str(&self) -> String {
        self.code.as_str()
    }

    /// Get the stage name
    pub fn stage_name(&self) -> &'static str {
        match self.stage {
            CompilerStage::Lexer => "Lexer",
            CompilerStage::Parser => "Parser",
            CompilerStage::SemanticAnalysis => "Semantic Analysis",
            CompilerStage::MIR => "MIR",
            CompilerStage::LLVM => "LLVM",
            CompilerStage::Arena => "Arena",
            CompilerStage::General => "General",
        }
    }

    /// Get the pipeline name
    pub fn pipeline_name(&self) -> &'static str {
        match self.pipeline {
            CompilerPipeline::Arena => "Arena",
            CompilerPipeline::Legacy => "Legacy",
        }
    }
}

impl IceSpan {
    /// Create a new span
    pub fn new(
        start_line: usize,
        end_line: usize,
        start_column: usize,
        end_column: usize,
        source_snippet: impl Into<String>,
    ) -> Self {
        IceSpan {
            start_line,
            end_line,
            start_column,
            end_column,
            source_snippet: source_snippet.into(),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_ice_creation() {
        let ice = Ice::new(
            IceCode::UnexpectedTypeId,
            CompilerStage::SemanticAnalysis,
            "Type ID not found",
        );

        assert_eq!(ice.code_str(), "ICE0200");
        assert_eq!(ice.stage_name(), "Semantic Analysis");
        assert_eq!(ice.reason, "Type ID not found");
    }

    #[test]
    fn test_ice_builder() {
        let ice = Ice::new(
            IceCode::UnexpectedToken,
            CompilerStage::Lexer,
            "Unexpected token",
        )
        .with_source_file("test.sha")
        .with_span(IceSpan::new(1, 1, 0, 5, "hello"))
        .with_suggestion("Check your syntax")
        .with_pipeline(CompilerPipeline::Arena);

        assert!(ice.source_file.is_some());
        assert!(ice.span.is_some());
        assert!(ice.suggestion.is_some());
        assert_eq!(ice.pipeline, CompilerPipeline::Arena);
    }

    #[test]
    fn test_ice_span() {
        let span = IceSpan::new(10, 15, 5, 10, "let x = 5");

        assert_eq!(span.start_line, 10);
        assert_eq!(span.end_line, 15);
        assert_eq!(span.source_snippet, "let x = 5");
    }
}

// T2.3: Diagnostic Formatter
// Format diagnostics for console output, JSON, and other formats

use crate::diagnostics::diagnostic::{Diagnostic, DiagnosticLevel, DiagnosticSpan, SpanHighlight};
use crate::diagnostics::ice::Ice;

/// Formatter for diagnostics
pub struct DiagnosticFormatter {
    use_colors: bool,
    show_source: bool,
}

impl DiagnosticFormatter {
    /// Create a new formatter
    pub fn new() -> Self {
        DiagnosticFormatter {
            use_colors: true,
            show_source: true,
        }
    }
    
    /// Disable colors
    pub fn without_colors(mut self) -> Self {
        self.use_colors = false;
        self
    }
    
    /// Disable source snippets
    pub fn without_source(mut self) -> Self {
        self.show_source = false;
        self
    }
    
    /// Format a diagnostic as a string
    pub fn format(&self, diagnostic: &Diagnostic) -> String {
        let mut output = String::new();
        
        // Header
        self.format_header(&mut output, diagnostic);
        
        // Source location
        if let Some(file) = &diagnostic.source_file {
            output.push_str(&format!("  --> {}:{}:{}\n", 
                file.display(),
                diagnostic.span.as_ref().map(|s| s.start_line).unwrap_or(0),
                diagnostic.span.as_ref().map(|s| s.start_column).unwrap_or(0)
            ));
        }
        
        // Source snippet
        if self.show_source {
            if let Some(span) = &diagnostic.span {
                self.format_span(&mut output, span);
            }
        }
        
        // Message
        output.push_str(&format!("  {}\n", diagnostic.message));
        
        // Suggestions
        for suggestion in &diagnostic.suggestions {
            output.push_str(&format!("  help: {}\n", suggestion));
        }
        
        // Related diagnostics
        for related in &diagnostic.related {
            self.format_related(&mut output, related);
        }
        
        output
    }
    
    /// Format an ICE as a string
    pub fn format_ice(&self, ice: &Ice) -> String {
        let mut output = String::new();
        
        output.push_str(&self.color("error:", "red"));
        output.push_str(&format!(" Internal Compiler Error\n\n"));
        
        output.push_str(&format!("  Code: {}\n", ice.code_str()));
        output.push_str(&format!("  Stage: {}\n", ice.stage_name()));
        output.push_str(&format!("  Reason: {}\n", ice.reason));
        output.push_str(&format!("  Compiler: Shahin {}\n", ice.compiler_version));
        output.push_str(&format!("  Pipeline: {}\n", ice.pipeline_name()));
        
        if let Some(file) = &ice.source_file {
            output.push_str(&format!("  File: {}\n", file.display()));
        }
        
        if let Some(span) = &ice.span {
            output.push_str(&format!("  Line: {}-{}\n", span.start_line, span.end_line));
            if self.show_source {
                output.push_str(&format!("  Source: {}\n", span.source_snippet));
            }
        }
        
        if let Some(suggestion) = &ice.suggestion {
            output.push_str(&format!("  Suggestion: {}\n", suggestion));
        }
        
        if let Some(url) = &ice.bug_report_url {
            output.push_str(&format!("\n  Please report this bug at: {}\n", url));
        }
        
        output
    }
    
    /// Format multiple diagnostics
    pub fn format_multiple(&self, diagnostics: &[Diagnostic]) -> String {
        let mut output = String::new();
        
        for (i, diag) in diagnostics.iter().enumerate() {
            if i > 0 {
                output.push_str("\n");
            }
            output.push_str(&self.format(diag));
        }
        
        output
    }
    
    fn format_header(&self, output: &mut String, diagnostic: &Diagnostic) {
        let level_str = match diagnostic.level {
            DiagnosticLevel::Note => "note",
            DiagnosticLevel::Warning => "warning",
            DiagnosticLevel::Error => "error",
            DiagnosticLevel::Ice => "error: Internal Compiler Error",
        };
        
        let color = match diagnostic.level {
            DiagnosticLevel::Note => "cyan",
            DiagnosticLevel::Warning => "yellow",
            DiagnosticLevel::Error => "red",
            DiagnosticLevel::Ice => "red",
        };
        
        output.push_str(&self.color(level_str, color));
        
        if let Some(code) = &diagnostic.code {
            output.push_str(&format!("[{}]", code));
        }
        
        output.push('\n');
    }
    
    fn format_span(&self, output: &mut String, span: &DiagnosticSpan) {
        output.push_str(&format!("   |\n"));
        output.push_str(&format!("{} | {}\n", span.start_line, span.source_snippet));
        output.push_str(&format!("   |"));
        
        // Calculate padding for the underline
        let padding = span.start_column;
        let width = span.end_column - span.start_column;
        
        for _ in 0..padding {
            output.push(' ');
        }
        
        let underline_char = match span.highlight {
            Some(SpanHighlight::Squiggly) => "~",
            Some(SpanHighlight::Primary) => "^",
            Some(SpanHighlight::Secondary) => "-",
            Some(SpanHighlight::Underline) | None => "-",
        };
        
        for _ in 0..width {
            output.push_str(underline_char);
        }
        
        output.push('\n');
    }
    
    fn format_related(&self, output: &mut String, related: &crate::diagnostics::diagnostic::RelatedDiagnostic) {
        let level_str = match related.level {
            DiagnosticLevel::Note => "note",
            DiagnosticLevel::Warning => "warning",
            DiagnosticLevel::Error => "error",
            DiagnosticLevel::Ice => "error",
        };
        
        let color = match related.level {
            DiagnosticLevel::Note => "cyan",
            DiagnosticLevel::Warning => "yellow",
            DiagnosticLevel::Error => "red",
            DiagnosticLevel::Ice => "red",
        };
        
        output.push_str(&self.color(level_str, color));
        output.push_str(&format!(": {}\n", related.message));
    }
    
    fn color(&self, text: &str, color: &str) -> String {
        if !self.use_colors {
            return text.to_string();
        }
        
        let color_code = match color {
            "red" => "31",
            "green" => "32",
            "yellow" => "33",
            "blue" => "34",
            "cyan" => "36",
            _ => return text.to_string(),
        };
        
        format!("\x1b[{}m{}\x1b[0m", color_code, text)
    }
}

impl Default for DiagnosticFormatter {
    fn default() -> Self {
        Self::new()
    }
}

/// JSON formatter for diagnostics
pub struct JsonFormatter;

impl JsonFormatter {
    /// Format a diagnostic as JSON
    pub fn format(diagnostic: &Diagnostic) -> String {
        let mut output = String::new();
        
        output.push_str("{\n");
        output.push_str(&format!("  \"level\": \"{:?}\",\n", diagnostic.level));
        
        if let Some(code) = &diagnostic.code {
            output.push_str(&format!("  \"code\": \"{}\",\n", code));
        }
        
        output.push_str(&format!("  \"message\": \"{}\",\n", diagnostic.message));
        
        if let Some(file) = &diagnostic.source_file {
            output.push_str(&format!("  \"file\": \"{}\",\n", file.display()));
        }
        
        if let Some(span) = &diagnostic.span {
            output.push_str(&format!("  \"span\": {{\n"));
            output.push_str(&format!("    \"start_line\": {},\n", span.start_line));
            output.push_str(&format!("    \"end_line\": {},\n", span.end_line));
            output.push_str(&format!("    \"start_column\": {},\n", span.start_column));
            output.push_str(&format!("    \"end_column\": {},\n", span.end_column));
            output.push_str(&format!("    \"source\": \"{}\"\n", span.source_snippet));
            output.push_str(&format!("  }},\n"));
        }
        
        if !diagnostic.suggestions.is_empty() {
            output.push_str("  \"suggestions\": [\n");
            for (i, suggestion) in diagnostic.suggestions.iter().enumerate() {
                output.push_str(&format!("    \"{}\"{}", suggestion, if i < diagnostic.suggestions.len() - 1 { "," } else { "" }));
                output.push('\n');
            }
            output.push_str("  ],\n");
        }
        
        output.push_str(&format!("  \"is_ice\": {}\n", diagnostic.is_ice));
        output.push_str("}");
        
        output
    }
    
    /// Format an ICE as JSON
    pub fn format_ice(ice: &Ice) -> String {
        let mut output = String::new();
        
        output.push_str("{\n");
        output.push_str(&format!("  \"code\": \"{}\",\n", ice.code_str()));
        output.push_str(&format!("  \"stage\": \"{}\",\n", ice.stage_name()));
        output.push_str(&format!("  \"reason\": \"{}\",\n", ice.reason));
        output.push_str(&format!("  \"compiler_version\": \"{}\",\n", ice.compiler_version));
        output.push_str(&format!("  \"pipeline\": \"{}\",\n", ice.pipeline_name()));
        
        if let Some(file) = &ice.source_file {
            output.push_str(&format!("  \"file\": \"{}\",\n", file.display()));
        }
        
        if let Some(span) = &ice.span {
            output.push_str(&format!("  \"line\": {},\n", span.start_line));
            output.push_str(&format!("  \"source\": \"{}\",\n", span.source_snippet));
        }
        
        if let Some(suggestion) = &ice.suggestion {
            output.push_str(&format!("  \"suggestion\": \"{}\",\n", suggestion));
        }
        
        if let Some(url) = &ice.bug_report_url {
            output.push_str(&format!("  \"bug_report_url\": \"{}\"\n", url));
        } else {
            output.push_str("  \"bug_report_url\": null\n");
        }
        
        output.push_str("}");
        
        output
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::diagnostics::error_builder::{DiagnosticBuilder, IceBuilder};
    use crate::diagnostics::codes::IceCode;
    use crate::diagnostics::ice::CompilerStage;

    #[test]
    fn test_formatter_basic() {
        let diag = DiagnosticBuilder::error("Test error")
            .code("E0001")
            .build();
        
        let formatter = DiagnosticFormatter::new();
        let output = formatter.format(&diag);
        
        assert!(output.contains("error"));
        assert!(output.contains("E0001"));
        assert!(output.contains("Test error"));
    }

    #[test]
    fn test_formatter_without_colors() {
        let diag = DiagnosticBuilder::error("Test error").build();
        
        let formatter = DiagnosticFormatter::new().without_colors();
        let output = formatter.format(&diag);
        
        // Should not contain ANSI escape codes
        assert!(!output.contains("\x1b"));
    }

    #[test]
    fn test_ice_formatter() {
        let ice = IceBuilder::new(IceCode::UnexpectedTypeId, CompilerStage::SemanticAnalysis, "Test ICE")
            .build();
        
        let formatter = DiagnosticFormatter::new();
        let output = formatter.format_ice(&ice);
        
        assert!(output.contains("Internal Compiler Error"));
        assert!(output.contains("ICE0200"));
        assert!(output.contains("Semantic Analysis"));
    }

    #[test]
    fn test_json_formatter() {
        let diag = DiagnosticBuilder::error("Test error")
            .code("E0001")
            .build();
        
        let output = JsonFormatter::format(&diag);
        
        assert!(output.contains("\"level\""));
        assert!(output.contains("\"message\""));
        assert!(output.contains("E0001"));
    }

    #[test]
    fn test_json_ice_formatter() {
        let ice = IceBuilder::new(IceCode::UnexpectedTypeId, CompilerStage::SemanticAnalysis, "Test ICE")
            .build();
        
        let output = JsonFormatter::format_ice(&ice);
        
        assert!(output.contains("\"code\""));
        assert!(output.contains("ICE0200"));
        assert!(output.contains("\"stage\""));
    }
}

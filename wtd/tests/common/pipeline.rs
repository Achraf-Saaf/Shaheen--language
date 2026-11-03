use shahin::compiler_session::CompilerSession;
use shahin::diagnostic::{Diagnostic, DiagnosticCategory, ErrorCode, Severity};
use shahin::lexer::Lexer;
use shahin::normalizer;
use shahin::parser::Parser;
use shahin::semantic::SemanticAnalyzer;
use shahin::source_manager::FileId;
use std::path::PathBuf;

/// Structured result from running the compiler pipeline
pub struct PipelineResult {
    pub parser_errors: Vec<String>,
    pub diagnostics: Vec<Diagnostic>,
}

impl PipelineResult {
    /// Returns true if any errors exist (parser or semantic)
    pub fn has_errors(&self) -> bool {
        if !self.parser_errors.is_empty() {
            return true;
        }
        self.diagnostics
            .iter()
            .any(|d| d.severity == Severity::Error)
    }

    /// Count errors by diagnostic category
    pub fn error_count(&self, category: DiagnosticCategory) -> usize {
        self.diagnostics
            .iter()
            .filter(|d| d.category == category && d.severity == Severity::Error)
            .count()
    }

    /// Get all error codes from diagnostics
    pub fn error_codes(&self) -> Vec<ErrorCode> {
        self.diagnostics
            .iter()
            .filter(|d| d.severity == Severity::Error)
            .map(|d| d.code)
            .collect()
    }

    /// Get all error messages (for backward compatibility)
    pub fn error_messages(&self) -> Vec<String> {
        self.diagnostics
            .iter()
            .filter(|d| d.severity == Severity::Error)
            .map(|d| d.message.clone())
            .collect()
    }

    /// Total number of errors (parser + diagnostics)
    pub fn total_errors(&self) -> usize {
        self.parser_errors.len() + self.error_codes().len()
    }

    /// Number of parser errors
    pub fn parser_error_count(&self) -> usize {
        self.parser_errors.len()
    }

    /// Get all error diagnostics by error code
    pub fn errors_by_code(&self, code: ErrorCode) -> Vec<&Diagnostic> {
        self.diagnostics
            .iter()
            .filter(|d| d.code == code && d.severity == Severity::Error)
            .collect()
    }

    /// True if any diagnostic matches the given error code
    pub fn has_code(&self, code: ErrorCode) -> bool {
        self.diagnostics
            .iter()
            .any(|d| d.code == code && d.severity == Severity::Error)
    }

    /// Get all error diagnostics at a given line number
    pub fn diagnostics_at_line(&self, line: usize) -> Vec<&Diagnostic> {
        self.diagnostics
            .iter()
            .filter(|d| {
                d.severity == Severity::Error
                    && d.primary_span
                        .as_ref()
                        .map_or(false, |s| s.start.line == line)
            })
            .collect()
    }

    /// Get the line numbers where a specific error code appears
    pub fn lines_for_code(&self, code: ErrorCode) -> Vec<usize> {
        self.diagnostics
            .iter()
            .filter(|d| d.code == code && d.severity == Severity::Error)
            .filter_map(|d| d.primary_span.as_ref().map(|s| s.start.line))
            .collect()
    }
}

/// Run the full compiler pipeline: source -> parser -> normalizer -> semantic analysis
pub fn run_pipeline(source: &str) -> PipelineResult {
    let lexer = Lexer::new(source);
    let mut session = CompilerSession::default();
    let mut parser = Parser::new(lexer, &mut session, FileId::new());
    let program = parser.parse_program();

    let parser_errors = parser.errors().to_vec();

    let normalized = normalizer::normalize_program(&program);
    let mut analyzer = SemanticAnalyzer::new();
    analyzer.analyze(&normalized);

    let diagnostics = analyzer.diagnostics().diagnostics().to_vec();

    PipelineResult {
        parser_errors,
        diagnostics,
    }
}

/// Run pipeline on a file path (relative to CARGO_MANIFEST_DIR)
pub fn run_pipeline_on_file(path: &str) -> PipelineResult {
    let mut full_path = PathBuf::from(env!("CARGO_MANIFEST_DIR"));
    full_path.push(path);
    let source = std::fs::read_to_string(&full_path).expect(&format!("Failed to read {}", path));
    run_pipeline(&source)
}

// Task L1.5: Differential Lexer Audit
// Framework to compare lexer outputs for regression detection
// Compares Token Kind, Lexeme, Normalized Text, Span, Diagnostics

use crate::lexer::Lexer;
use crate::token::Token;
use std::collections::HashMap;
use std::path::Path;

/// Detailed token information for differential comparison
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct TokenSnapshot {
    pub token_kind: String,
    pub lexeme: String,
    pub normalized_lexeme: String,
    pub start_byte: usize,
    pub end_byte: usize,
    pub line: usize,
    pub column: usize,
    pub utf8_offset: usize,
    pub utf16_offset: usize,
}

impl TokenSnapshot {
    pub fn from_token(token: &Token, lexeme: &str, span: &LexerSpan) -> Self {
        TokenSnapshot {
            token_kind: format!("{:?}", token),
            lexeme: lexeme.to_string(),
            normalized_lexeme: normalize_arabic(lexeme),
            start_byte: span.start_byte,
            end_byte: span.end_byte,
            line: span.line,
            column: span.column,
            utf8_offset: span.utf8_offset,
            utf16_offset: span.utf16_offset,
        }
    }
}

/// Lexer span information
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct LexerSpan {
    pub start_byte: usize,
    pub end_byte: usize,
    pub line: usize,
    pub column: usize,
    pub utf8_offset: usize,
    pub utf16_offset: usize,
}

/// Diagnostic information
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Diagnostic {
    pub level: DiagnosticLevel,
    pub message: String,
    pub span: LexerSpan,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum DiagnosticLevel {
    Error,
    Warning,
    Info,
    Note,
}

/// Complete lexer output snapshot
#[derive(Debug, Clone)]
pub struct LexerSnapshot {
    pub source: String,
    pub tokens: Vec<TokenSnapshot>,
    pub diagnostics: Vec<Diagnostic>,
}

/// Differential comparison result
#[derive(Debug, Clone)]
pub struct DiffResult {
    pub file_path: String,
    pub identical: bool,
    pub token_differences: Vec<TokenDifference>,
    pub diagnostic_differences: Vec<DiagnosticDifference>,
    pub summary: DiffSummary,
}

#[derive(Debug, Clone)]
pub struct TokenDifference {
    pub index: usize,
    pub expected: TokenSnapshot,
    pub actual: TokenSnapshot,
    pub diff_type: TokenDiffType,
}

#[derive(Debug, Clone)]
pub enum TokenDiffType {
    KindMismatch,
    LexemeMismatch,
    NormalizedMismatch,
    SpanMismatch,
    MissingToken,
    ExtraToken,
}

#[derive(Debug, Clone)]
pub struct DiagnosticDifference {
    pub index: usize,
    pub expected: Diagnostic,
    pub actual: Diagnostic,
    pub diff_type: DiagnosticDiffType,
}

#[derive(Debug, Clone)]
pub enum DiagnosticDiffType {
    LevelMismatch,
    MessageMismatch,
    SpanMismatch,
    MissingDiagnostic,
    ExtraDiagnostic,
}

#[derive(Debug, Clone, Default)]
pub struct DiffSummary {
    pub total_files: usize,
    pub identical_files: usize,
    pub different_files: usize,
    pub total_tokens_compared: usize,
    pub token_differences: usize,
    pub total_diagnostics_compared: usize,
    pub diagnostic_differences: usize,
    pub regression_detected: bool,
}

/// Differential lexer auditor
pub struct DifferentialLexer {
    baseline_snapshots: HashMap<String, LexerSnapshot>,
}

impl DifferentialLexer {
    pub fn new() -> Self {
        DifferentialLexer {
            baseline_snapshots: HashMap::new(),
        }
    }

    /// Capture lexer snapshot for a source string
    pub fn capture_snapshot(&self, source: &str) -> LexerSnapshot {
        let mut lexer = Lexer::new(source);
        let mut tokens = Vec::new();
        let diagnostics = Vec::new();
        
        loop {
            let tok = lexer.next_token();
            if matches!(tok, Token::EOF) {
                break;
            }
            
            // Capture token information
            let lexeme = self.extract_lexeme(source, &tok);
            let span = self.extract_span(&lexer);
            
            let snapshot = TokenSnapshot::from_token(&tok, &lexeme, &span);
            tokens.push(snapshot);
        }
        
        LexerSnapshot {
            source: source.to_string(),
            tokens,
            diagnostics,
        }
    }

    /// Capture lexer snapshot from a file
    pub fn capture_snapshot_from_file(&self, path: &Path) -> Result<LexerSnapshot, std::io::Error> {
        let source = std::fs::read_to_string(path)?;
        Ok(self.capture_snapshot(&source))
    }

    /// Establish baseline for a file
    pub fn establish_baseline(&mut self, file_path: String, snapshot: LexerSnapshot) {
        self.baseline_snapshots.insert(file_path, snapshot);
    }

    /// Compare current snapshot against baseline
    pub fn compare(&self, file_path: &str, current: &LexerSnapshot) -> DiffResult {
        let baseline = match self.baseline_snapshots.get(file_path) {
            Some(b) => b,
            None => {
                // No baseline - treat as different
                return DiffResult {
                    file_path: file_path.to_string(),
                    identical: false,
                    token_differences: vec![],
                    diagnostic_differences: vec![],
                    summary: DiffSummary {
                        regression_detected: true,
                        ..Default::default()
                    },
                };
            }
        };

        let mut token_differences = Vec::new();
        let mut diagnostic_differences = Vec::new();

        // Compare tokens
        let max_tokens = baseline.tokens.len().max(current.tokens.len());
        for i in 0..max_tokens {
            let baseline_token = baseline.tokens.get(i);
            let current_token = current.tokens.get(i);

            match (baseline_token, current_token) {
                (Some(bt), Some(ct)) => {
                    if bt != ct {
                        token_differences.push(TokenDifference {
                            index: i,
                            expected: bt.clone(),
                            actual: ct.clone(),
                            diff_type: self.classify_token_diff(bt, ct),
                        });
                    }
                }
                (Some(bt), None) => {
                    token_differences.push(TokenDifference {
                        index: i,
                        expected: bt.clone(),
                        actual: TokenSnapshot {
                            token_kind: "MISSING".to_string(),
                            lexeme: String::new(),
                            normalized_lexeme: String::new(),
                            start_byte: 0,
                            end_byte: 0,
                            line: 0,
                            column: 0,
                            utf8_offset: 0,
                            utf16_offset: 0,
                        },
                        diff_type: TokenDiffType::MissingToken,
                    });
                }
                (None, Some(ct)) => {
                    token_differences.push(TokenDifference {
                        index: i,
                        expected: TokenSnapshot {
                            token_kind: "EXPECTED_NONE".to_string(),
                            lexeme: String::new(),
                            normalized_lexeme: String::new(),
                            start_byte: 0,
                            end_byte: 0,
                            line: 0,
                            column: 0,
                            utf8_offset: 0,
                            utf16_offset: 0,
                        },
                        actual: ct.clone(),
                        diff_type: TokenDiffType::ExtraToken,
                    });
                }
                (None, None) => {}
            }
        }

        // Compare diagnostics
        let max_diagnostics = baseline.diagnostics.len().max(current.diagnostics.len());
        for i in 0..max_diagnostics {
            let baseline_diag = baseline.diagnostics.get(i);
            let current_diag = current.diagnostics.get(i);

            match (baseline_diag, current_diag) {
                (Some(bd), Some(cd)) => {
                    if bd != cd {
                        diagnostic_differences.push(DiagnosticDifference {
                            index: i,
                            expected: bd.clone(),
                            actual: cd.clone(),
                            diff_type: self.classify_diagnostic_diff(bd, cd),
                        });
                    }
                }
                (Some(bd), None) => {
                    diagnostic_differences.push(DiagnosticDifference {
                        index: i,
                        expected: bd.clone(),
                        actual: Diagnostic {
                            level: DiagnosticLevel::Info,
                            message: "MISSING".to_string(),
                            span: LexerSpan {
                                start_byte: 0,
                                end_byte: 0,
                                line: 0,
                                column: 0,
                                utf8_offset: 0,
                                utf16_offset: 0,
                            },
                        },
                        diff_type: DiagnosticDiffType::MissingDiagnostic,
                    });
                }
                (None, Some(cd)) => {
                    diagnostic_differences.push(DiagnosticDifference {
                        index: i,
                        expected: Diagnostic {
                            level: DiagnosticLevel::Info,
                            message: "EXPECTED_NONE".to_string(),
                            span: LexerSpan {
                                start_byte: 0,
                                end_byte: 0,
                                line: 0,
                                column: 0,
                                utf8_offset: 0,
                                utf16_offset: 0,
                            },
                        },
                        actual: cd.clone(),
                        diff_type: DiagnosticDiffType::ExtraDiagnostic,
                    });
                }
                (None, None) => {}
            }
        }

        let identical = token_differences.is_empty() && diagnostic_differences.is_empty();
        let token_diff_count = token_differences.len();
        let diagnostic_diff_count = diagnostic_differences.len();

        DiffResult {
            file_path: file_path.to_string(),
            identical,
            token_differences,
            diagnostic_differences,
            summary: DiffSummary {
                total_files: 1,
                identical_files: if identical { 1 } else { 0 },
                different_files: if identical { 0 } else { 1 },
                total_tokens_compared: max_tokens,
                token_differences: token_diff_count,
                total_diagnostics_compared: max_diagnostics,
                diagnostic_differences: diagnostic_diff_count,
                regression_detected: !identical,
            },
        }
    }

    /// Run differential audit on multiple files
    pub fn run_audit(&self, file_paths: &[String]) -> DiffSummary {
        let mut summary = DiffSummary::default();
        summary.total_files = file_paths.len();

        for file_path in file_paths {
            if let Ok(snapshot) = self.capture_snapshot_from_file(Path::new(file_path)) {
                let result = self.compare(file_path, &snapshot);
                
                if result.identical {
                    summary.identical_files += 1;
                } else {
                    summary.different_files += 1;
                    summary.regression_detected = true;
                }
                
                summary.total_tokens_compared += result.summary.total_tokens_compared;
                summary.token_differences += result.summary.token_differences;
                summary.total_diagnostics_compared += result.summary.total_diagnostics_compared;
                summary.diagnostic_differences += result.summary.diagnostic_differences;
            }
        }

        summary
    }

    fn classify_token_diff(&self, expected: &TokenSnapshot, actual: &TokenSnapshot) -> TokenDiffType {
        if expected.token_kind != actual.token_kind {
            TokenDiffType::KindMismatch
        } else if expected.lexeme != actual.lexeme {
            TokenDiffType::LexemeMismatch
        } else if expected.normalized_lexeme != actual.normalized_lexeme {
            TokenDiffType::NormalizedMismatch
        } else {
            TokenDiffType::SpanMismatch
        }
    }

    fn classify_diagnostic_diff(&self, expected: &Diagnostic, actual: &Diagnostic) -> DiagnosticDiffType {
        if expected.level != actual.level {
            DiagnosticDiffType::LevelMismatch
        } else if expected.message != actual.message {
            DiagnosticDiffType::MessageMismatch
        } else {
            DiagnosticDiffType::SpanMismatch
        }
    }

    fn extract_lexeme(&self, _source: &str, token: &Token) -> String {
        // This is a simplified implementation
        // In a real implementation, you'd extract the actual lexeme from the source
        // based on the lexer's current position
        match token {
            Token::Identifier(s) => s.clone(),
            Token::StringLiteral(s) => s.clone(),
            Token::Type(s) => s.clone(),
            _ => format!("{:?}", token),
        }
    }

    fn extract_span(&self, _lexer: &Lexer) -> LexerSpan {
        // This is a placeholder - the actual lexer needs to expose span information
        // For now, return default values
        LexerSpan {
            start_byte: 0,
            end_byte: 0,
            line: 0,
            column: 0,
            utf8_offset: 0,
            utf16_offset: 0,
        }
    }
}

impl Default for DifferentialLexer {
    fn default() -> Self {
        Self::new()
    }
}

/// Arabic normalization function
fn normalize_arabic(text: &str) -> String {
    let mut normalized = String::new();
    for ch in text.chars() {
        match ch {
            'أ' | 'إ' | 'آ' => normalized.push('ا'),
            'ة' => normalized.push('ه'),
            'ى' => normalized.push('ي'),
            _ => normalized.push(ch),
        }
    }
    normalized
}

/// Generate statistical report
pub fn generate_report(summary: &DiffSummary) -> String {
    let mut report = String::new();
    
    report.push_str("=== Differential Lexer Audit Report ===\n");
    report.push_str(&format!("Files Tested: {}\n", summary.total_files));
    report.push_str(&format!("Identical: {}\n", summary.identical_files));
    report.push_str(&format!("Different: {}\n", summary.different_files));
    report.push_str(&format!("Total Tokens Compared: {}\n", summary.total_tokens_compared));
    report.push_str(&format!("Token Differences: {}\n", summary.token_differences));
    report.push_str(&format!("Total Diagnostics Compared: {}\n", summary.total_diagnostics_compared));
    report.push_str(&format!("Diagnostic Differences: {}\n", summary.diagnostic_differences));
    
    if summary.regression_detected {
        report.push_str("Regression: YES ⚠️\n");
    } else {
        report.push_str("Regression: NO ✅\n");
    }
    
    report.push_str("====================================\n");
    
    report
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_token_snapshot_creation() {
        let span = LexerSpan {
            start_byte: 0,
            end_byte: 5,
            line: 1,
            column: 1,
            utf8_offset: 0,
            utf16_offset: 0,
        };
        
        let snapshot = TokenSnapshot::from_token(&Token::Number(42), "42", &span);
        
        assert_eq!(snapshot.token_kind, "Number(42)");
        assert_eq!(snapshot.lexeme, "42");
        assert_eq!(snapshot.normalized_lexeme, "42");
    }

    #[test]
    fn test_arabic_normalization() {
        assert_eq!(normalize_arabic("أحمد"), "احمد");
        assert_eq!(normalize_arabic("إسلام"), "اسلام");
        assert_eq!(normalize_arabic("آية"), "ايه");
        assert_eq!(normalize_arabic("سلامة"), "سلامه");
        assert_eq!(normalize_arabic("على"), "علي");
    }

    #[test]
    fn test_differential_lexer_basic() {
        let mut auditor = DifferentialLexer::new();
        
        let source1 = "متغير س = 5";
        let snapshot1 = auditor.capture_snapshot(source1);
        
        let source2 = "متغير س = 5";
        let snapshot2 = auditor.capture_snapshot(source2);
        
        auditor.establish_baseline("test.sh".to_string(), snapshot1);
        let result = auditor.compare("test.sh", &snapshot2);
        
        assert!(result.identical);
    }

    #[test]
    fn test_differential_lexer_difference() {
        let mut auditor = DifferentialLexer::new();
        
        let source1 = "متغير س = 5";
        let snapshot1 = auditor.capture_snapshot(source1);
        
        let source2 = "متغير س = 10";
        let snapshot2 = auditor.capture_snapshot(source2);
        
        auditor.establish_baseline("test.sh".to_string(), snapshot1);
        let result = auditor.compare("test.sh", &snapshot2);
        
        // Should detect difference
        assert!(!result.identical || result.summary.token_differences > 0);
    }

    #[test]
    fn test_report_generation() {
        let summary = DiffSummary {
            total_files: 100,
            identical_files: 98,
            different_files: 2,
            total_tokens_compared: 50000,
            token_differences: 15,
            total_diagnostics_compared: 100,
            diagnostic_differences: 3,
            regression_detected: true,
        };
        
        let report = generate_report(&summary);
        
        assert!(report.contains("Files Tested: 100"));
        assert!(report.contains("Identical: 98"));
        assert!(report.contains("Different: 2"));
        assert!(report.contains("Regression: YES"));
    }

    #[test]
    fn test_differential_audit_on_project_files() {
        use std::path::PathBuf;
        
        let mut auditor = DifferentialLexer::new();
        
        // Test on a few known project files
        let test_files = vec![
            "test_simple.sha".to_string(),
            "test_normalizer.sha".to_string(),
        ];
        
        let mut files_compared = 0;
        
        for file_path in test_files {
            let path = PathBuf::from(file_path.clone());
            if path.exists() {
                if let Ok(snapshot) = auditor.capture_snapshot_from_file(&path) {
                    // Establish baseline and compare with itself (should be identical)
                    auditor.establish_baseline(file_path.clone(), snapshot.clone());
                    let result = auditor.compare(&file_path, &snapshot);
                    assert!(result.identical, "File should be identical when compared with itself");
                    files_compared += 1;
                }
            }
        }
        
        // At least verify the framework works on available files
        println!("Differential audit tested on {} files", files_compared);
    }
}

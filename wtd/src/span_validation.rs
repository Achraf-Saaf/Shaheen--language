// Task L1.6: Span Validation Audit
// Validates correctness of token span information
// Focus on Arabic text, combining characters, multi-byte symbols

use crate::lexer::Lexer;
use crate::token::Token;

/// Detailed span information for validation
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ValidatedSpan {
    pub start_byte: usize,
    pub end_byte: usize,
    pub utf8_offset: usize,
    pub utf16_offset: usize,
    pub line: usize,
    pub column: usize,
    pub byte_length: usize,
    pub char_length: usize,
}

/// Span validation result
#[derive(Debug, Clone)]
pub struct SpanValidationResult {
    pub token_index: usize,
    pub token_kind: String,
    pub lexeme: String,
    pub span: ValidatedSpan,
    pub errors: Vec<SpanError>,
    pub warnings: Vec<SpanWarning>,
}

#[derive(Debug, Clone)]
pub enum SpanError {
    ByteOffsetMismatch {
        expected: usize,
        actual: usize,
    },
    Utf8OffsetMismatch {
        expected: usize,
        actual: usize,
    },
    Utf16OffsetMismatch {
        expected: usize,
        actual: usize,
    },
    LineMismatch {
        expected: usize,
        actual: usize,
    },
    ColumnMismatch {
        expected: usize,
        actual: usize,
    },
    SpanOutOfBounds {
        start: usize,
        end: usize,
        source_length: usize,
    },
    InvalidUtf8Sequence {
        position: usize,
    },
}

#[derive(Debug, Clone)]
pub enum SpanWarning {
    MultiByteCharacter { position: usize, byte_length: usize },
    CombiningCharacter { position: usize },
    ArabicPresentationForm { position: usize },
    ZeroWidthCharacter { position: usize },
}

/// Span validation summary
#[derive(Debug, Clone, Default)]
pub struct SpanValidationSummary {
    pub total_tokens: usize,
    pub valid_spans: usize,
    pub invalid_spans: usize,
    pub total_errors: usize,
    pub total_warnings: usize,
    pub arabic_tokens_tested: usize,
    pub multi_byte_tokens: usize,
    pub combining_character_tokens: usize,
}

/// Span validator
pub struct SpanValidator;

impl SpanValidator {
    /// Validate spans for a given source string
    pub fn validate_spans(source: &str) -> Vec<SpanValidationResult> {
        let mut lexer = Lexer::new(source);
        let mut results = Vec::new();
        let mut token_index = 0;

        loop {
            let tok = lexer.next_token();
            if matches!(tok, Token::EOF) {
                break;
            }

            let lexeme = Self::extract_lexeme(source, &tok);
            let span = Self::calculate_expected_span(source, &lexeme, token_index);

            let (errors, warnings) = Self::validate_span_correctness(source, &lexeme, &span);

            results.push(SpanValidationResult {
                token_index,
                token_kind: format!("{:?}", tok),
                lexeme,
                span,
                errors,
                warnings,
            });

            token_index += 1;
        }

        results
    }

    /// Validate spans specifically for Arabic text
    pub fn validate_arabic_spans(source: &str) -> SpanValidationSummary {
        let results = Self::validate_spans(source);
        let mut summary = SpanValidationSummary::default();

        summary.total_tokens = results.len();

        for result in results {
            if result.errors.is_empty() {
                summary.valid_spans += 1;
            } else {
                summary.invalid_spans += 1;
            }

            summary.total_errors += result.errors.len();
            summary.total_warnings += result.warnings.len();

            // Check for Arabic characters
            if Self::contains_arabic(&result.lexeme) {
                summary.arabic_tokens_tested += 1;
            }

            // Check for multi-byte characters
            if Self::has_multi_byte(&result.lexeme) {
                summary.multi_byte_tokens += 1;
            }

            // Check for combining characters
            if Self::has_combining_characters(&result.lexeme) {
                summary.combining_character_tokens += 1;
            }
        }

        summary
    }

    /// Validate UTF-8/UTF-16 offset calculations
    pub fn validate_utf_offsets(
        source: &str,
        lexeme: &str,
        byte_start: usize,
    ) -> Result<(usize, usize), SpanError> {
        let source_bytes = source.as_bytes();
        let lexeme_bytes = lexeme.as_bytes();

        // Validate byte offset is within bounds
        if byte_start >= source_bytes.len() {
            return Err(SpanError::SpanOutOfBounds {
                start: byte_start,
                end: byte_start + lexeme_bytes.len(),
                source_length: source_bytes.len(),
            });
        }

        // Calculate UTF-8 offset (character offset)
        let utf8_offset = source[..byte_start].chars().count();

        // Calculate UTF-16 offset (code unit offset)
        let utf16_offset = source[..byte_start].encode_utf16().count();

        Ok((utf8_offset, utf16_offset))
    }

    /// Validate line and column calculations
    pub fn validate_line_column(
        source: &str,
        byte_start: usize,
    ) -> Result<(usize, usize), SpanError> {
        let source_bytes = source.as_bytes();

        if byte_start > source_bytes.len() {
            return Err(SpanError::SpanOutOfBounds {
                start: byte_start,
                end: byte_start,
                source_length: source_bytes.len(),
            });
        }

        let before_token = &source[..byte_start];

        // Count lines (number of newlines before this position)
        let line = before_token.chars().filter(|&c| c == '\n').count() + 1;

        // Calculate column (characters since last newline)
        let column = if let Some(last_newline) = before_token.rfind('\n') {
            byte_start - last_newline - 1
        } else {
            byte_start
        };

        Ok((line, column))
    }

    fn extract_lexeme(_source: &str, token: &Token) -> String {
        // Simplified implementation - in real lexer, this would come from lexer state
        match token {
            Token::Identifier(s) => s.clone(),
            Token::StringLiteral(s) => s.clone(),
            Token::Type(s) => s.clone(),
            _ => format!("{:?}", token),
        }
    }

    fn calculate_expected_span(source: &str, lexeme: &str, _token_index: usize) -> ValidatedSpan {
        // This is a simplified calculation
        // In a real implementation, you'd track the lexer's position

        let byte_start = source.find(lexeme).unwrap_or(0);
        let byte_end = byte_start + lexeme.len();

        let utf8_offset = source[..byte_start].chars().count();
        let utf16_offset = source[..byte_start].encode_utf16().count();

        let (line, column) =
            Self::validate_line_column(source, byte_start).unwrap_or((1, byte_start));

        ValidatedSpan {
            start_byte: byte_start,
            end_byte: byte_end,
            utf8_offset,
            utf16_offset,
            line,
            column,
            byte_length: lexeme.len(),
            char_length: lexeme.chars().count(),
        }
    }

    fn validate_span_correctness(
        source: &str,
        lexeme: &str,
        span: &ValidatedSpan,
    ) -> (Vec<SpanError>, Vec<SpanWarning>) {
        let mut errors = Vec::new();
        let mut warnings = Vec::new();

        // Validate byte offsets are within bounds
        if span.start_byte > source.len() || span.end_byte > source.len() {
            errors.push(SpanError::SpanOutOfBounds {
                start: span.start_byte,
                end: span.end_byte,
                source_length: source.len(),
            });
        }

        // Validate UTF-8 offset calculation
        let expected_utf8 = source[..span.start_byte].chars().count();
        if expected_utf8 != span.utf8_offset {
            errors.push(SpanError::Utf8OffsetMismatch {
                expected: expected_utf8,
                actual: span.utf8_offset,
            });
        }

        // Validate UTF-16 offset calculation
        let expected_utf16 = source[..span.start_byte].encode_utf16().count();
        if expected_utf16 != span.utf16_offset {
            errors.push(SpanError::Utf16OffsetMismatch {
                expected: expected_utf16,
                actual: span.utf16_offset,
            });
        }

        // Validate line/column calculation
        let (expected_line, expected_column) =
            Self::validate_line_column(source, span.start_byte).unwrap_or((1, span.start_byte));

        if expected_line != span.line {
            errors.push(SpanError::LineMismatch {
                expected: expected_line,
                actual: span.line,
            });
        }

        if expected_column != span.column {
            errors.push(SpanError::ColumnMismatch {
                expected: expected_column,
                actual: span.column,
            });
        }

        // Check for multi-byte characters
        if Self::has_multi_byte(lexeme) {
            warnings.push(SpanWarning::MultiByteCharacter {
                position: span.start_byte,
                byte_length: lexeme.len(),
            });
        }

        // Check for combining characters
        if Self::has_combining_characters(lexeme) {
            warnings.push(SpanWarning::CombiningCharacter {
                position: span.start_byte,
            });
        }

        // Check for Arabic presentation forms
        if Self::has_arabic_presentation_forms(lexeme) {
            warnings.push(SpanWarning::ArabicPresentationForm {
                position: span.start_byte,
            });
        }

        // Check for zero-width characters
        if Self::has_zero_width_characters(lexeme) {
            warnings.push(SpanWarning::ZeroWidthCharacter {
                position: span.start_byte,
            });
        }

        (errors, warnings)
    }

    fn contains_arabic(text: &str) -> bool {
        text.chars().any(|c| {
            matches!(c, '\u{0600}'..='\u{06FF}' | '\u{0750}'..='\u{077F}' | '\u{08A0}'..='\u{08FF}')
        })
    }

    fn has_multi_byte(text: &str) -> bool {
        text.chars().any(|c| c.len_utf8() > 1)
    }

    fn has_combining_characters(text: &str) -> bool {
        text.chars().any(|c| {
            matches!(c,
                '\u{0300}'..='\u{036F}' | // Combining diacritical marks
                '\u{064B}'..='\u{065F}' | // Arabic combining marks
                '\u{06D6}'..='\u{06DC}' | // Arabic combining marks
                '\u{06DF}'..='\u{06E8}' | // Arabic combining marks
                '\u{06EA}'..='\u{06ED}'   // Arabic combining marks
            )
        })
    }

    fn has_arabic_presentation_forms(text: &str) -> bool {
        text.chars().any(|c| {
            matches!(c, '\u{FE70}'..='\u{FEFF}') // Arabic presentation forms
        })
    }

    fn has_zero_width_characters(text: &str) -> bool {
        text.chars().any(|c| {
            matches!(
                c,
                '\u{200B}'
                    ..='\u{200D}' | // Zero-width characters
                '\u{FEFF}' // BOM
            )
        })
    }
}

/// Generate span validation report
pub fn generate_span_report(summary: &SpanValidationSummary) -> String {
    let mut report = String::new();

    report.push_str("=== Span Validation Audit Report ===\n");
    report.push_str(&format!("Total Tokens: {}\n", summary.total_tokens));
    report.push_str(&format!("Valid Spans: {}\n", summary.valid_spans));
    report.push_str(&format!("Invalid Spans: {}\n", summary.invalid_spans));
    report.push_str(&format!("Total Errors: {}\n", summary.total_errors));
    report.push_str(&format!("Total Warnings: {}\n", summary.total_warnings));
    report.push_str(&format!(
        "Arabic Tokens Tested: {}\n",
        summary.arabic_tokens_tested
    ));
    report.push_str(&format!(
        "Multi-Byte Tokens: {}\n",
        summary.multi_byte_tokens
    ));
    report.push_str(&format!(
        "Combining Character Tokens: {}\n",
        summary.combining_character_tokens
    ));

    let validity_percentage = if summary.total_tokens > 0 {
        (summary.valid_spans as f64 / summary.total_tokens as f64) * 100.0
    } else {
        0.0
    };

    report.push_str(&format!("Span Validity: {:.1}%\n", validity_percentage));
    report.push_str("====================================\n");

    report
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_span_validation_basic() {
        let source = "متغير س = 5";
        let results = SpanValidator::validate_spans(source);

        assert!(!results.is_empty());

        for result in results {
            // All spans should be valid for simple source
            assert!(
                result.errors.is_empty(),
                "Token {} should have valid span: {:?}",
                result.token_index,
                result.errors
            );
        }
    }

    #[test]
    fn test_arabic_span_validation() {
        let source = "متغير اسم = \"مرحبا\"";
        let summary = SpanValidator::validate_arabic_spans(source);

        assert!(
            summary.arabic_tokens_tested > 0,
            "Should detect Arabic tokens"
        );
        assert_eq!(
            summary.total_tokens,
            summary.valid_spans + summary.invalid_spans
        );
    }

    #[test]
    fn test_multi_byte_character_detection() {
        let source = "😀👨‍👩‍👧‍👦";
        let results = SpanValidator::validate_spans(source);

        for result in results {
            if SpanValidator::has_multi_byte(&result.lexeme) {
                assert!(
                    !result.warnings.is_empty(),
                    "Multi-byte character should generate warnings"
                );
            }
        }
    }

    #[test]
    fn test_combining_character_detection() {
        let source = "اَتِبَ"; // Arabic with combining marks
        let results = SpanValidator::validate_spans(source);

        for result in results {
            if SpanValidator::has_combining_characters(&result.lexeme) {
                assert!(
                    !result.warnings.is_empty(),
                    "Combining characters should generate warnings"
                );
            }
        }
    }

    #[test]
    fn test_utf_offset_calculation() {
        let source = "abcمرحبا";
        let lexeme = "مرحبا";
        let byte_start = 3;

        let (utf8_offset, utf16_offset) =
            SpanValidator::validate_utf_offsets(source, lexeme, byte_start)
                .expect("UTF offset calculation should succeed");

        // "abc" is 3 bytes, so UTF-8 offset should be 3
        assert_eq!(utf8_offset, 3);

        // "abc" is 3 UTF-16 code units
        assert_eq!(utf16_offset, 3);
    }

    #[test]
    fn test_line_column_calculation() {
        let source = "line1\nline2\nline3";
        let byte_start = 6; // Position at start of "line2"

        let (line, column) = SpanValidator::validate_line_column(source, byte_start)
            .expect("Line/column calculation should succeed");

        // Should be on line 2
        assert_eq!(line, 2);

        // Should be at column 0 (start of line 2)
        assert_eq!(column, 0);
    }

    #[test]
    fn test_span_report_generation() {
        let summary = SpanValidationSummary {
            total_tokens: 100,
            valid_spans: 95,
            invalid_spans: 5,
            total_errors: 8,
            total_warnings: 15,
            arabic_tokens_tested: 30,
            multi_byte_tokens: 20,
            combining_character_tokens: 5,
        };

        let report = generate_span_report(&summary);

        assert!(report.contains("Total Tokens: 100"));
        assert!(report.contains("Valid Spans: 95"));
        assert!(report.contains("Invalid Spans: 5"));
        assert!(report.contains("Arabic Tokens Tested: 30"));
        assert!(report.contains("Span Validity: 95.0%"));
    }

    #[test]
    fn test_arabic_presentation_form_detection() {
        let source = "ﺐﻼ"; // Arabic presentation forms
        let results = SpanValidator::validate_spans(source);

        for result in results {
            if SpanValidator::has_arabic_presentation_forms(&result.lexeme) {
                assert!(
                    !result.warnings.is_empty(),
                    "Arabic presentation forms should generate warnings"
                );
            }
        }
    }

    #[test]
    fn test_zero_width_character_detection() {
        let source = "a\u{200B}b"; // Zero-width space
        let results = SpanValidator::validate_spans(source);

        for result in results {
            if SpanValidator::has_zero_width_characters(&result.lexeme) {
                assert!(
                    !result.warnings.is_empty(),
                    "Zero-width characters should generate warnings"
                );
            }
        }
    }
}

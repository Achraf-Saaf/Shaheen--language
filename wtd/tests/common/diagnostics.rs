use crate::common::PipelineResult;
use shahin::diagnostic::{ErrorCode, Severity};

// ── High-level assertions ──────────────────────────────────────────

/// Assert the pipeline produced zero errors of any kind (parser + diagnostics).
pub fn assert_no_errors(result: &PipelineResult) {
    assert!(
        result.parser_errors.is_empty(),
        "Expected no parser errors, got: {:?}",
        result.parser_errors
    );
    let diag_errors: Vec<_> = result
        .diagnostics
        .iter()
        .filter(|d| d.severity == Severity::Error)
        .collect();
    assert!(
        diag_errors.is_empty(),
        "Expected no diagnostic errors, got {}: {:?}",
        diag_errors.len(),
        diag_errors
            .iter()
            .map(|d| format!("{}: {}", d.code, d.message))
            .collect::<Vec<_>>()
    );
}

/// Assert zero diagnostic errors (parser errors are allowed).
pub fn assert_no_diagnostics(result: &PipelineResult) {
    let diag_errors: Vec<_> = result
        .diagnostics
        .iter()
        .filter(|d| d.severity == Severity::Error)
        .collect();
    assert!(
        diag_errors.is_empty(),
        "Expected no diagnostic errors, got {}: {:?}",
        diag_errors.len(),
        diag_errors
            .iter()
            .map(|d| format!("{}: {}", d.code, d.message))
            .collect::<Vec<_>>()
    );
}

/// Assert there are no ownership-style errors (E20004 / SEM_INVALID_OPERATION).
pub fn assert_no_ownership_errors(result: &PipelineResult) {
    let code = shahin::diagnostic::error_codes::SEM_INVALID_OPERATION;
    let found = result.errors_by_code(code);
    assert!(
        found.is_empty(),
        "Expected no ownership errors, got {}: {:?}",
        found.len(),
        found
            .iter()
            .map(|d| format!(
                "{}:{} {}",
                d.code,
                d.primary_span.as_ref().map_or(0, |s| s.start.line),
                d.message
            ))
            .collect::<Vec<_>>()
    );
}

/// Assert there are no type-mismatch errors (E20003 / SEM_TYPE_MISMATCH).
pub fn assert_no_type_errors(result: &PipelineResult) {
    let code = shahin::diagnostic::error_codes::SEM_TYPE_MISMATCH;
    let found = result.errors_by_code(code);
    assert!(
        found.is_empty(),
        "Expected no type errors, got {}: {:?}",
        found.len(),
        found
            .iter()
            .map(|d| format!(
                "{}:{} {}",
                d.code,
                d.primary_span.as_ref().map_or(0, |s| s.start.line),
                d.message
            ))
            .collect::<Vec<_>>()
    );
}

// ── Count-based assertions ─────────────────────────────────────────

/// Assert the exact total error count (parser + all diagnostics).
pub fn assert_error_count(result: &PipelineResult, expected_total: usize) {
    let actual = result.total_errors();
    assert_eq!(
        actual,
        expected_total,
        "Expected {} total errors, got {}. Parser errors: {:?}, diagnostic errors: {:?}",
        expected_total,
        actual,
        result.parser_errors,
        result.error_messages()
    );
}

/// Assert the exact count of (parser + diagnostic) errors for a specific ErrorCode.
pub fn assert_code_count(result: &PipelineResult, code: ErrorCode, expected: usize) {
    let actual = result.errors_by_code(code).len();
    assert_eq!(
        actual,
        expected,
        "Expected {} errors of code {:?}, got {}. All error codes: {:?}",
        expected,
        code,
        actual,
        result.error_codes()
    );
}

/// Assert the exact count of parser errors.
pub fn assert_parser_error_count(result: &PipelineResult, expected: usize) {
    assert_eq!(
        result.parser_errors.len(),
        expected,
        "Expected {} parser errors, got {}: {:?}",
        expected,
        result.parser_errors.len(),
        result.parser_errors
    );
}

// ── List-based assertions ──────────────────────────────────────────

/// Assert that diagnostic error codes match the given list *in order*.
pub fn assert_diagnostic_codes(result: &PipelineResult, expected: &[ErrorCode]) {
    let actual = result.error_codes();
    assert_eq!(
        actual.len(),
        expected.len(),
        "Expected {} error codes, got {}. Expected: {:?}, got: {:?}",
        expected.len(),
        actual.len(),
        expected,
        actual
    );
    for (i, (a, e)) in actual.iter().zip(expected.iter()).enumerate() {
        assert_eq!(
            a, e,
            "Error code mismatch at position {}: expected {:?}, got {:?}",
            i, e, a
        );
    }
}

/// Assert the diagnostic error codes match the given set (order-independent, multiset).
pub fn assert_only_diagnostics(result: &PipelineResult, expected: &[ErrorCode]) {
    let mut actual: Vec<_> = result.error_codes().iter().map(|c| c.code).collect();
    actual.sort();
    let mut expected_sorted: Vec<_> = expected.iter().map(|c| c.code).collect();
    expected_sorted.sort();
    assert_eq!(
        actual, expected_sorted,
        "Expected only diagnostics codes {:?}, got {:?}",
        expected_sorted, actual
    );
}

// ── Line-specific assertions ───────────────────────────────────────

/// Assert a specific ErrorCode appears on a specific line.
pub fn assert_error_at_line(result: &PipelineResult, code: ErrorCode, line: usize) {
    let at_line = result.diagnostics_at_line(line);
    let match_on_line: Vec<_> = at_line.iter().filter(|d| d.code == code).collect();
    assert!(
        !match_on_line.is_empty(),
        "Expected error {:?} at line {}, but none found. Errors at line {}: {:?}",
        code,
        line,
        line,
        at_line
            .iter()
            .map(|d| format!("{}: {}", d.code, d.message))
            .collect::<Vec<_>>()
    );
}

/// Assert a specific ErrorCode does NOT appear on a specific line.
pub fn assert_no_error_at_line(result: &PipelineResult, code: ErrorCode, line: usize) {
    let at_line = result.diagnostics_at_line(line);
    let match_on_line: Vec<_> = at_line.iter().filter(|d| d.code == code).collect();
    assert!(
        match_on_line.is_empty(),
        "Did not expect error {:?} at line {}, but found {}: {:?}",
        code,
        line,
        match_on_line.len(),
        match_on_line
            .iter()
            .map(|d| d.message.clone())
            .collect::<Vec<_>>()
    );
}

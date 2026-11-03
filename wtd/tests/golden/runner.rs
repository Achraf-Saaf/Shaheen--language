use crate::common::run_pipeline;
use crate::golden::expected::{ExpectedDiagnostic, ExpectedStatus};
use crate::golden::loader::load_golden_test;
use shahin::diagnostic::Severity;

pub fn run_golden_test(base_path: &str) {
    let (source, expected) = load_golden_test(base_path);
    let result = run_pipeline(&source);

    // ── Check status ─────────────────────────────────────────────────
    let has_errors = result.has_errors();
    match expected.status {
        ExpectedStatus::Ok => {
            if has_errors {
                let diag_info: Vec<_> = result
                    .diagnostics
                    .iter()
                    .filter(|d| d.severity == Severity::Error)
                    .map(|d| {
                        format!(
                            "{} (line {}): {}",
                            d.code,
                            d.primary_span.as_ref().map_or(0, |s| s.start.line),
                            d.message
                        )
                    })
                    .collect();
                panic!(
                    "Golden test '{}' expected OK, but got errors.\n\
                     Parser errors: {:?}\n\
                     Diagnostics: {:?}",
                    base_path, result.parser_errors, diag_info
                );
            }
        }
        ExpectedStatus::Error => {
            if !has_errors {
                panic!(
                    "Golden test '{}' expected errors, but pipeline succeeded.",
                    base_path
                );
            }
        }
    }

    // ── Check expected diagnostics ───────────────────────────────────
    for exp_diag in &expected.diagnostics {
        assert_expected_diagnostic(&result, base_path, exp_diag);
    }

    // ── Ensure no unexpected diagnostics if status is Ok ─────────────
    if expected.status == ExpectedStatus::Ok && !expected.diagnostics.is_empty() {
        let actual_errors: Vec<_> = result
            .diagnostics
            .iter()
            .filter(|d| d.severity == Severity::Error)
            .collect();
        let actual_count = actual_errors.len();
        let expected_count = expected.diagnostics.len();
        assert_eq!(
            actual_count,
            expected_count,
            "Golden test '{}': expected {} diagnostic(s), got {}.\n\
             Expected: {:?}\nActual: {:?}",
            base_path,
            expected_count,
            actual_count,
            expected.diagnostics,
            actual_errors
                .iter()
                .map(|d| format!("{}: {}", d.code, d.message))
                .collect::<Vec<_>>()
        );
    }
}

fn assert_expected_diagnostic(
    result: &crate::common::PipelineResult,
    base_path: &str,
    exp: &ExpectedDiagnostic,
) {
    let line = exp.line;
    let target_code = shahin::diagnostic::ErrorCode::new(exp.code.inner, exp.code.category);
    let matches: Vec<_> = result
        .diagnostics
        .iter()
        .filter(|d| d.severity == Severity::Error)
        .filter(|d| d.code == target_code)
        .filter(|d| {
            line == 0
                || d.primary_span
                    .as_ref()
                    .map_or(false, |s| s.start.line == line)
        })
        .collect();
    assert!(
        !matches.is_empty(),
        "Golden test '{}': expected diagnostic {} at line {} but none found.\n\
         All diagnostics:\n  {}",
        base_path,
        target_code,
        line,
        result
            .diagnostics
            .iter()
            .filter(|d| d.severity == Severity::Error)
            .map(|d| format!(
                "{} (line {}): {}",
                d.code,
                d.primary_span.as_ref().map_or(0, |s| s.start.line),
                d.message
            ))
            .collect::<Vec<_>>()
            .join("\n  ")
    );
}

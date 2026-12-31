mod common;

use crate::diagnostics::assert_code_count;
use crate::diagnostics::assert_no_ownership_errors;
use crate::diagnostics::assert_parser_error_count;
use crate::pipeline::run_pipeline_on_file;
use common::*;
use shahin::diagnostic::error_codes;

#[test]
#[ignore = "parser does not yet support generics syntax (<ت>)"]
fn test_complex_moves() {
    let result = run_pipeline_on_file("tests/stress_ownership/complex_moves.sha");

    // Zero parser errors, zero ownership errors
    // Pre-existing type mismatch: مصفوفة_جديدة(0) returns Array(Number) but field expects Array(Struct)
    assert_parser_error_count(&result, 0);
    assert_no_ownership_errors(&result);
    assert_code_count(&result, error_codes::SEM_TYPE_MISMATCH, 2);
}

#[test]
#[ignore = "parser does not yet support generics syntax (<ت>)"]
fn test_type_stress() {
    let result = run_pipeline_on_file("tests/integration/type_stress.sha");

    // Zero parser errors, zero ownership errors
    // All pre-existing type mismatches from generic Array<Str> vs Array<Number>
    assert_parser_error_count(&result, 0);
    assert_no_ownership_errors(&result);
    assert_code_count(&result, error_codes::SEM_TYPE_MISMATCH, 4);
}

#[test]
#[ignore = "parser has no RecursionGuard, so this causes a native stack overflow"]
fn test_huge_ast() {
    use std::path::PathBuf;
    let mut path = PathBuf::from(env!("CARGO_MANIFEST_DIR"));
    path.push("tests/parser/huge_ast.sha");

    if !path.exists() {
        println!("Skipping test_huge_ast since huge_ast.sha doesn't exist");
        return;
    }

    let source_code = std::fs::read_to_string(&path).expect("Failed to read huge_ast.sha");

    let result = run_pipeline(&source_code);

    // The recursion guard should prevent a native stack overflow and emit
    // a diagnostic instead. The test must NOT crash (STATUS_STACK_OVERFLOW).
    assert!(
        result.has_errors(),
        "Expected recursion guard to fire on deeply nested AST"
    );

    // At least one recursion diagnostic should be present
    // (the recursion guard fires at parse time, so check parser_errors too)
    let rec_in_parser: Vec<_> = result
        .parser_errors
        .iter()
        .filter(|e| e.contains("recursion") || e.contains("Recursion"))
        .collect();
    let rec_in_diag: Vec<_> = result
        .diagnostics
        .iter()
        .filter(|d| d.message.contains("recursion") || d.message.contains("Recursion"))
        .collect();
    assert!(
        !rec_in_parser.is_empty() || !rec_in_diag.is_empty(),
        "Expected at least one recursion depth diagnostic. Parser errors: {:?}, diagnostics: {:?}",
        result.parser_errors,
        result
            .diagnostics
            .iter()
            .map(|d| &d.message)
            .collect::<Vec<_>>()
    );

    println!("huge_ast.sha: RecursionGuard prevented stack overflow (depth limit exceeded)");
}

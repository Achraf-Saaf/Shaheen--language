//! Recursion stress test harness with program generator.
//! Verifies that deep recursive constructs:
//!   - Do NOT cause native stack overflow (STATUS_STACK_OVERFLOW)
//!   - Emit proper diagnostics when the RecursionGuard limit is exceeded
//!   - Recover gracefully and continue analysis
//!   - Complete successfully for depths below the guard limit
//!
//! Guard limits: parser = 200, semantic = 200.
//! Tests probe depths below, at, and above this boundary.
//!
//! Designed to run as part of `cargo test` for CI integration.

use std::panic;

/// Compile a source string through the full pipeline (lex → parse → normalize → semantic).
fn run_compiler_pipeline(source: &str) -> Result<Vec<String>, Vec<String>> {
    shahin::check(source)
}

// ──────────────────────────────────────────────
// Program generators
//
// Each generator returns BODY content (statements to place inside main()).
// The runner wraps with function header/footer + identity function definition.
// ──────────────────────────────────────────────

/// Top-level identity function used by call-stress tests.
const IDENTITY_FUNC: &str = "دالة هوية(س: عدد) -> عدد { رجع س }\n";

/// Generate just the nested parens: ( ( ( ... ( 1 + 1 ) ... ) ) )
fn gen_nested_parens(n: usize) -> String {
    if n == 0 { "1 + 1".into() } else { format!("({})", gen_nested_parens(n - 1)) }
}

/// Body: deeply nested paren expression assigned to a variable.
fn gen_deep_expression(n: usize) -> String {
    format!("متغير أ = {}", gen_nested_parens(n))
}

/// Body: deeply nested if-else chain:
///   if (1>0) {} else { if (1>0) {} else { ... } }
/// Each level adds ~2 guard entries (parse_if_expression + parse_expression for condition).
fn gen_deep_if(n: usize) -> String {
    if n == 0 { "{}".into() } else { format!("إذا (1>0) {{ }} وإلا {{ {} }}", gen_deep_if(n - 1)) }
}

/// Body: deeply nested blocks: { { { ... } } }
fn gen_nested_blocks(n: usize) -> String {
    if n == 0 { "متغير س = 0".into() } else { format!("{{ {} }}", gen_nested_blocks(n - 1)) }
}

/// Body: deeply nested calls to identity function:
///   متغير ب = هوية( هوية( ... هوية(0) ... ) )
fn gen_nested_calls(n: usize) -> String {
    let inner = if n == 0 { "0".into() } else { format!("هوية({})", gen_nested_calls_single(n - 1)) };
    format!("متغير ب = {}", inner)
}

/// Helper: just the call tree expression (no assignment).
fn gen_nested_calls_single(n: usize) -> String {
    if n == 0 { "0".into() } else { format!("هوية({})", gen_nested_calls_single(n - 1)) }
}

/// Body: mixed-stress program combining expr + if-chain + calls + block.
fn gen_mixed_body(depth: usize) -> String {
    let each = if depth < 3 { 1 } else { depth / 3 };
    let expr = gen_deep_expression(each);
    let if_chain = gen_deep_if(each);
    let calls = gen_nested_calls(each);
    format!("{}\n{}\n{}\n{}", expr, if_chain, calls, gen_nested_blocks(10))
}

/// Full program for completeness test (multiple paths simultaneously).
fn gen_completeness_body(expr_depth: usize, if_depth: usize) -> String {
    format!(
        "{}\n{}\n{}\n{}",
        gen_deep_expression(expr_depth),
        gen_deep_if(if_depth),
        gen_nested_calls(100),
        gen_nested_blocks(200),
    )
}

/// Wrap body content into a full program.
fn wrap_program(body: &str) -> String {
    format!(
        "{}دالة الرئيسيه() -> رقم {{\n{}\nرجع 0\n}}",
        IDENTITY_FUNC, body
    )
}

// ──────────────────────────────────────────────
// Test runner
// ──────────────────────────────────────────────

#[derive(Debug, Clone, Copy, PartialEq)]
enum Expectation {
    Pass,                // Should succeed (no recursion diagnostic)
    RecursionDiagnostic, // Recursion guard fires; compiler recovers
}

struct StressCase {
    name: &'static str,
    body_gen: fn(usize) -> String,
    depths: &'static [usize],
    expect: Expectation,
}

/// Run a single stress case. Panics on crash/panic.
fn run_stress_case(case: &StressCase) {
    for &depth in case.depths {
        let body = (case.body_gen)(depth);
        let program = wrap_program(&body);

        let result = panic::catch_unwind(panic::AssertUnwindSafe(|| {
            run_compiler_pipeline(&program)
        }));

        match result {
            Err(_panic_payload) => {
                panic!(
                    "PANIC at depth {} for '{}'! A panic != graceful recovery.\n\
                     Body (first 200 chars): {:.200}",
                    depth, case.name, body
                );
            }
            Ok(compiler_result) => match (case.expect, &compiler_result) {
                (Expectation::Pass, Ok(_)) => { /* all good */ }
                (Expectation::Pass, Err(errors)) => {
                    // Depth < limit: non-recursion errors OK (e.g. semantic type quirks).
                    // But recursion-related errors are NOT OK at depths below limit.
                    let rec_errors: Vec<&String> = errors.iter()
                        .filter(|e| e.contains("recursion") || e.contains("عمق التكرار"))
                        .collect();
                    assert!(
                        rec_errors.is_empty(),
                        "depth={} for '{}' expected Pass but got recursion errors: {:?}",
                        depth, case.name, rec_errors
                    );
                }
                (Expectation::RecursionDiagnostic, Ok(_)) => {
                    panic!(
                        "FAIL: depth={} for '{}' expected recursion diagnostic but got OK",
                        depth, case.name
                    );
                }
                (Expectation::RecursionDiagnostic, Err(errors)) => {
                    let rec_errors: Vec<&String> = errors.iter()
                        .filter(|e| e.contains("recursion") || e.contains("عمق التكرار"))
                        .collect();
                    assert!(
                        !rec_errors.is_empty(),
                        "depth={} for '{}' expected recursion diagnostic but got: {:?}",
                        depth, case.name, errors
                    );
                    assert!(
                        errors.len() < 2500,
                        "depth={} for '{}': too many errors ({}) — possible cascade failure",
                        depth, case.name, errors.len()
                    );
                    eprintln!(
                        "OK: depth={} for '{}' → {} diags ({} recursion), recovery OK",
                        depth, case.name, errors.len(), rec_errors.len()
                    );
                }
            },
        }
    }
}

// ──────────────────────────────────────────────
// Stress tests
//
// Guard limit = 200. Assertions check depths below/at/above that.
// ──────────────────────────────────────────────

#[test]
fn stress_deep_expression() {
    let cases = &[
        StressCase {
            name: "expr_shallow",
            body_gen: gen_deep_expression,
            depths: &[0, 1, 5, 10, 50, 100, 150],
            expect: Expectation::Pass,
        },
        StressCase {
            name: "expr_at_limit",
            body_gen: gen_deep_expression,
            depths: &[200, 250, 300],
            expect: Expectation::RecursionDiagnostic,
        },
        StressCase {
            name: "expr_over_limit",
            body_gen: gen_deep_expression,
            depths: &[500, 1000],
            expect: Expectation::RecursionDiagnostic,
        },
    ];
    for case in cases { run_stress_case(case); }
}

#[test]
fn stress_deep_if_chain() {
    // Each if-else level uses ~2 guard entries (parse_if + condition's parse_expression).
    // At guard limit 200, ~100 if levels are possible.
    let cases = &[
        StressCase {
            name: "if_shallow",
            body_gen: gen_deep_if,
            depths: &[0, 1, 5, 10, 25, 50],
            expect: Expectation::Pass,
        },
        StressCase {
            name: "if_at_limit",
            body_gen: gen_deep_if,
            depths: &[100, 120, 150],
            expect: Expectation::RecursionDiagnostic,
        },
        StressCase {
            name: "if_over_limit",
            body_gen: gen_deep_if,
            depths: &[200, 300],
            expect: Expectation::RecursionDiagnostic,
        },
    ];
    for case in cases { run_stress_case(case); }
}

#[test]
fn stress_nested_blocks() {
    // Guarded indirectly via parse_statement (each block level = one call).
    // At guard limit 200, ~200 block levels are possible.
    let cases = &[
        StressCase {
            name: "blocks_shallow",
            body_gen: gen_nested_blocks,
            depths: &[0, 1, 5, 10, 50, 100, 150],
            expect: Expectation::Pass,
        },
        StressCase {
            name: "blocks_at_limit",
            body_gen: gen_nested_blocks,
            depths: &[200, 300, 500],
            expect: Expectation::RecursionDiagnostic,
        },
    ];
    for case in cases { run_stress_case(case); }
}

#[test]
fn stress_nested_calls() {
    // Uses user-defined identity function to avoid semantic type errors.
    let cases = &[
        StressCase {
            name: "calls_shallow",
            body_gen: gen_nested_calls,
            depths: &[0, 1, 5, 10, 50, 100],
            expect: Expectation::Pass,
        },
        StressCase {
            name: "calls_deep",
            body_gen: gen_nested_calls,
            depths: &[200, 300, 500],
            expect: Expectation::RecursionDiagnostic,
        },
    ];
    for case in cases { run_stress_case(case); }
}

#[test]
fn stress_mixed_program() {
    // Each component (expr, if, call) gets `depth / 3` nesting.
    // If-chain consumes ~2 guard entries per level, so total_depth=450 means
    // each=150, which exceeds the if-guard limit (which fires at ~100 if levels).
    let cases = &[
        StressCase {
            name: "mixed_shallow",
            body_gen: gen_mixed_body,
            depths: &[3, 6, 15, 30, 90],
            expect: Expectation::Pass,
        },
        StressCase {
            name: "mixed_limit",
            body_gen: gen_mixed_body,
            depths: &[450, 750, 1050],
            expect: Expectation::RecursionDiagnostic,
        },
    ];
    for case in cases { run_stress_case(case); }
}

// ──────────────────────────────────────────────
// Recursion guard completeness test
// ──────────────────────────────────────────────

#[test]
fn test_recursion_guard_completeness() {
    // Exercise multiple guarded paths simultaneously.
    // Expr at 250 parens → ~250 guard entries (fires at 200).
    // If at 250 levels → ~500 guard entries (fires at ~100).
    let body = gen_completeness_body(250, 250);
    let program = wrap_program(&body);

    let result = panic::catch_unwind(panic::AssertUnwindSafe(|| {
        run_compiler_pipeline(&program)
    }));

    match result {
        Err(_panic_payload) => {
            panic!(
                "COMPLETENESS FAILED: a panic/stack-overflow occurred!\n\
                 This means a recursive path is NOT protected by RecursionGuard.\n\
                 Body (first 300 chars): {:.300}",
                body
            );
        }
        Ok(compiler_result) => {
            match compiler_result {
                Ok(_) => {
                    panic!(
                        "COMPLETENESS FAILED: deep recursion passed without diagnostics.\n\
                         The guard limit may be too high, or a guarded path isn't exercised.\n\
                         Depths: expr=250, if=250"
                    );
                }
                Err(errors) => {
                    let rec_errors: Vec<&String> = errors.iter()
                        .filter(|e| e.contains("recursion") || e.contains("عمق التكرار"))
                        .collect();
                    assert!(
                        !rec_errors.is_empty(),
                        "COMPLETENESS: expected recursion diagnostics but got:\n{:?}",
                        errors
                    );
                    assert!(
                        errors.len() < 2500,
                        "COMPLETENESS: too many errors ({}) — cascade failure",
                        errors.len()
                    );
                    eprintln!(
                        "✓ COMPLETENESS: {} errors ({} recursion), recovery OK. All guarded paths caught.",
                        errors.len(), rec_errors.len()
                    );
                }
            }
        }
    }
}

// ──────────────────────────────────────────────
// Edge case tests
// ──────────────────────────────────────────────

#[test]
fn stress_edge_trivial() {
    let r = run_compiler_pipeline("دالة الرئيسيه() -> رقم { رجع 0 }");
    assert!(r.is_ok(), "Trivial program should pass cleanly");
}

#[test]
fn stress_edge_simple_var() {
    let r = run_compiler_pipeline("دالة الرئيسيه() -> رقم { متغير س = 1 + 2; رجع س }");
    assert!(r.is_ok(), "Simple var program should pass cleanly");
}

//! Recursion stress test harness with program generator.
//! Verifies that deep recursive constructs:
//!   - Do NOT cause native stack overflow (STATUS_STACK_OVERFLOW)
//!   - Are handled gracefully (either succeed or produce diagnostics)
//!   - Complete without panics for all tested depths
//!
//! The parser currently has no RecursionGuard, so deep nesting either
//! succeeds or produces parser errors. The semantic analyzer has a
//! RecursionGuard(200) but most stress patterns are caught at the
//! parser level first.
//!
//! Designed to run as part of `cargo test` for CI integration.

use std::panic;

/// Compile a source string through the full pipeline (lex → parse → normalize → semantic).
fn run_compiler_pipeline(source: &str) -> Result<Vec<String>, Vec<String>> {
    shahin::check(source)
}

// ──────────────────────────────────────────────
// Program generators (ALL ITERATIVE — no Rust-side recursion)
// ──────────────────────────────────────────────

/// Top-level identity function used by call-stress tests.
const IDENTITY_FUNC: &str = "دالة هوية(س: عدد) -> عدد { رجع س }\n";

/// Generate nested parens iteratively: ( ( ( ... ( 1 + 1 ) ... ) ) )
fn gen_nested_parens(n: usize) -> String {
    let mut s = String::with_capacity(n * 2 + 5);
    for _ in 0..n {
        s.push('(');
    }
    s.push_str("1 + 1");
    for _ in 0..n {
        s.push(')');
    }
    s
}

/// Body: deeply nested paren expression assigned to a variable.
fn gen_deep_expression(n: usize) -> String {
    format!("متغير أ = {}", gen_nested_parens(n))
}

/// Body: deeply nested if-else chain (iterative generation):
///   إذا (1>0) { } وإلا { إذا (1>0) { } وإلا { ... } }
fn gen_deep_if(n: usize) -> String {
    if n == 0 {
        return "{}".to_string();
    }
    // Build from inside out
    let mut result = "{}".to_string();
    for _ in 0..n {
        result = format!("إذا (1>0) {{ }} وإلا {{ {} }}", result);
    }
    result
}

/// Body: deeply nested blocks (iterative): { { { ... } } }
fn gen_nested_blocks(n: usize) -> String {
    let mut s = String::with_capacity(n * 4 + 20);
    for _ in 0..n {
        s.push_str("{ ");
    }
    s.push_str("متغير س = 0");
    for _ in 0..n {
        s.push_str(" }");
    }
    s
}

/// Generate nested call expression iteratively:
///   هوية( هوية( ... هوية(0) ... ) )
fn gen_nested_calls_expr(n: usize) -> String {
    if n == 0 {
        return "0".to_string();
    }
    let mut s = String::with_capacity(n * 10 + 5);
    for _ in 0..n {
        s.push_str("هوية(");
    }
    s.push('0');
    for _ in 0..n {
        s.push(')');
    }
    s
}

/// Body: deeply nested calls to identity function.
fn gen_nested_calls(n: usize) -> String {
    format!("متغير ب = {}", gen_nested_calls_expr(n))
}

/// Body: mixed-stress program combining expr + if-chain + calls + block.
fn gen_mixed_body(depth: usize) -> String {
    let each = if depth < 3 { 1 } else { depth / 3 };
    let expr = gen_deep_expression(each);
    let if_chain = gen_deep_if(each);
    let calls = gen_nested_calls(each);
    format!(
        "{}\n{}\n{}\n{}",
        expr,
        if_chain,
        calls,
        gen_nested_blocks(10)
    )
}

/// Full program for completeness test (multiple paths simultaneously).
fn gen_completeness_body(expr_depth: usize, if_depth: usize) -> String {
    format!(
        "{}\n{}\n{}\n{}",
        gen_deep_expression(expr_depth),
        gen_deep_if(if_depth),
        gen_nested_calls(50),
        gen_nested_blocks(100),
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
    Pass,          // Should succeed (no errors of any kind)
    GracefulError, // Should produce errors but NOT panic/crash
    NoPanic,       // May succeed or error, but must not panic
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

        let result =
            panic::catch_unwind(panic::AssertUnwindSafe(|| run_compiler_pipeline(&program)));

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
                    panic!(
                        "depth={} for '{}' expected Pass but got errors: {:?}",
                        depth,
                        case.name,
                        &errors[..errors.len().min(5)]
                    );
                }
                (Expectation::GracefulError, Ok(_)) => {
                    panic!(
                        "FAIL: depth={} for '{}' expected error but got OK",
                        depth, case.name
                    );
                }
                (Expectation::GracefulError, Err(errors)) => {
                    assert!(
                        errors.len() < 2500,
                        "depth={} for '{}': too many errors ({}) — possible cascade failure",
                        depth,
                        case.name,
                        errors.len()
                    );
                    eprintln!(
                        "OK: depth={} for '{}' → {} errors, graceful recovery",
                        depth,
                        case.name,
                        errors.len()
                    );
                }
                (Expectation::NoPanic, Ok(_)) => {
                    eprintln!(
                        "OK: depth={} for '{}' → compiled successfully",
                        depth, case.name
                    );
                }
                (Expectation::NoPanic, Err(errors)) => {
                    assert!(
                        errors.len() < 2500,
                        "depth={} for '{}': too many errors ({}) — possible cascade failure",
                        depth,
                        case.name,
                        errors.len()
                    );
                    eprintln!(
                        "OK: depth={} for '{}' → {} errors, no panic",
                        depth,
                        case.name,
                        errors.len()
                    );
                }
            },
        }
    }
}

// ──────────────────────────────────────────────
// Stress tests
//
// The parser has no RecursionGuard, so deep programs either succeed
// or produce parser errors. We verify NO PANICS at any depth.
// ──────────────────────────────────────────────

#[test]
fn stress_deep_expression() {
    let cases = &[
        StressCase {
            name: "expr_shallow",
            body_gen: gen_deep_expression,
            depths: &[0, 1, 5, 10, 50, 100, 150],
            expect: Expectation::NoPanic,
        },
        StressCase {
            name: "expr_deep",
            body_gen: gen_deep_expression,
            depths: &[200, 250, 300, 500],
            expect: Expectation::NoPanic,
        },
    ];
    for case in cases {
        run_stress_case(case);
    }
}

#[test]
fn stress_deep_if_chain() {
    let cases = &[
        StressCase {
            name: "if_shallow",
            body_gen: gen_deep_if,
            depths: &[0, 1, 5, 10, 25, 50],
            expect: Expectation::NoPanic,
        },
        StressCase {
            name: "if_deep",
            body_gen: gen_deep_if,
            depths: &[75, 100],
            expect: Expectation::NoPanic,
        },
    ];
    for case in cases {
        run_stress_case(case);
    }
}

#[test]
fn stress_nested_blocks() {
    let cases = &[
        StressCase {
            name: "blocks_shallow",
            body_gen: gen_nested_blocks,
            depths: &[0, 1, 5, 10, 50, 100, 150],
            expect: Expectation::NoPanic,
        },
        StressCase {
            name: "blocks_deep",
            body_gen: gen_nested_blocks,
            depths: &[200, 300],
            expect: Expectation::NoPanic,
        },
    ];
    for case in cases {
        run_stress_case(case);
    }
}

#[test]
fn stress_nested_calls() {
    // NOTE: Nested calls cause deep parser recursion (each call = multiple
    // stack frames in parse_expression → parse_call). Keep depths conservative
    // to avoid native stack overflow on Windows debug builds (~1MB stack).
    let cases = &[
        StressCase {
            name: "calls_shallow",
            body_gen: gen_nested_calls,
            depths: &[0, 1, 5, 10, 50],
            expect: Expectation::NoPanic,
        },
        StressCase {
            name: "calls_moderate",
            body_gen: gen_nested_calls,
            depths: &[75, 100],
            expect: Expectation::NoPanic,
        },
    ];
    for case in cases {
        run_stress_case(case);
    }
}

#[test]
fn stress_mixed_program() {
    let cases = &[
        StressCase {
            name: "mixed_shallow",
            body_gen: gen_mixed_body,
            depths: &[3, 6, 15, 30, 90],
            expect: Expectation::NoPanic,
        },
        StressCase {
            name: "mixed_deep",
            body_gen: gen_mixed_body,
            depths: &[90, 150],
            expect: Expectation::NoPanic,
        },
    ];
    for case in cases {
        run_stress_case(case);
    }
}

// ──────────────────────────────────────────────
// Recursion guard completeness test
// ──────────────────────────────────────────────

#[test]
fn test_recursion_guard_completeness() {
    // Exercise multiple deep paths simultaneously.
    // The compiler should handle this without panicking.
    let body = gen_completeness_body(200, 75);
    let program = wrap_program(&body);

    let result = panic::catch_unwind(panic::AssertUnwindSafe(|| run_compiler_pipeline(&program)));

    match result {
        Err(_panic_payload) => {
            panic!(
                "COMPLETENESS FAILED: a panic/stack-overflow occurred!\n\
                 This means a recursive path is NOT protected.\n\
                 Body (first 300 chars): {:.300}",
                body
            );
        }
        Ok(compiler_result) => match compiler_result {
            Ok(_) => {
                eprintln!("✓ COMPLETENESS: deep program compiled OK (no guard triggered)");
            }
            Err(errors) => {
                assert!(
                    errors.len() < 2500,
                    "COMPLETENESS: too many errors ({}) — cascade failure",
                    errors.len()
                );
                eprintln!(
                    "✓ COMPLETENESS: {} errors, recovery OK. No panics.",
                    errors.len()
                );
            }
        },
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

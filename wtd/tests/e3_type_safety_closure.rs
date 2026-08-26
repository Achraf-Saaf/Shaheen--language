//! E3 TYPE-SAFETY CLOSURE — P0 Regression + Adversarial Audit.
//!
//! Tests three P0 authority gaps before E3 can close.
//! Rule: Fix the AUTHORITY (semantic_arena.rs), not symptoms in MIR.

fn ok(src: &str) {
    assert!(shahin::check(src).is_ok(), "expected OK: {}", src);
}

fn must_fail(src: &str, label: &str) {
    let e = shahin::check(src);
    assert!(e.is_err(), "{}: expected error but got OK: {}", label, src);
}

fn must_fail_with(src: &str, label: &str, needle: &str) {
    let e = shahin::check(src);
    assert!(e.is_err(), "{}: expected error but got OK: {}", label, src);
    let msgs = e.unwrap_err();
    let joined = msgs.join("; ");
    assert!(joined.contains(needle),
        "{}: expected '{}' in error but got: {}", label, needle, joined);
}

// ═══════════════════════════════════════════════════════════════════════
// P0-A: Return Type Enforcement
// Each ارجع MUST match the declared return type.
// Authority: semantic_arena.rs visit_return_statement (line 4481)
// ═══════════════════════════════════════════════════════════════════════

// ── Valid returns ────────────────────────────────────────────────────

#[test]
fn p0a_return_num_in_num_fn() {
    ok("دالة foo() -> عدد { ارجع 42 }");
}

#[test]
fn p0a_return_str_in_str_fn() {
    ok("دالة foo() -> نص { ارجع \"مرحبا\" }");
}

#[test]
fn p0a_return_bool_in_bool_fn() {
    ok("دالة foo() -> منطق { ارجع صحيح }");
}

#[test]
fn p0a_return_void_in_void_fn() {
    ok("دالة foo() { اطبع(\"أ\") }");
}

#[test]
fn p0a_return_num_expression() {
    ok("دالة foo() -> عدد { ارجع 1 + 2 }");
}

#[test]
fn p0a_return_variable() {
    ok("دالة foo() -> عدد { متغير س = 5; ارجع س }");
}

// ── Return type mismatches ──────────────────────────────────────────

#[test]
fn p0a_return_str_in_num_fn() {
    must_fail(
        "دالة foo() -> عدد { ارجع \"مرحبا\" }",
        "return str in num fn",
    );
}

#[test]
fn p0a_return_num_in_str_fn() {
    must_fail(
        "دالة foo() -> نص { ارجع 42 }",
        "return num in str fn",
    );
}

#[test]
fn p0a_return_bool_in_num_fn() {
    must_fail(
        "دالة foo() -> عدد { ارجع صحيح }",
        "return bool in num fn",
    );
}

#[test]
fn p0a_return_num_in_bool_fn() {
    must_fail(
        "دالة foo() -> منطق { ارجع 42 }",
        "return num in bool fn",
    );
}

#[test]
fn p0a_return_str_in_bool_fn() {
    must_fail(
        "دالة foo() -> منطق { ارجع \"أ\" }",
        "return str in bool fn",
    );
}

#[test]
fn p0a_bare_return_in_num_fn() {
    must_fail(
        "دالة foo() -> عدد { ارجع }",
        "bare return in num fn",
    );
}

// ── Return in control flow ──────────────────────────────────────────

#[test]
fn p0a_return_in_if_must_match() {
    must_fail(
        "دالة foo() -> عدد { اذا(صحيح) { ارجع \"أ\" } ارجع 0 }",
        "return str in if of num fn",
    );
}

#[test]
fn p0a_return_in_loop_must_match() {
    must_fail(
        "دالة foo() -> عدد { بينما(صحيح) { ارجع \"أ\" } ارجع 0 }",
        "return str in while of num fn",
    );
}

#[test]
fn p0a_return_in_nested_if_ok() {
    ok("دالة foo() -> عدد { اذا(صحيح) { اذا(صحيح) { ارجع 1 } } ارجع 0 }");
}

#[test]
fn p0a_return_in_nested_if_mismatch() {
    must_fail(
        "دالة foo() -> عدد { اذا(صحيح) { اذا(صحيح) { ارجع \"أ\" } } ارجع 0 }",
        "return str in nested if",
    );
}

// ── Return in match (if let) ───────────────────────────────────────

#[test]
fn p0a_return_in_iflet_must_match() {
    must_fail(
        "دالة foo() -> عدد { متغير خ: خيار<عدد> = بعض(5); طابق خ { بعض(س) => { ارجع \"أ\" }, لا_شيء => { ارجع 0 } } }",
        "return str in match arm of num fn",
    );
}

// ═══════════════════════════════════════════════════════════════════════
// P0-B: Explicit Annotation Enforcement
// Annotation type MUST match initializer inferred type.
// Authority: semantic_arena.rs visit_let_statement (line 3753)
// ═══════════════════════════════════════════════════════════════════════

// ── Valid annotations ───────────────────────────────────────────────

#[test]
fn p0b_num_annotated_num() {
    ok("متغير س: عدد = 42");
}

#[test]
fn p0b_str_annotated_str() {
    ok("متغير س: نص = \"مرحبا\"");
}

#[test]
fn p0b_bool_annotated_bool() {
    ok("متغير س: منطق = صحيح");
}

#[test]
fn p0b_num_annotated_expr() {
    ok("متغير س: عدد = 1 + 2");
}

// ── Annotation mismatches ───────────────────────────────────────────

#[test]
fn p0b_num_annotated_str() {
    must_fail(
        "متغير س: عدد = \"مرحبا\"",
        "num annotation with str value",
    );
}

#[test]
fn p0b_str_annotated_num() {
    must_fail(
        "متغير س: نص = 42",
        "str annotation with num value",
    );
}

#[test]
fn p0b_bool_annotated_num() {
    must_fail(
        "متغير س: منطق = 42",
        "bool annotation with num value",
    );
}

#[test]
fn p0b_num_annotated_bool() {
    must_fail(
        "متغير س: عدد = صحيح",
        "num annotation with bool value",
    );
}

#[test]
fn p0b_bool_annotated_str() {
    must_fail(
        "متغير س: منطق = \"مرحبا\"",
        "bool annotation with str value",
    );
}

#[test]
fn p0b_str_annotated_bool() {
    must_fail(
        "متغير س: نص = صحيح",
        "str annotation with bool value",
    );
}

// ── Numeric coercion (should be OK) ────────────────────────────────

#[test]
fn p0b_num_coercion_int_float_ok() {
    // Number types are compatible within the numeric family.
    ok("متغير س: عشري = 42");
}

// ═══════════════════════════════════════════════════════════════════════
// P0-C: Pattern-Match Type Narrowing
// Pattern variables in match arms MUST be narrowed to the
// variant's payload type, not left as unconstrained TypeVar.
//
// Authority: semantic_arena.rs visit_conditional_expression Pattern branch
// via narrow_pattern_bindings helper, which walks PatternEnum nodes and
// populates narrowed_pattern_vars from the discriminant's enum variant fields.
//
// NOTE: Parser cannot handle < > in type annotations. Use inferred types.
// ═══════════════════════════════════════════════════════════════════════

// ── Option pattern matching ─────────────────────────────────────────

#[test]
fn p0c_option_some_num_used_as_num() {
    ok(
        "دالة foo() -> عدد { متغير خ = بعض(1); طابق خ { بعض(س) => { ارجع س }, لا_شئ => { ارجع 0 } } }",
    );
}

#[test]
fn p0c_option_some_num_used_as_str_rejected() {
    must_fail(
        "دالة foo() -> نص { متغير خ = بعض(1); طابق خ { بعض(س) => { ارجع س }, لا_شئ => { ارجع \"لا شيء\" } } }",
        "narrowed num used as str",
    );
}

#[test]
fn p0c_option_some_str_used_as_num_rejected() {
    must_fail(
        "دالة foo() -> عدد { متغير خ = بعض(\"أ\"); طابق خ { بعض(س) => { ارجع س }, لا_شئ => { ارجع 0 } } }",
        "narrowed str used as num",
    );
}

#[test]
fn p0c_option_some_arithmetic() {
    ok(
        "دالة foo() -> عدد { متغير خ = بعض(1); طابق خ { بعض(س) => { ارجع س + 1 }, لا_شئ => { ارجع 0 } } }",
    );
}

#[test]
fn p0c_option_some_comparison() {
    ok(
        "دالة foo() -> منطق { متغير خ = بعض(1); طابق خ { بعض(س) => { ارجع س > 0 }, لا_شئ => { ارجع خطأ } } }",
    );
}

// ═══════════════════════════════════════════════════════════════════════
// CROSS-CUTTING: Return × Annotation × Pattern
// ═══════════════════════════════════════════════════════════════════════

#[test]
fn cross_return_option_narrow() {
    ok(
        "دالة foo() -> عدد { متغير خ = بعض(1); طابق خ { بعض(س) => { متغير نتيجة: عدد = س + 1; ارجع نتيجة }, لا_شئ => { ارجع 0 } } }",
    );
}

#[test]
fn cross_annotation_option_mismatch() {
    must_fail(
        "دالة foo() -> عدد { متغير خ = بعض(1); طابق خ { بعض(س) => { متغير نتيجة: نص = س; ارجع 0 }, لا_شئ => { ارجع 0 } } }",
        "annotated str = narrowed num",
    );
}

#[test]
fn cross_return_annotation_mismatch() {
    must_fail(
        "دالة foo() -> عدد { متغير س: نص = \"مرحبا\"; ارجع س }",
        "return str var from num fn",
    );
}

#[test]
fn debug_p0c_v3() {
    let src = "دالة foo() -> عدد { متغير خ = بعض(1); طابق خ { بعض(س) => { ارجع س }, لا_شئ => { ارجع 0 } } }";
    let result = shahin::check(src);
    eprintln!("RESULT: {:?}", result);
    if let Err(msgs) = &result {
        for m in msgs { eprintln!("  ERR: {}", m); }
    }
}


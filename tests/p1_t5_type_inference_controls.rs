//! P1/T5 — extended type inference scoped controls (arena-only).

use shahin::intern::{InternPool, SpanTable};
use shahin::source_manager::FileId;

fn ok(src: &str) {
    assert!(shahin::check(src).is_ok(), "expected ACCEPT: {}", src);
}
fn reject(src: &str) {
    assert!(shahin::check(src).is_err(), "expected REJECT: {}", src);
}

#[test]
fn t5_unannotated_var_infers() {
    ok("متغير x = 5; اطبع(x);");
}

#[test]
fn t5_function_return_inferred() {
    ok("دالة f() { 5 } دالة main() -> عدد { f() }");
}

#[test]
fn t5_mismatched_assignment_rejected() {
    reject("متغير x: عدد = \"نص\";");
}

#[test]
fn t5_unknown_identifier_rejected() {
    reject("اطبع(غير_موجود);");
}

#[test]
fn t5_option_inference() {
    ok("متغير x = بعض(5); اطبع(x);");
}

#[test]
fn t5_mixed_array_diagnostic_arabic() {
    let errs = shahin::check("متغير أ = [1, \"نص\"]; اطبع(أ);").unwrap_err();
    assert!(
        errs.iter().any(|e| e.contains("تم العثور")),
        "expected Arabic diagnostic, got: {:?}",
        errs
    );
}

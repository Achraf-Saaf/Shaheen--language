//! T3 — composite equality (==) controls: Option, Result, struct; same and mismatched.

use shahin::intern::{InternPool, SpanTable};
use shahin::source_manager::FileId;

fn ok(src: &str) {
    assert!(shahin::check(src).is_ok(), "expected ACCEPT: {}", src);
}
fn reject(src: &str) {
    assert!(shahin::check(src).is_err(), "expected REJECT: {}", src);
}

#[test]
fn t3_option_same_accepted() {
    ok("متغير أ: خيار<عدد> = بعض(1); اطبع(أ == أ);");
    ok("اطبع(بعض(1) == بعض(1));");
}

#[test]
fn t3_option_mismatched_rejected() {
    reject("اطبع(بعض(1) == لا_شيء);");
}

#[test]
fn t3_result_same_accepted() {
    ok("اطبع(نجاح(1) == نجاح(1));");
    ok("اطبع(فشل(1) == فشل(1));");
    ok("متغير أ: نتيجه<عدد، نص> = نجاح(1); اطبع(أ == أ);");
}

#[test]
fn t3_result_cross_constructor_rejected() {
    reject("اطبع(نجاح(1) == فشل(1));");
}

#[test]
fn t3_struct_same_accepted() {
    ok("هيكل نقطة { س: عدد، ص: عدد } دالة main() { متغير أ = نقطة { س: 1، ص: 2 }; متغير ب = نقطة { س: 1، ص: 2 }; اطبع(أ == ب); }");
}

#[test]
fn t3_struct_mismatched_rejected() {
    reject("هيكل أ { س: عدد } هيكل ب { س: عدد } دالة main() { متغير x = أ { س: 1 }; متغير y = ب { س: 1 }; اطبع(x == y); }");
}

#[test]
fn t3_fail_closed_diagnostic_present() {
    // mismatched kinds must yield a diagnostic, not silent accept
    let lexer = shahin::lexer::Lexer::new("اطبع(نجاح(1) == بعض(1));");
    let mut session = shahin::compiler_session::CompilerSession::default();
    let file_id = FileId::new();
    let mut parser = shahin::parser::Parser::new(lexer, &mut session, file_id);
    let program = parser.parse_program();
    let mut pool = InternPool::new();
    let mut spans = SpanTable::new();
    let (nodes, root) = shahin::convert::convert_program(
        &shahin::normalizer::normalize_program(&program),
        &mut pool,
        &mut spans,
    );
    let mut sema = shahin::semantic_arena::SemanticArena::new();
    sema.set_pool(pool);
    sema.analyze(&nodes, root);
    assert!(
        !sema.diagnostics.is_empty(),
        "expected a diagnostic on mismatch"
    );
}

#[test]
fn t3_nested_option_result_same_accepted() {
    // Composite equality recurses through both layers: the two annotations
    // name the same complete type, so the comparison is accepted.
    ok("متغير أ: خيار<نتيجة<عدد، نص>> = بعض(نجاح(1)); \
        متغير ب: خيار<نتيجة<عدد، نص>> = بعض(نجاح(1)); \
        اطبع(أ == ب);");
}

#[test]
fn t3_result_payload_mismatch_rejected() {
    // Same constructor and arity, different payload types: still a mismatch.
    reject("متغير أ: نتيجه<عدد، نص> = نجاح(1); \
            متغير ب: نتيجه<عدد، عدد> = نجاح(1); \
            اطبع(أ == ب);");
}

#[test]
fn t3_comparison_result_is_boolean_in_condition() {
    // Equality must produce a Boolean usable directly as a condition; a
    // numeric or composite result would be rejected by the `إذا` check.
    ok("إذا (بعض(1) == بعض(1)) { اطبع(1); }");
}

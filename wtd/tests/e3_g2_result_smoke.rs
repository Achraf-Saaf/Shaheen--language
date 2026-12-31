//! E3-G2 (F01) result model: assertion-based closure suite for the director's
//! contract (`docs/compiler/e3-g2-team2-contract.md`). Runs only `shahin::check`;
//! the arena is the sole decision authority (D3 — legacy does not model Result).
//!
//! Covers the G2 matrix:
//!   * positive constructors (نجاح(T) / فشل(E))
//!   * annotation closing (نتيجه<عدد، نص> = نجاح(1) / فشل("خطأ"))
//!   * wrong-payload rejection (T and E slots, both constructors)
//!   * inference path (bare `متغير ر = نجاح(1)`) + a second reference closing E
//!   * equality: same-type OK, cross-constructor and cross-Option REJECT
//!   * Result vs Option identity (بعض != نجاح even for identical payloads)
//!   * return propagation (annotated fn return) + wrong-payload returns
//!   * nested Result / Option payloads + p9b (`بعض(...)` as call argument)
//!   * zero edits to `==` operator logic (equality passes by concrete identity)

use shahin::intern::{InternPool, SpanTable};
use shahin::source_manager::FileId;

const SIGN: &str = "e3_g2_result";

fn ok(src: &str) {
    assert!(
        shahin::check(src).is_ok(),
        "[{}] expected ACCEPT but got REJECT:\n{}",
        SIGN,
        src
    );
}

fn reject(src: &str) {
    assert!(
        shahin::check(src).is_err(),
        "[{}] expected REJECT but got ACCEPT:\n{}",
        SIGN,
        src
    );
}

fn arena_diagnostics(src: &str) -> Vec<String> {
    let lexer = shahin::lexer::Lexer::new(src);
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
    sema.diagnostics.iter().map(|d| d.message.clone()).collect()
}

#[test]
fn g2_ok_payload_accept() {
    ok("متغير أ: نتيجه<عدد، نص> = نجاح(1);");
    ok("متغير أ: نتيجه<عدد، نص> = فشل(\"خطأ\");");
    ok("متغير أ: نتيجه<عدد، نص>;\nمتغير ب: نتيجه<عدد، نص> = نجاح(1);");
}

#[test]
fn g2_wrong_payload_reject() {
    reject("متغير أ: نتيجه<عدد، نص> = نجاح(\"خطأ\");");
    reject("متغير أ: نتيجه<عدد، نص> = فشل(1);");
    // numeric family (عدد/عائم) stays interchangeable like plain numbers
    ok("متغير أ: نتيجه<عدد، نص> = نجاح(1.5);");
}

#[test]
fn g2_constructor_arity() {
    reject("متغير أ: نتيجه<عدد، نص> = نجاح();");
    reject("متغير أ: نتيجه<عدد، نص> = فشل(1, 2);");
}

#[test]
fn g2_inference_open_slot() {
    ok("متغير ر = نجاح(1);");
    ok("متغير ر = فشل(\"خطأ\");");
    ok("متغير ر = نجاح(1); متغير س: نتيجه<عدد، نص> = ر;");
    // فشل(1) carries E=عدد into النتيجة<عدد،نص>'s E slot — mismatch.
    reject("متغير ر = فشل(1); متغير س: نتيجه<عدد، نص> = ر;");
}

#[test]
fn g2_equality_same_type_ok() {
    // `==` guard (semantic_arena.rs:4510) needs NO edits: identical kinds pass
    // (same binding or identical unclosed literals), cross-kind fails below.
    ok("متغير أ: نتيجه<عدد، نص> = نجاح(1); اطبع(أ == أ);");
    ok("متغير أ: نتيجه<عدد، نص> = فشل(\"خطأ\"); اطبع(أ == أ);");
    ok("اطبع(نجاح(1) == نجاح(1));");
    ok("اطبع(فشل(1) == فشل(1));");
    ok("دالة قدِّر(x: عدد) -> نتيجه<عدد، نص> { نجاح(x) } دالة main() -> عدد { متغير ر = قدِّر(1); متغير س = ر == ر; ارجع 0 }");
}

#[test]
fn g2_equality_cross_constructor_reject() {
    reject("اطبع(نجاح(1) == فشل(1));");
    reject("متغير أ: نتيجه<عدد، نص> = نجاح(1); اطبع(أ == فشل(1));");
}

#[test]
fn g2_result_option_identity_distinct() {
    reject("اطبع(نجاح(1) == بعض(1));");
    reject("اطبع(فشل(1) == لا_شئ);");
    reject("متغير أ: نتيجه<عدد، نص> = بعض(1);");
    reject("متغير أ: خيار<عدد> = نجاح(1);");
}

#[test]
fn g2_return_propagation() {
    ok("دالة ف() -> نتيجه<عدد، نص> { رجع نجاح(1) }");
    ok("دالة ف() -> نتيجه<عدد، نص> { رجع فشل(\"خطأ\") }");
    reject("دالة ف() -> نتيجه<عدد، نص> { رجع نجاح(\"خطأ\") }");
    reject("دالة ف() -> نتيجه<عدد، نص> { رجع فشل(1) }");
    reject("دالة ف() -> نتيجه<عدد، نص> { رجع 5 }");
}

#[test]
fn g2_nested_result_option() {
    ok("متغير أ: نتيجه<خيار<عدد>، نص> = نجاح(بعض(1));");
    ok("متغير أ: خيار<نتيجه<عدد، نص>> = بعض(نجاح(1));");
    ok("متغير أ: نتيجه<نتيجه<عدد، نص>، نص>;\nمتغير ب: نتيجه<عدد، نص> = نجاح(1);");
    reject("متغير أ: نتيجه<خيار<عدد>، نص> = نجاح(\"خطأ\");");
    reject("متغير أ: نتيجه<خيار<عدد>، نص> = فشل(بعض(1));");
}

#[test]
fn g2_p9b_some_as_call_argument() {
    ok("متغير أ: نتيجه<خيار<عدد>، نص> = نجاح(بعض(1));");
}

#[test]
fn g2_c15_trigger_now_green() {
    // Exact e3_c15 gate shape: `ر == ر` on a Result-returning call (identical
    // bindings). `==` is strict-structural (zero operator-logic edits).
    ok("دالة قدِّر(x: عدد) -> نتيجه<عدد، نص> { نجاح(x) } دالة main() -> عدد { متغير ر = قدِّر(1); متغير س = ر == ر; ارجع 0 }");
    ok("متغير أ: نتيجه<عدد، نص> = نجاح(1); متغير س = أ == أ;");
    let diags = arena_diagnostics("متغير أ: نتيجه<عدد، نص> = نجاح(1);");
    assert!(
        diags.is_empty(),
        "[{}] trigger must be clean, found {:?}",
        SIGN,
        diags
    );
}

#[test]
fn g2_wrong_payload_diagnostic_is_semantic() {
    let diags = arena_diagnostics("متغير أ: نتيجه<عدد، نص> = نجاح(\"خطأ\");");
    assert!(
        !diags.is_empty(),
        "[{}] expected a type-mismatch diagnostic",
        SIGN
    );
    let msg = diags.join(" ");
    assert!(
        msg.contains("تضارب") || msg.contains("مطابق"),
        "[{}] expected a mismatch diagnostic, got {:?}",
        SIGN,
        diags
    );
}

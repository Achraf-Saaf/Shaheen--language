//! E3-G4 (F02-2) alias parity: assertion suite proving the director-approved
//! alias merge in `type_name_to_kind` treats each legacy Arabic alias as its
//! canonical kind — real type checking, NOT Unknown fallback.
//!
//! Mapping under test (must match docs §9/§10):
//!   رقم→Number, عشري/عائم→Float, عدد32→Int32, عشري32→Float32,
//!   عشري64→Float64, منطقي/بوليان→Boolean, عدد64→Number.
//!
//! Closure criteria (per G4-A):
//!   * alias + correct payload → ACCEPT   (var, param, return, generic inner)
//!   * alias + wrong payload   → REJECT   (proves real kind, not Unknown)
//!   * `عشري = 42` ACCEPTS via numeric coercion, not Unknown
//!   * unknown typo (`عشرة`) stays silently ACCEPT (F02-3 B DEFERRED: Unknown
//!     compatibility itself is untouched in this commit)
//!   * existing real kinds/flattening untouched (منطق strict; بايت/حرف are
//!     real kinds; their int-coercion parity gap vs legacy is OUT of scope)

use shahin::intern::{InternPool, SpanTable};
use shahin::source_manager::FileId;

const SIGN: &str = "e3_g4_f02_alias";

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
fn g4_var_alias_correct_payload_accept() {
    ok("متغير س: رقم = 42;");
    ok("متغير س: عشري = 1.5;");
    ok("متغير س: عائم = 3;");
    ok("متغير س: عدد32 = 7;");
    ok("متغير س: عدد64 = 99;");
    ok("متغير س: عشري32 = 2.5;");
    ok("متغير س: عشري64 = 4.25;");
    ok("متغير س: منطقي = صحيح;");
    ok("متغير س: بوليان = خطأ;");
}

#[test]
fn g4_var_alias_wrong_payload_reject() {
    reject("متغير س: رقم = \"abc\";");
    reject("متغير س: عشري = \"abc\";");
    reject("متغير س: عائم = \"abc\";");
    reject("متغير س: عدد32 = \"abc\";");
    reject("متغير س: عدد64 = \"abc\";");
    reject("متغير س: عشري32 = \"abc\";");
    reject("متغير س: عشري64 = \"abc\";");
    reject("متغير س: منطقي = 42;");
    reject("متغير س: بوليان = 1.5;");
}

#[test]
fn g4_float42_real_coercion_not_unknown() {
    // Director's key invariant: after A this must pass via numeric coercion.
    ok("متغير س: عشري = 42;");
    // The "abc" rejection _above_ proves the alias is a real Float now —
    // were it still Unknown, this would silently accept too.
    let diags = arena_diagnostics("متغير س: عشري = \"abc\";");
    assert!(
        !diags.is_empty(),
        "[{}] عشري must resolve to a real kind (REJECT with diagnostic), not Unknown",
        SIGN
    );
}

#[test]
fn g4_param_alias() {
    ok("دالة ف(س: عشري) -> عدد { رجع 1 } دالة main() -> عدد { متغير م = ف(1.5); ارجع 0 }");
    reject("دالة ف(س: عشري) -> عدد { رجع 1 } دالة main() -> عدد { ف(\"abc\"); ارجع 0 }");
    ok("دالة ف(س: منطقي) -> عدد { رجع 1 } دالة main() -> عدد { ف(صحيح); ارجع 0 }");
    reject("دالة ف(س: منطقي) -> عدد { رجع 1 } دالة main() -> عدد { ف(42); ارجع 0 }");
}

#[test]
fn g4_return_alias() {
    ok("دالة ف() -> عشري { رجع 42 } دالة main() -> عدد { متغير م = ف(); ارجع 0 }");
    reject("دالة ف() -> عشري { رجع \"abc\" } دالة main() -> عدد { ارجع 0 }");
    ok("دالة ف() -> منطقي { رجع صحيح } دالة main() -> عدد { ارجع 0 }");
    reject("دالة ف() -> منطقي { رجع 42 } دالة main() -> عدد { ارجع 0 }");
    ok("دالة ف() -> عدد64 { رجع 5 } دالة main() -> عدد { ارجع 0 }");
    reject("دالة ف() -> عدد64 { رجع \"abc\" } دالة main() -> عدد { ارجع 0 }");
}

#[test]
fn g4_generic_context_alias() {
    // Optional inner: alias inside خيار<..>.
    ok("متغير س: خيار<عشري> = بعض(1.5);");
    reject("متغير س: خيار<عشري> = بعض(\"abc\");");
    ok("متغير س: خيار<عدد64> = بعض(7);");
    reject("متغير س: خيار<عدد64> = بعض(\"abc\");");
    // Result slots: alias inside نتيجه<.., ..>.
    ok("متغير س: نتيجه<عشري، نص> = نجاح(1.5);");
    reject("متغير س: نتيجه<عشري، نص> = نجاح(\"abc\");");
    reject("متغير س: نتيجه<رقم، نص> = فشل(1);");
    // Array element: مصفوفة<..> binding of a literal initializer is a
    // PRE-EXISTING arena gap (legacy accepts, arena rejects even with
    // non-alias element names) — outside G4-A alias scope; see docs §10.
}

#[test]
fn g4_unknown_typo_still_silent() {
    // F02-3 (B) is DEFERRED by the director: Unknown compatibility is NOT
    // touched in this commit. A true typo still silently accepts (policy
    // decision pending), and no unknown-annotation diagnostic is emitted.
    ok("متغير س: عشرة = 42;");
    let diags = arena_diagnostics("متغير س: عشرة = \"abc\";");
    assert!(
        diags.is_empty(),
        "[{}] F02-3 B deferred: typo must stay silent (found {} diags)",
        SIGN,
        diags.len()
    );
}

#[test]
fn g4_real_kinds_untouched() {
    // Exact-match kinds that already existed must not regress.
    ok("متغير س: عدد = 42;");
    reject("متغير س: عدد = \"abc\";");
    ok("متغير س: عدد_عشري = 1.5;");
    reject("متغير س: عدد_عشري = \"abc\";");
    ok("متغير س: منطق = صحيح;");
    reject("متغير س: منطق = 42;");
    ok("متغير س: نص = \"abc\";");
    reject("متغير س: نص = 42;");
    ok("متغير س: فارغ;");
}

#[test]
fn g4_byte_char_real_kinds_stay() {
    // بايت/حرف are real arena kinds of their own (NOT aliases): wrong payload
    // stays rejected. NOTE: `بايت = 42` / `حرف = 42` (byte/char int coercion)
    // is a SEPARATE open parity gap vs legacy (F02-5 remainder) — NOT part of
    // G4-A alias parity, deliberately untouched here.
    reject("متغير س: بايت = \"abc\";");
    reject("متغير س: حرف = \"abc\";");
}

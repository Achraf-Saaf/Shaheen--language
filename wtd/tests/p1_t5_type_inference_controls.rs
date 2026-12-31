//! P1/T5 — extended type inference controls.
//!
//! The public check() entrypoint runs Arena analysis as authority and Legacy
//! analysis as parity. The route helper below also measures both analyzers
//! independently so parity cannot be inferred from one combined result.

use shahin::intern::{InternPool, SpanTable};
use shahin::lexer::Lexer;
use shahin::normalizer::normalize_program;
use shahin::parser::Parser;
use shahin::semantic::SemanticAnalyzer;
use shahin::semantic_arena::SemanticArena;
use shahin::source_manager::FileId;

fn ok(src: &str) {
    assert!(shahin::check(src).is_ok(), "expected ACCEPT: {}", src);
}


/// Parse once, then run the two semantic analyzers independently.
fn route_outcomes(src: &str) -> (bool, bool, Vec<String>, Vec<String>) {
    let lexer = Lexer::new(src);
    let mut session = shahin::compiler_session::CompilerSession::default();
    let mut parser = Parser::new(lexer, &mut session, FileId::new());
    let program = parser.parse_program();

    if !parser.errors().is_empty() {
        let errors = parser.errors().to_vec();
        return (false, false, errors.clone(), errors);
    }

    let normalized = normalize_program(&program);

    let mut legacy = SemanticAnalyzer::new();
    legacy.analyze(&normalized);
    let legacy_errors = legacy.errors();
    let legacy_ok = legacy_errors.is_empty();

    let mut pool = InternPool::new();
    let mut spans = SpanTable::new();
    let (arena, root) =
        shahin::convert::convert_program(&normalized, &mut pool, &mut spans);
    let mut arena_semantic = SemanticArena::new();
    arena_semantic.set_pool(pool);
    arena_semantic.analyze(&arena, root);
    let arena_errors: Vec<String> = arena_semantic
        .diagnostics
        .iter()
        .map(|diagnostic| diagnostic.message.clone())
        .collect();
    let arena_ok = arena_semantic.valid && arena_errors.is_empty();

    (arena_ok, legacy_ok, arena_errors, legacy_errors)
}
/// Return whether the matching Arena diagnostic is attached to an AST node.
fn arena_diagnostic_has_node(src: &str, phrase: &str) -> bool {
    let lexer = Lexer::new(src);
    let mut session = shahin::compiler_session::CompilerSession::default();
    let mut parser = Parser::new(lexer, &mut session, FileId::new());
    let program = parser.parse_program();
    if !parser.errors().is_empty() { return false; }
    let normalized = normalize_program(&program);
    let mut pool = InternPool::new();
    let mut spans = SpanTable::new();
    let (arena, root) = shahin::convert::convert_program(&normalized, &mut pool, &mut spans);
    let mut semantic = SemanticArena::new();
    semantic.set_pool(pool);
    semantic.analyze(&arena, root);
    semantic.diagnostics.iter().any(|d| d.message.contains(phrase) && d.node.is_some())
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
    let errors = shahin::check("متغير x: عدد = \"نص\";").unwrap_err();
    assert!(errors.iter().any(|e| e.contains("تضارب") || e.contains("لا يتطابق")),
        "expected a type mismatch diagnostic, got: {:?}", errors);
}

#[test]
fn t5_unknown_identifier_rejected() {
    let errors = shahin::check("اطبع(غير_موجود);").unwrap_err();
    assert!(errors.iter().any(|e| e.contains("غير_موجود")),
        "expected unknown identifier in diagnostic, got: {:?}", errors);
    assert!(errors.iter().any(|e| e.contains("غير معرّف") || e.contains("غير معروفة")),
        "unknown-identifier diagnostic must itself be Arabic, got: {:?}", errors);
}

#[test]
fn t5_option_inference() {
    ok("متغير x = بعض(5); اطبع(x);");
}

#[test]
fn t5_mixed_array_diagnostic_arabic() {
    let errors = shahin::check("متغير أ = [1, \"نص\"]; اطبع(أ);").unwrap_err();
    assert!(errors.iter().any(|e| e.contains("تم العثور")),
        "expected Arabic diagnostic, got: {:?}", errors);
}

#[test]
fn t5_arabic_diagnostic_points_to_offending_expression_node() {
    assert!(
        arena_diagnostic_has_node("متغير أ = [1, \"نص\"]; اطبع(أ);", "عناصر المصفوفة"),
        "the mixed-array diagnostic must carry the offending expression NodeId"
    );
}
#[test]
fn t5_generic_call_infers_type_argument() {
    ok(r#"
        دالة الهوية(س) { ارجع س }
        دالة main() { متغير ن = الهوية(42) }
    "#);
}

#[test]
fn t5_nested_expression_infers_concrete_type() {
    ok("متغير ن = 1 + 2 * 3; اطبع(ن);");
}

#[test]
fn t5_struct_field_type_is_inferred() {
    ok(r#"
        هيكل نقطة { س: عدد, ص: عدد }
        متغير ن = نقطة { س: 1, ص: 2 }
        متغير قيمة = ن.س
        اطبع(قيمة)
    "#);
}

#[test]
fn t5_generic_struct_literal_infers_from_field() {
    ok(r#"
        هيكل صندوق<T> { قيمة: T }
        دالة main() -> عدد {
            متغير ص = صندوق { قيمة: "مرحبا" };
            اطبع(ص.قيمة);
            أرجع 0
        }
    "#);
}

#[test]
fn t5_generic_struct_literal_infers_from_typed_binding() {
    ok(r#"
        هيكل صندوق<T> { قيمة: T }
        دالة main() -> عدد {
            متغير ص: صندوق<نص> = صندوق { قيمة: "مرحبا" };
            اطبع(ص.قيمة);
            أرجع 0
        }
    "#);
}

#[test]
fn t5_generic_struct_annotation_resolves_parametrized_name() {
    // Both routes must accept a parametrized struct type name as annotation.
    let (arena_ok, legacy_ok, arena_errs, legacy_errs) = route_outcomes(r#"
        هيكل صندوق<T> { قيمة: T }
        دالة main() -> عدد {
            متغير ص: صندوق<نص> = صندوق { قيمة: "مرحبا" };
            اطبع(ص.قيمة);
            أرجع 0
        }
    "#);
    assert!(arena_ok, "arena rejected: {:?}", arena_errs);
    assert!(legacy_ok, "legacy rejected: {:?}", legacy_errs);
}

#[test]
fn t5_generic_struct_nested() {
    ok(r#"
        هيكل صندوق<T> { قيمة: T }
        دالة main() -> عدد {
            متغير a = صندوق { قيمة: صندوق { قيمة: 42 } };
            أرجع 0
        }
    "#);
}

#[test]
fn t5_generic_struct_mixed_fields() {
    ok(r#"
        هيكل صندوق<T> { قيمة: T, عداد: عدد }
        دالة main() -> عدد {
            متغير a = صندوق { قيمة: "مرحبا", عداد: 1 };
            اطبع(a.قيمة);
            أرجع a.عداد
        }
    "#);
}

#[test]
fn t5_generic_struct_two_concrete_types_no_overwrite() {
    ok(r#"
        هيكل صندوق<T> { قيمة: T }
        دالة main() -> عدد {
            متغير a = صندوق { قيمة: "مرحبا" };
            متغير b = صندوق { قيمة: 42 };
            اطبع(a.قيمة);
            اطبع(b.قيمة);
            أرجع 0
        }
    "#);
}

#[test]
fn t5_generic_struct_parametrized_annotation_in_both_routes() {
    ok(r#"
        هيكل صندوق<T> { قيمة: T }
        دالة اطبع_صندوق(ص: صندوق<نص>) {
            اطبع(ص.قيمة);
        }
        دالة main() -> عدد {
            متغير ص = صندوق { قيمة: "مرحبا" };
            اطبع_صندوق(ص);
            أرجع 0
        }
    "#);
}

#[test]
fn t5_result_payload_unifies_with_annotation() {
    ok(r#"
        دالة ف() -> عدد {
            متغير أ: نتيجه<عدد، نص> = نجاح(5);
            متغير ب: نتيجه<عدد، نص> = فشل("عطل");
            ارجع 1;
        }
    "#);
}

#[test]
fn t5_generic_call_result_is_concrete_for_annotation() {
    // The inferred call result must be the concrete `عدد`, not Unknown:
    // annotating the same value as `نص` must be rejected.
    let errors = shahin::check(
        "دالة الهوية(س) { ارجع س } دالة main() { متغير ن = الهوية(42); متغير ع: نص = ن; }",
    )
    .unwrap_err();
    assert!(
        errors.iter().any(|e| e.contains("تضارب") || e.contains("لا يتطابق")),
        "expected a concrete-type mismatch for the inferred generic call, got: {:?}",
        errors
    );
}

#[test]
fn t5_generic_struct_field_is_concrete_for_annotation() {
    // The field read of a generic struct literal must carry the inferred
    // concrete `نص`, so annotating it as `عدد` must be rejected.
    let errors = shahin::check(
        r#"هيكل صندوق<T> { قيمة: T }
           دالة main() {
               متغير ص = صندوق { قيمة: "مرحبا" };
               متغير ع: عدد = ص.قيمة;
           }"#,
    )
    .unwrap_err();
    assert!(
        errors.iter().any(|e| e.contains("تضارب") || e.contains("لا يتطابق")),
        "expected a concrete-type mismatch for the generic struct field, got: {:?}",
        errors
    );
}

#[test]
fn t5_result_constructor_payload_is_concrete_for_annotation() {
    // نجاح(5) must carry `عدد` in the ok slot, so binding it to a
    // نتيجه<نص، نص> annotation must be rejected.
    let errors = shahin::check(
        "دالة main() { متغير ر = نجاح(5); متغير ع: نتيجه<نص، نص> = ر; }",
    )
    .unwrap_err();
    assert!(
        errors.iter().any(|e| e.contains("تضارب") || e.contains("لا يتطابق")),
        "expected a concrete-type mismatch for the Result payload, got: {:?}",
        errors
    );
}

#[test]
fn t5_array_element_type_is_concrete_for_annotation() {
    // [1, 2, 3] must be مصفوفة<عدد>, not مصفوفة<Unknown>, so a
    // مصفوفة<نص> annotation must be rejected.
    let errors = shahin::check(
        "دالة main() { متغير أ = [1, 2, 3]; متغير ع: مصفوفة<نص> = أ; }",
    )
    .unwrap_err();
    assert!(
        errors.iter().any(|e| e.contains("تضارب") || e.contains("لا يتطابق")),
        "expected a concrete-type mismatch for the array element, got: {:?}",
        errors
    );
}

#[test]
fn t5_arena_generic_call_result_is_concrete() {
    // Arena-only variant: the combined check() also runs Legacy, which could
    // mask an Arena inference regression. This control measures Arena alone.
    let (arena_ok, _legacy_ok, arena_errors, _legacy_errors) = route_outcomes(
        "دالة الهوية(س) { ارجع س } دالة main() { متغير ن = الهوية(42); متغير ع: نص = ن; }",
    );
    assert!(
        !arena_ok,
        "arena must reject the concrete-type mismatch, got: {:?}",
        arena_errors
    );
}

#[test]
fn t5_arena_result_constructor_payload_is_concrete() {
    let (arena_ok, _legacy_ok, arena_errors, _legacy_errors) = route_outcomes(
        "دالة main() { متغير ر = نجاح(5); متغير ع: نتيجه<نص، نص> = ر; }",
    );
    assert!(
        !arena_ok,
        "arena must reject the Result payload mismatch, got: {:?}",
        arena_errors
    );
}

#[test]
fn t5_arena_generic_struct_field_is_concrete() {
    let (arena_ok, _legacy_ok, arena_errors, _legacy_errors) = route_outcomes(
        r#"هيكل صندوق<T> { قيمة: T }
           دالة main() {
               متغير ص = صندوق { قيمة: "مرحبا" };
               متغير ع: عدد = ص.قيمة;
           }"#,
    );
    assert!(
        !arena_ok,
        "arena must reject the generic struct field mismatch, got: {:?}",
        arena_errors
    );
}

/// Thirty fixed, valid programs. Each is analyzed independently by Legacy
/// and Arena; any disagreement or rejection is a regression in this sample.
#[test]
fn t5_valid_30_program_sample_has_no_false_positives_and_routes_agree() {
    let samples: [&str; 30] = [
        "متغير س = 1;",
        "متغير س = 1 + 2;",
        "متغير س = 1 + 2 * 3;",
        "متغير س = \"شاهين\";",
        "متغير س = بعض(5);",
        "متغير س = بعض(\"أ\");",
        "متغير س = [1, 2, 3];",
        "دالة ف() { 5 }",
        "دالة ف() { ارجع 5 }",
        "دالة الهوية(س) { ارجع س } دالة main() { متغير ن = الهوية(42) }",
        "دالة الهوية(س) { ارجع س } دالة main() { متغير ن = الهوية(\"ن\") }",
        "دالة جمع(س، ص) { ارجع س + ص } دالة main() { متغير ن = جمع(1، 2) }",
        "دالة ضعف(س) { ارجع س * 2 } دالة main() { متغير ن = ضعف(4) }",
        "دالة ثابت() -> عدد { ارجع 7 }",
        "هيكل نقطة { س: عدد, ص: عدد }",
        "هيكل نقطة { س: عدد, ص: عدد } متغير ن = نقطة { س: 1, ص: 2 }",
        "هيكل نقطة { س: عدد, ص: عدد } متغير ن = نقطة { س: 1, ص: 2 } متغير س = ن.س",
        "هيكل داخلي { قيمة: عدد } هيكل خارجي { عنصر: داخلي }",
        "هيكل صندوق { قيمة: عدد } متغير ص = صندوق { قيمة: 3 } متغير ق = ص.قيمة",
        "متغير ر: نتيجه<عدد، نص> = نجاح(5);",
        "متغير ر: نتيجه<عدد، نص> = فشل(\"عطل\");",
        "متغير خ: خيار<عدد> = بعض(5);",
        "متغير ن = 10 / 2;",
        "متغير ن = 10 - 2;",
        "متغير ن = 3 * 4;",
        "متغير ب = 1 == 1;",
        "متغير ب = 1 < 2;",
        "دالة جمع(س: عدد، ص: عدد) -> عدد { ارجع س + ص }",
        "دالة f() -> عدد { متغير ن = 2 + 3; ارجع ن }",
        "دالة main() { متغير ن = بعض(9); اطبع(ن); }",
    ];

    assert_eq!(samples.len(), 30);
    for (index, source) in samples.iter().enumerate() {
        let (arena_ok, legacy_ok, arena_errors, legacy_errors) = route_outcomes(source);
        assert_eq!(
            arena_ok, legacy_ok,
            "Legacy/Arena inference disagreement at sample {}: {:?}\nArena: {:?}\nLegacy: {:?}",
            index + 1, source, arena_errors, legacy_errors
        );
        assert!(
            arena_ok && legacy_ok,
            "valid sample {} was rejected\nSource: {:?}\nArena: {:?}\nLegacy: {:?}",
            index + 1, source, arena_errors, legacy_errors
        );
    }
}

#[test]
fn t5_binary_op_diagnostic_uses_readable_type_names() {
    // The binary-operation diagnostic must use readable Arabic type names
    // instead of Debug formatting, e.g. "عدد" not "Number".
    let errors = shahin::check("متغير أ = 1 + \"نص\";").unwrap_err();
    assert!(
        errors.iter().any(|e| e.contains("عدد") && e.contains("نص")),
        "expected readable type names in diagnostic, got: {:?}",
        errors
    );
}

#[test]
fn t5_type_mismatch_diagnostic_uses_readable_type_names() {
    // The type-mismatch diagnostic must use readable Arabic type names.
    let errors = shahin::check("متغير x: عدد = \"نص\";").unwrap_err();
    assert!(
        errors.iter().any(|e| e.contains("نص")),
        "expected readable type name in diagnostic, got: {:?}",
        errors
    );
}

#[test]
fn t5_condition_boolean_diagnostic_uses_readable_type_name() {
    // The condition-boolean diagnostic must use readable Arabic type names.
    let errors = shahin::check("دالة main() { إذا (42) { ارجع 1 } }").unwrap_err();
    assert!(
        errors.iter().any(|e| e.contains("عدد") || e.contains("منطق")),
        "expected readable type name in diagnostic, got: {:?}",
        errors
    );
}

#[test]
fn t5_field_not_found_diagnostic_arabic() {
    // Accessing a non-existent field on a struct must produce an Arabic diagnostic.
    let errors = shahin::check(r#"
        هيكل نقطة { س: عدد, ص: عدد }
        دالة main() {
            متغير ن = نقطة { س: 1, ص: 2 };
            متغير ق = ن.ز;
        }
    "#).unwrap_err();
    assert!(
        errors.iter().any(|e| e.contains("غير موجود") || e.contains("الحقل")),
        "expected field-not-found diagnostic, got: {:?}",
        errors
    );
}

#[test]
fn t5_field_not_found_diagnostic_has_node() {
    // The field-not-found diagnostic must carry the offending expression NodeId.
    assert!(
        arena_diagnostic_has_node(
            r#"هيكل نقطة { س: عدد, ص: عدد } دالة main() { متغير ن = نقطة { س: 1, ص: 2 }; متغير ق = ن.ز; }"#,
            "الحقل"
        ),
        "the field-not-found diagnostic must carry the offending expression NodeId"
    );
}

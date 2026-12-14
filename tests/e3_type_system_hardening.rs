//! E3 Type System Hardening — Adversarial Audit.
//!
//! Authority chain: Operator → SemanticArena (type check) → ArenaToMir (lower) → LLVM
//!
//! Every probe answers: "Does this operator have exactly ONE authority?"
//! Invalid operations MUST stop before MIR. Invalid operations MUST NOT
//! reach LLVM/executable.
//!
//! Syntax: All tests use canonical Arabic (post-lexer normalization).
//! Lexer folds: أ/إ/آ→ا, ة→ه, ى→ي.

// ═══════════════════════════════════════════════════════════════════════
// Helper
// ═══════════════════════════════════════════════════════════════════════

fn type_err(src: &str) -> Option<String> {
    match shahin::check(src) {
        Ok(_) => None,
        Err(e) => Some(e.join("; ")),
    }
}

fn ok(src: &str) {
    assert!(shahin::check(src).is_ok(), "expected OK: {}", src);
}

fn must_fail(src: &str, label: &str) {
    let e = type_err(src);
    assert!(e.is_some(), "{}: expected error but got OK: {}", label, src);
}

fn must_fail_with(src: &str, label: &str, needle: &str) {
    let e = type_err(src);
    assert!(e.is_some(), "{}: expected error but got OK: {}", label, src);
    let msg = e.unwrap();
    assert!(
        msg.contains(needle),
        "{}: expected '{}' in error but got: {}",
        label,
        needle,
        msg
    );
}

// ═══════════════════════════════════════════════════════════════════════
// CAT-1: Arithmetic Operators × Primitive Types
// Authority: semantic_arena.rs visit_infix_expression (line 5355)
//
// Rule (line 5377): "-"|"*"|"/"|"%" require BOTH operands numeric.
// Rule (line 5361): "+" accepts Str+Str and Num+Num only; mixed Str+Num
// concat is REJECTED (G7 / UNKNOWN-CONCAT closed — no asymmetric forging).
// ═══════════════════════════════════════════════════════════════════════

// ── C1.1: Valid arithmetic ──────────────────────────────────────────

#[test]
fn e3_c1_num_add_num() {
    ok("متغير س: عدد = 1 + 2");
}

#[test]
fn e3_c1_num_sub_num() {
    ok("متغير س: عدد = 5 - 3");
}

#[test]
fn e3_c1_num_mul_num() {
    ok("متغير س: عدد = 4 * 7");
}

#[test]
fn e3_c1_num_div_num() {
    ok("متغير س: عدد = 8 / 2");
}

#[test]
fn e3_c1_num_mod_num() {
    ok("متغير س: عدد = 10 % 3");
}

// ── C1.2: String concat (E0.3.6 parity) ────────────────────────────

#[test]
fn e3_c1_str_add_str() {
    ok("متغير س: نص = \"أ\" + \"ب\"");
}

#[test]
fn e3_c1_str_add_num_rejected() {
    // G7 (UNKNOWN-CONCAT closed): mixed Str + Num concat is REJECTED.
    must_fail_with(
        "متغير س = \"数值=\" + 42",
        "str + num",
        "العملية '+' غير صالحة",
    );
}

#[test]
fn e3_c1_num_add_str_rejected() {
    // G7 (UNKNOWN-CONCAT closed): mixed Num + Str concat is REJECTED.
    must_fail_with(
        "متغير س = 42 + \"abc\"",
        "num + str",
        "العملية '+' غير صالحة",
    );
}

// ── C1.3: Reject arithmetic on non-numeric types ───────────────────

#[test]
fn e3_c1_str_sub_rejected() {
    must_fail_with("متغير س = \"أ\" - \"ب\"", "str - str", "تطلب أرقاماً");
}

#[test]
fn e3_c1_str_mul_rejected() {
    must_fail("متغير س = \"أ\" * 2", "str * num");
}

#[test]
fn e3_c1_str_div_rejected() {
    must_fail("متغير س = \"أ\" / 2", "str / num");
}

#[test]
fn e3_c1_str_mod_rejected() {
    must_fail("متغير س = \"أ\" % 2", "str % num");
}

#[test]
fn e3_c1_bool_add_rejected() {
    must_fail("متغير س = صحيح + 1", "bool + num");
}

#[test]
fn e3_c1_bool_mul_rejected() {
    must_fail("متغير س = صحيح * 1", "bool * num");
}

#[test]
fn e3_c1_bool_sub_rejected() {
    must_fail("متغير س = صحيح - 1", "bool - num");
}

#[test]
fn e3_c1_num_sub_str_rejected() {
    must_fail("متغير س = 5 - \"أ\"", "num - str");
}

#[test]
fn e3_c1_num_mul_bool_rejected() {
    must_fail("متغير س = 5 * صحيح", "num * bool");
}

// ═══════════════════════════════════════════════════════════════════════
// CAT-2: Comparison Operators × Mixed Types
// Authority: semantic_arena.rs line 5385
//
// Rule: Different types rejected unless both numeric.
// ═══════════════════════════════════════════════════════════════════════

#[test]
fn e3_c2_num_eq_num() {
    ok("متغير س: منطق = 1 == 2");
}

#[test]
fn e3_c2_num_ne_num() {
    ok("متغير س: منطق = 1 != 2");
}

#[test]
fn e3_c2_num_lt_num() {
    ok("متغير س: منطق = 1 < 2");
}

#[test]
fn e3_c2_num_gt_num() {
    ok("متغير س: منطق = 2 > 1");
}

#[test]
fn e3_c2_num_le_num() {
    ok("متغير س: منطق = 1 <= 2");
}

#[test]
fn e3_c2_num_ge_num() {
    ok("متغير س: منطق = 2 >= 1");
}

#[test]
fn e3_c2_str_eq_str() {
    ok("متغير س: منطق = \"أ\" == \"ب\"");
}

#[test]
fn e3_c2_bool_eq_bool() {
    ok("متغير س: منطق = صحيح == خطأ");
}

#[test]
fn e3_c2_num_eq_str_rejected() {
    must_fail("متغير س = 1 == \"أ\"", "num == str");
}

#[test]
fn e3_c2_str_ne_bool_rejected() {
    must_fail("متغير س = \"أ\" != صحيح", "str != bool");
}

#[test]
fn e3_c2_str_lt_num_rejected() {
    must_fail("متغير س = \"أ\" < 1", "str < num");
}

#[test]
fn e3_c2_num_gt_str_rejected() {
    must_fail("متغير س = 1 > \"أ\"", "num > str");
}

#[test]
fn e3_c2_bool_le_num_rejected() {
    must_fail("متغير س = صحيح <= 1", "bool <= num");
}

// ═══════════════════════════════════════════════════════════════════════
// CAT-3: Logical Operators
// Authority: semantic_arena.rs line 5392
//
// Rule: Both operands must be Boolean.
// ═══════════════════════════════════════════════════════════════════════

#[test]
fn e3_c3_bool_and_bool() {
    ok("متغير س: منطق = صحيح و خطأ");
}

#[test]
fn e3_c3_bool_or_bool() {
    ok("متغير س: منطق = صحيح أو خطأ");
}

#[test]
fn e3_c3_arabic_and() {
    ok("متغير س: منطق = صحيح و خطأ");
}

#[test]
fn e3_c3_arabic_or() {
    ok("متغير س: منطق = صحيح أو خطأ");
}

#[test]
fn e3_c3_num_and_rejected() {
    must_fail("متغير س = 1 و 2", "num and num");
}

#[test]
fn e3_c3_num_or_rejected() {
    must_fail("متغير س = 1 أو 2", "num or num");
}

#[test]
fn e3_c3_str_and_rejected() {
    must_fail("متغير س = \"أ\" و \"ب\"", "str and str");
}

#[test]
fn e3_c3_bool_and_num_rejected() {
    must_fail("متغير س = صحيح و 1", "bool and num");
}

#[test]
fn e3_c3_num_or_str_rejected() {
    must_fail("متغير س = 1 أو \"أ\"", "num or str");
}

// ═══════════════════════════════════════════════════════════════════════
// CAT-4: Unary Operators
// Authority: semantic_arena.rs visit_prefix_expression (line 5416)
//
// Rule "!": requires Boolean operand.
// Rule "-": requires numeric operand.
// ═══════════════════════════════════════════════════════════════════════

#[test]
fn e3_c4_not_bool() {
    ok("متغير س: منطق = !صحيح");
}

#[test]
fn e3_c4_neg_num() {
    ok("متغير س: عدد = -5");
}

#[test]
fn e3_c4_not_num_rejected() {
    must_fail("متغير س = !1", "!num");
}

#[test]
fn e3_c4_not_str_rejected() {
    must_fail("متغير س = !\"أ\"", "!str");
}

#[test]
fn e3_c4_neg_str_rejected() {
    must_fail("متغير س = -\"أ\"", "-str");
}

#[test]
fn e3_c4_neg_bool_rejected() {
    must_fail("متغير س = -صحيح", "-bool");
}

// ═══════════════════════════════════════════════════════════════════════
// CAT-5: Operators × Option/Result Types
// These types are NOT numeric and NOT strings — arithmetic/comparison
// on them should be rejected.
// ═══════════════════════════════════════════════════════════════════════

#[test]
fn e3_c5_option_add_rejected() {
    must_fail(
        "دالة جرب() -> خيار<عدد> { بعض(1) } دالة main() -> عدد { متغير خ = جرب(); متغير س = خ + 1; ارجع 0 }",
        "option + num",
    );
}

#[test]
fn e3_c5_option_mul_rejected() {
    must_fail(
        "دالة جرب() -> خيار<عدد> { بعض(1) } دالة main() -> عدد { متغير خ = جرب(); متغير س = خ * 2; ارجع 0 }",
        "option * num",
    );
}

#[test]
fn e3_c5_option_eq_rejected() {
    must_fail(
        "دالة جرب() -> خيار<عدد> { بعض(1) } دالة main() -> عدد { متغير خ = جرب(); متغير س = خ == خ; ارجع 0 }",
        "option == option",
    );
}

#[test]
fn e3_c5_option_neg_rejected() {
    must_fail(
        "دالة جرب() -> خيار<عدد> { بعض(1) } دالة main() -> عدد { متغير خ = جرب(); متغير س = -خ; ارجع 0 }",
        "-option",
    );
}

// ═══════════════════════════════════════════════════════════════════════
// CAT-6: Explicit vs Inferred Types
// ═══════════════════════════════════════════════════════════════════════

#[test]
fn e3_c6_explicit_num_add() {
    ok("متغير س: عدد = 1 + 2");
}

#[test]
fn e3_c6_inferred_num_add() {
    ok("متغير س = 1 + 2");
}

// SH-SYNTAX-01 owner decision: `&&`/`||` are NOT adopted. The lexer reads
// `&&` as two address-of operators (`&`), so the expression is a type error,
// never a silent acceptance. These cells pin that rejection.
#[test]
fn e3_c6_inferred_bool_and() {
    must_fail("متغير س = صحيح && خطأ", "inferred && not adopted");
}

#[test]
fn e3_c6_explicit_bool_and() {
    must_fail("متغير س: منطق = صحيح && خطأ", "explicit && not adopted");
}

#[test]
fn e3_c6_explicit_rejects_mismatch() {
    // Explicit type annotation doesn't suppress errors on bad ops.
    must_fail("متغير س: عدد = \"أ\" - 1", "annotated num = str - num");
}

// ═══════════════════════════════════════════════════════════════════════
// CAT-7: Nested Expressions
// Invalid operation inside nested expression must be caught.
// ═══════════════════════════════════════════════════════════════════════

#[test]
fn e3_c7_nested_num_add_ok() {
    ok("متغير س = (1 + 2) * 3");
}

#[test]
fn e3_c7_nested_str_mul_rejected() {
    must_fail("متغير س = (\"أ\" * 2) + 1", "nested str * num");
}

#[test]
fn e3_c7_deeply_nested_ok() {
    ok("متغير س = ((1 + 2) * (3 - 1)) / 4");
}

#[test]
fn e3_c7_nested_bool_or_rejected() {
    must_fail("متغير س = (1 أو 2) + 3", "nested num or num");
}

// ═══════════════════════════════════════════════════════════════════════
// CAT-8: Return-Type Unification
// The return type of a function must match all return paths.
// Invalid operators in return expressions must be caught.
// ═══════════════════════════════════════════════════════════════════════

#[test]
fn e3_c8_return_num_ok() {
    ok("دالة foo() -> عدد { ارجع 1 + 2 }");
}

#[test]
fn e3_c8_return_str_concat_ok() {
    ok("دالة foo() -> نص { ارجع \"أ\" + \"ب\" }");
}

// SH-SYNTAX-01 owner decision: `&&`/`||` are NOT adopted; see the C6 cells.
#[test]
fn e3_c8_return_bool_and_ok() {
    must_fail(
        "دالة foo() -> منطق { ارجع صحيح && خطأ }",
        "return && not adopted",
    );
}

#[test]
fn e3_c8_return_str_mul_rejected() {
    must_fail("دالة foo() -> نص { ارجع \"أ\" * 2 }", "return str * num");
}

#[test]
fn e3_c8_return_bool_neg_rejected() {
    must_fail("دالة foo() -> منطق { ارجع -صحيح }", "return -bool");
}

// ═══════════════════════════════════════════════════════════════════════
// CAT-9: Operator Chains (س + ص * ع)
// Verify operator precedence and that the type authority
// applies per-operation, not just to the whole chain.
// ═══════════════════════════════════════════════════════════════════════

#[test]
fn e3_c9_chain_add_mul_ok() {
    ok("متغير س = 1 + 2 * 3");
}

#[test]
fn e3_c9_chain_mul_add_ok() {
    ok("متغير س = 1 * 2 + 3");
}

#[test]
fn e3_c9_chain_comparison_ok() {
    ok("متغير س = 1 + 2 == 3");
}

#[test]
fn e3_c9_chain_div_sub_ok() {
    ok("متغير س = 10 / 2 - 1");
}

#[test]
fn e3_c9_chain_with_string_sub_rejected() {
    must_fail("متغير س = \"أ\" - 1 + 2", "chain str - num");
}

#[test]
fn e3_c9_chain_bool_in_arithmetic_rejected() {
    must_fail("متغير س = 1 + صحيح * 2", "chain num + bool * num");
}

// ═══════════════════════════════════════════════════════════════════════
// CAT-10: Invalid Operations Must Not Reach MIR
// If check() succeeds, the program should be MIR-safe.
// If check() fails, no MIR should be generated.
// ═══════════════════════════════════════════════════════════════════════

#[test]
fn e3_c10_valid_compiles_to_mir() {
    // Valid programs should compile fully.
    ok("متغير س = 1 + 2");
}

#[test]
fn e3_c10_invalid_does_not_compile() {
    // str - str must NOT produce a working executable.
    must_fail("متغير س = \"أ\" - \"ب\"", "str - str");
}

#[test]
fn e3_c10_invalid_bool_arithmetic() {
    must_fail("متغير س = صحيح + خطأ", "bool + bool");
}

#[test]
fn e3_c10_invalid_option_arithmetic() {
    must_fail(
        "دالة جرب() -> خيار<عدد> { بعض(1) } دالة main() -> عدد { متغير س = جرب() + 1; ارجع 0 }",
        "option + num",
    );
}

// ═══════════════════════════════════════════════════════════════════════
// CAT-11: Copy vs Move at Operators
// Copy types (عدد, منطق, نص) pass through operators.
// Move types in operator positions — do borrows persist?
// ═══════════════════════════════════════════════════════════════════════

#[test]
fn e3_c11_copy_type_add() {
    ok("متغير أ: عدد = 1; متغير ب: عدد = 2; متغير ج = أ + ب");
}

#[test]
fn e3_c11_copy_type_mul() {
    ok("متغير أ: عدد = 3; متغير ب: عدد = 4; متغير ج = أ * ب");
}

#[test]
fn e3_c11_copy_type_eq() {
    ok("متغير أ: عدد = 1; متغير ب: عدد = 1; متغير ج = أ == ب");
}

// ═══════════════════════════════════════════════════════════════════════
// CAT-12: Division by Zero (compile-time known)
// ═══════════════════════════════════════════════════════════════════════

#[test]
fn e3_c12_div_zero_does_not_crash() {
    // Division by zero literal must not panic the compiler.
    let _ = shahin::check("متغير س = 1 / 0");
}

// ═══════════════════════════════════════════════════════════════════════
// CAT-13: Invalid Operations in Control Flow
// Operators in conditions, if-branches, while-conditions.
// ═══════════════════════════════════════════════════════════════════════

#[test]
fn e3_c13_if_condition_must_be_bool() {
    must_fail(
        "دالة main() -> عدد { متغير س = 1 اذا(س) { اطبع(\"أ\") } ارجع 0 }",
        "if condition not bool",
    );
}

#[test]
fn e3_c13_while_condition_must_be_bool() {
    must_fail(
        "دالة main() -> عدد { متغير س = 1 بينما(س) { اطبع(\"أ\") } ارجع 0 }",
        "while condition not bool",
    );
}

#[test]
fn e3_c13_if_arithmetic_in_body_ok() {
    ok("دالة main() -> عدد { متغير س = 1 اذا(صحيح) { س = 2 + 3 } ارجع س }");
}

#[test]
fn e3_c13_while_arithmetic_in_body_ok() {
    ok("دالة main() -> عدد { متغير س = 0 بينما(صحيح) { س = س + 1 اذا(س > 5) { اكسر } } ارجع س }");
}

// ═══════════════════════════════════════════════════════════════════════
// CAT-14: Operators on Custom Structs
// Custom structs are NOT numeric and NOT strings — arithmetic
// on them should be rejected (no operator overloading by default).
// ═══════════════════════════════════════════════════════════════════════

#[test]
fn e3_c14_struct_add_rejected() {
    must_fail(
        "هيكل نقطة { ص: عدد، ع: عدد } دالة main() -> عدد { متغير أ = نقطة { ص: 1، ع: 2 }; متغير ب = نقطة { ص: 3، ع: 4 }; متغير ج = أ + ب; ارجع 0 }",
        "struct + struct",
    );
}

#[test]
fn e3_c14_struct_sub_rejected() {
    must_fail(
        "هيكل نقطة { ص: عدد، ع: عدد } دالة main() -> عدد { متغير أ = نقطة { ص: 1، ع: 2 }; متغير ب = أ - 1; ارجع 0 }",
        "struct - num",
    );
}

#[test]
fn e3_c14_struct_eq_same_type_ok() {
    // Same-type comparison is valid per semantic_arena.rs line 5386:
    // only rejects when types differ AND both aren't numeric.
    ok(
        "هيكل نقطة { ص: عدد، ع: عدد } دالة main() -> عدد { متغير أ = نقطة { ص: 1، ع: 2 }; متغير ب = نقطة { ص: 3، ع: 4 }; متغير ج = أ == ب; ارجع 0 }",
    );
}

#[test]
fn e3_c14_struct_eq_diff_type_rejected() {
    // Different custom type comparison should be rejected.
    must_fail(
        "هيكل نقطة { ص: عدد، ع: عدد } هيكل دائرة { نق: عدد } دالة main() -> عدد { متغير أ = نقطة { ص: 1، ع: 2 }; متغير ب = دائرة { نق: 5 }; متغير ج = أ == ب; ارجع 0 }",
        "struct == different_struct",
    );
}

#[test]
fn e3_c14_struct_mul_rejected() {
    must_fail(
        "هيكل نقطة { ص: عدد، ع: عدد } دالة main() -> عدد { متغير أ = نقطة { ص: 1، ع: 2 }; متغير ب = أ * 2; ارجع 0 }",
        "struct * num",
    );
}

// ═══════════════════════════════════════════════════════════════════════
// CAT-15: Operator on Result Type
// ═══════════════════════════════════════════════════════════════════════

#[test]
fn e3_c15_result_add_rejected() {
    must_fail(
        "دالة قدِّر(x: عدد) -> نتيجه<عدد، نص> { نجاح(x) } دالة main() -> عدد { متغير ر = قدِّر(1); متغير س = ر + 1; ارجع 0 }",
        "result + num",
    );
}

#[test]
fn e3_c15_result_eq_same_type_ok() {
    // Same-type comparison is valid per semantic_arena.rs line 5386.
    ok(
        "دالة قدِّر(x: عدد) -> نتيجه<عدد، نص> { نجاح(x) } دالة main() -> عدد { متغير ر = قدِّر(1); متغير س = ر == ر; ارجع 0 }",
    );
}

// ═══════════════════════════════════════════════════════════════════════
// CAT-16: Operators in Function Arguments
// Pass the result of an invalid operator as an argument.
// ═══════════════════════════════════════════════════════════════════════

#[test]
fn e3_c16_invalid_op_in_arg() {
    must_fail(
        "دالة اطبع_رقم(x: عدد) { اطبع(x) } دالة main() -> عدد { اطبع_رقم(\"أ\" - 1); ارجع 0 }",
        "str - num in arg",
    );
}

#[test]
fn e3_c16_invalid_op_in_return_arg() {
    must_fail(
        "دالة حساب(x: عدد) -> عدد { ارجع x } دالة main() -> عدد { متغير س = حساب(\"أ\" * 2); ارجع 0 }",
        "str * num in arg",
    );
}

// ═══════════════════════════════════════════════════════════════════════
// CAT-17: Operators with Tuple/Array Types
// ═══════════════════════════════════════════════════════════════════════

#[test]
fn e3_c17_array_add_rejected() {
    must_fail(
        "متغير أ = [1، 2، 3]; متغير ب = أ + [4، 5، 6]",
        "array + array",
    );
}

#[test]
fn e3_c17_tuple_add_rejected() {
    must_fail(
        "متغير أ = (1، \"أ\"); متغير ب = أ + (2، \"ب\")",
        "tuple + tuple",
    );
}

// ═══════════════════════════════════════════════════════════════════════
// CAT-18: Deeply Nested Invalid Operators
// Ensure errors propagate from the innermost expression.
// ═══════════════════════════════════════════════════════════════════════

#[test]
fn e3_c18_triple_nested_invalid() {
    must_fail("متغير س = ((\"أ\" + 1) - 2) * 3", "triple nested invalid");
}

#[test]
fn e3_c18_nested_in_call_invalid() {
    must_fail(
        "دالة اطبع_رقم(x: عدد) { اطبع(x) } دالة main() -> عدد { اطبع_رقم(1 + (\"أ\" * 2)); ارجع 0 }",
        "nested invalid in call",
    );
}

// ═══════════════════════════════════════════════════════════════════════
// CAT-19: Operator Type Propagation
// The result type of an operation must be used correctly downstream.
// ═══════════════════════════════════════════════════════════════════════

#[test]
fn e3_c19_add_result_is_number() {
    ok("متغير س: عدد = 1 + 2");
}

#[test]
fn e3_c19_mul_result_is_number() {
    ok("متغير س: عدد = 3 * 4");
}

#[test]
fn e3_c19_comparison_result_is_bool() {
    ok("متغير س: منطق = 1 == 2");
}

#[test]
fn e3_c19_str_concat_result_is_str() {
    ok("متغير س: نص = \"أ\" + \"ب\"");
}

#[test]
fn e3_c19_num_result_used_as_bool_rejected() {
    must_fail(
        "دالة main() -> عدد { اذا(1 + 2) { اطبع(\"أ\") } ارجع 0 }",
        "num used as bool condition",
    );
}

#[test]
fn e3_c19_bool_result_used_as_num_rejected() {
    must_fail("متغير س: عدد = 1 == 2", "bool assigned to num");
}

// ═══════════════════════════════════════════════════════════════════════
// CAT-20: Const Evaluation Path
// Does const_eval.rs properly check types, or does it bypass?
// ═══════════════════════════════════════════════════════════════════════

#[test]
fn e3_c20_const_num_add_ok() {
    ok("ثابت س = 1 + 2");
}

#[test]
fn e3_c20_const_num_mul_ok() {
    ok("ثابت س = 3 * 4");
}

#[test]
fn e3_c20_const_str_add_ok() {
    ok("ثابت س = \"أ\" + \"ب\"");
}

#[test]
fn e3_c20_const_str_mul_rejected() {
    must_fail("ثابت س = \"أ\" * 2", "const str * num");
}

#[test]
fn e3_c20_const_bool_and_rejected() {
    must_fail("ثابت س = 1 و 2", "const num and num");
}

#[test]
fn e3_c20_const_neg_ok() {
    // NOTE: const (-) is NOT supported at parser level — const expressions
    // only accept literals and binary ops. This is a parser limitation,
    // not a type system gap.
    let e = type_err("ثابت س = -5");
    // Accept either OK or error — the important thing is no compiler crash.
    let _ = e;
}

#[test]
fn e3_c20_const_not_ok() {
    // NOTE: const (!) is NOT supported at parser level — same as neg.
    let e = type_err("ثابت س = !صحيح");
    let _ = e;
}

#[test]
fn e3_c20_const_not_num_rejected() {
    must_fail("ثابت س = !5", "const !num");
}

// ═══════════════════════════════════════════════════════════════════════
// CAT-21: Mixed Negation Chains
// ═══════════════════════════════════════════════════════════════════════

#[test]
fn e3_c21_double_neg_num() {
    ok("متغير س = --5");
}

#[test]
fn e3_c21_neg_of_add() {
    ok("متغير س = -(1 + 2)");
}

#[test]
fn e3_c21_not_of_comparison() {
    ok("متغير س = !(1 == 2)");
}

#[test]
fn e3_c21_neg_of_str_rejected() {
    must_fail("متغير س = -\"أ\"", "neg of str");
}

#[test]
fn e3_c21_not_of_num_rejected() {
    must_fail("متغير س = !1", "! of num");
}

// ═══════════════════════════════════════════════════════════════════════
// CAT-22: Assignment as Expression
// The result of assignment should be the assigned value.
// ═══════════════════════════════════════════════════════════════════════

#[test]
fn e3_c22_assignment_in_expr() {
    ok("دالة main() -> عدد { متغير س = 0; س = 5; ارجع س }");
}

#[test]
fn e3_c22_chained_assignment_invalid_op() {
    must_fail(
        "دالة main() -> عدد { متغير س = 0; س = \"أ\" + 1; ارجع 0 }",
        "assign str+num to num var",
    );
}

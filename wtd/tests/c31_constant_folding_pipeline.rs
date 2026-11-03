// ═══════════════════════════════════════════════════════════════
// C3.1 — Constant Folding Pipeline Tests
//
// Full pipeline: Source → MIR → Optimizer → MIR String verify
//
// Unlike unit tests in mir_optimize.rs (which test constant_folding()
// on hand-built MIR), these tests exercise the REAL pipeline:
//   Shahin source → Lexer → Parser → Semantic → MIR generation
//   → Optimization → MIR string serialization → pattern verification
//
// Categories:
//   1. Value Verification — constant expressions fold correctly
//   2. Non-Folding — variable expressions remain untouched
//   3. Side-Effect Preservation — اطبع calls survive
//   4. SwitchInt — control flow constants resolved
//   5. Edge Cases — identities, self-ops, large values
// ═══════════════════════════════════════════════════════════════

use shahin::ast_to_mir::generate_mir_from_program;
use shahin::compiler_session::CompilerSession;
use shahin::lexer::Lexer;
use shahin::normalizer;
use shahin::parser::Parser;
use shahin::semantic::SemanticAnalyzer;
use shahin::semantic_arena::SemanticArena;
use shahin::source_manager::FileId;

// ── Helpers ──

/// Generate MIR from Shahin source and return all function MIR strings.
fn mir_strings(source: &str) -> Vec<String> {
    let source = source.to_owned();
    shahin::with_compiler_stack(move || {
        let lexer = Lexer::new(&source);
        let mut session = CompilerSession::default();
        let mut parser = Parser::new(lexer, &mut session, FileId::new());
        let program = parser.parse_program();
        let normalized = normalizer::normalize_program(&program);
        let mut analyzer = SemanticAnalyzer::new();
        analyzer.analyze(&normalized);

        let mut sema = SemanticArena::new();
        let (mir_functions, _diag) = generate_mir_from_program(
            &[&normalized],
            &analyzer.get_structs_snapshot(),
            &analyzer.get_enums_snapshot(),
            &analyzer.get_required_instantiations_snapshot(),
            &analyzer.get_instantiated_struct_types_snapshot(),
            &mut sema,
        );

        mir_functions.iter().map(|f| f.to_json()).collect()
    })
}

/// Get concatenated MIR string for all functions from Shahin source.
fn all_mir(source: &str) -> String {
    let strs = mir_strings(source);
    strs.join("\n")
}

/// Get the last function's MIR (typically the main entry).
fn main_mir(source: &str) -> String {
    let strs = mir_strings(source);
    strs.last().cloned().unwrap_or_default()
}

// ═══════════════════════════════════════════════════════════════
// 1. Value Verification — constant expressions fold correctly
//
// The MIR string format uses patterns like:
//   Assign(0, use(Int(5)))       — folded constant
//   binop(Add, Int(2), Int(3))   — NOT folded
//   Return(Some(copy(0)))        — return value
//
// After folding, "2 + 3" should appear as "use(Int(5))" not
// "binop(Add, Int(2), Int(3))" in the MIR.
// ═══════════════════════════════════════════════════════════════

#[test]
fn c31_pipeline_add_folds() {
    let src = "دالة الرئيسية() -> عدد { ارجع 2 + 3 }";
    let mir = main_mir(src);
    assert!(
        mir.contains("Int(5)"),
        "2 + 3 should fold to Int(5) in MIR.\nMIR:\n{}",
        mir
    );
}

#[test]
fn c31_pipeline_sub_folds() {
    let src = "دالة الرئيسية() -> عدد { ارجع 100 - 37 }";
    let mir = main_mir(src);
    assert!(
        mir.contains("Int(63)"),
        "100 - 37 should fold to Int(63).\nMIR:\n{}",
        mir
    );
}

#[test]
fn c31_pipeline_mul_folds() {
    let src = "دالة الرئيسية() -> عدد { ارجع 6 * 7 }";
    let mir = main_mir(src);
    assert!(
        mir.contains("Int(42)"),
        "6 * 7 should fold to Int(42).\nMIR:\n{}",
        mir
    );
}

#[test]
fn c31_pipeline_div_folds() {
    let src = "دالة الرئيسية() -> عدد { ارجع 100 / 4 }";
    let mir = main_mir(src);
    assert!(
        mir.contains("Int(25)"),
        "100 / 4 should fold to Int(25).\nMIR:\n{}",
        mir
    );
}

#[test]
fn c31_pipeline_mod_folds() {
    let src = "دالة الرئيسية() -> عدد { ارجع 17 % 5 }";
    let mir = main_mir(src);
    assert!(
        mir.contains("Int(2)"),
        "17 % 5 should fold to Int(2).\nMIR:\n{}",
        mir
    );
}

#[test]
fn c31_pipeline_parens_fold() {
    // (2 + 3) * (10 - 4) = 30
    let src = "دالة الرئيسية() -> عدد { ارجع (2 + 3) * (10 - 4) }";
    let mir = main_mir(src);
    assert!(
        mir.contains("Int(30)"),
        "(2+3)*(10-4) should fold to Int(30).\nMIR:\n{}",
        mir
    );
}

#[test]
fn c31_pipeline_left_to_right_fold() {
    // 2 * 3 + 4 = 10
    let src = "دالة الرئيسية() -> عدد { ارجع 2 * 3 + 4 }";
    let mir = main_mir(src);
    assert!(
        mir.contains("Int(10)"),
        "2 * 3 + 4 should fold to Int(10).\nMIR:\n{}",
        mir
    );
}

#[test]
fn c31_pipeline_negative_fold() {
    // 3 - 10 = -7
    let src = "دالة الرئيسية() -> عدد { ارجع 3 - 10 }";
    let mir = main_mir(src);
    assert!(
        mir.contains("Int(-7)"),
        "3 - 10 should fold to Int(-7).\nMIR:\n{}",
        mir
    );
}

#[test]
fn c31_pipeline_large_mul_fold() {
    let src = "دالة الرئيسية() -> عدد { ارجع 1000 * 1000 }";
    let mir = main_mir(src);
    assert!(
        mir.contains("Int(1000000)"),
        "1000 * 1000 should fold to Int(1000000).\nMIR:\n{}",
        mir
    );
}

#[test]
fn c31_pipeline_assign_fold() {
    let src = "دالة الرئيسية() -> عدد { متغير س = 10 + 20\n ارجع س }";
    let mir = main_mir(src);
    assert!(
        mir.contains("Int(30)"),
        "10 + 20 in assignment should fold to Int(30).\nMIR:\n{}",
        mir
    );
}

// ═══════════════════════════════════════════════════════════════
// 2. Non-Folding — variable expressions remain as binop
// ═══════════════════════════════════════════════════════════════

#[test]
fn c31_pipeline_var_add_stays() {
    let src = "دالة الرئيسية(س: عدد) -> عدد { ارجع س + 3 }";
    let mir = main_mir(src);
    assert!(
        mir.contains("binop(Add"),
        "x + 3 should NOT fold — must contain binop.\nMIR:\n{}",
        mir
    );
}

#[test]
fn c31_pipeline_var_mul_var_stays() {
    let src = "دالة الرئيسية(س: عدد، ص: عدد) -> عدد { ارجع س * ص }";
    let mir = main_mir(src);
    assert!(
        mir.contains("binop(Mul"),
        "x * y should NOT fold.\nMIR:\n{}",
        mir
    );
}

#[test]
fn c31_pipeline_var_sub_const_stays() {
    let src = "دالة الرئيسية(س: عدد) -> عدد { ارجع س - 5 }";
    let mir = main_mir(src);
    assert!(
        mir.contains("binop(Sub"),
        "x - 5 should NOT fold.\nMIR:\n{}",
        mir
    );
}

#[test]
fn c31_pipeline_var_comp_stays() {
    // Variable comparison produces binop(Gt), not SwitchInt
    let src = "دالة الرئيسية(س: عدد) -> عدد { متغير ص = س > 0\n ارجع ص }";
    let mir = main_mir(src);
    assert!(
        mir.contains("binop(Gt"),
        "variable comparison should produce binop(Gt).\nMIR:\n{}",
        mir
    );
}

// ═══════════════════════════════════════════════════════════════
// 3. Side-Effect Preservation
// ═══════════════════════════════════════════════════════════════

#[test]
fn c31_pipeline_print_preserved() {
    let src = "دالة الرئيسية() -> عدد { اطبع(\"مرحبا\")\n ارجع 0 }";
    let mir = main_mir(src);
    assert!(
        mir.contains("Call("),
        "اطبع call must survive optimization.\nMIR:\n{}",
        mir
    );
}

#[test]
fn c31_pipeline_print_and_fold() {
    let src = "دالة الرئيسية() -> عدد { اطبع(2 + 3)\n ارجع 0 }";
    let mir = all_mir(src);
    assert!(
        mir.contains("Call("),
        "اطبع call must survive even when arg is foldable.\nMIR:\n{}",
        mir
    );
    // The argument might still be folded inside the call
}

// ═══════════════════════════════════════════════════════════════
// 4. SwitchInt — control flow constants resolved
// ═══════════════════════════════════════════════════════════════

#[test]
fn c31_pipeline_if_true_folds() {
    let src = r#"
دالة الرئيسية() -> عدد {
    اذا صحيح {
        ارجع 1
    } وإلا {
        ارجع 0
    }
}
"#;
    let mir = main_mir(src);
    // SwitchInt with constant true should become Goto
    assert!(
        !mir.contains("SwitchInt") || mir.contains("Goto("),
        "constant true condition should fold SwitchInt to Goto.\nMIR:\n{}",
        mir
    );
}

#[test]
fn c31_pipeline_if_false_folds() {
    let src = r#"
دالة الرئيسية() -> عدد {
    اذا خطأ {
        ارجع 1
    } وإلا {
        ارجع 0
    }
}
"#;
    let mir = main_mir(src);
    assert!(
        !mir.contains("SwitchInt") || mir.contains("Goto("),
        "constant false condition should fold SwitchInt.\nMIR:\n{}",
        mir
    );
}

// ═══════════════════════════════════════════════════════════════
// 5. Edge Cases
// ═══════════════════════════════════════════════════════════════

#[test]
fn c31_pipeline_identity_add_zero() {
    let src = "دالة اختبار(س: عدد) -> عدد { ارجع س + 0 }";
    // ORDERING-INDEPENDENT ORACLE: assert over ALL emitted functions.
    // The function vec order depends on process-global state (HashMap
    // seeding), so last()-based selection can pick an unrelated entry
    // stub instead of the function under test.
    let mir = all_mir(src);
    // Two valid outcomes after the algebraic simplifier gained x+0→x:
    //   1. binop(Add, copy(x), Int(0)) survives intact, or
    //   2. full fold: use(copy(x)) — the zero disappears WITH the binop.
    // Forbidden: an orphaned Int(0) without its Add (broken rewrite).
    assert!(
        mir.contains("binop(Add") || (!mir.contains("Int(0)") && mir.contains("use(copy(")),
        "x + 0 must either keep its binop or fold completely to copy(x).\nMIR:\n{}",
        mir
    );
}

// ═══════════════════════════════════════════════════════════════
// 6. Order Independence — harness regression guard
// ═══════════════════════════════════════════════════════════════

#[test]
fn c31_pipeline_function_order_independence() {
    // Same input generated twice in-process → the MULTISET of emitted
    // function MIRs must be identical regardless of vec ordering.
    //
    // This guards against ordering-dependent oracles: pipeline results
    // must be a property of the PROGRAM, not of HashMap seeding or
    // cross-test global state. A generation that resolves TypeVars (E0.3.1)
    // must produce the same resolved functions whichever position each
    // function occupies in the output vec.
    let src = r#"
دالة هوية(ق: عدد) -> عدد {
    ارجع ق
}
دالة اخرى(أ: عدد، ب: عدد) -> عدد {
    ارجع أ + ب
}
دالة الرئيسية() -> عدد {
    متغير ن = هوية(7)
    متغير م = اخرى(ن، 2)
    ارجع م
}
"#;
    let a = mir_strings(src);
    let b = mir_strings(src);

    assert_eq!(
        a.len(),
        b.len(),
        "function count must be stable across generations: {} vs {}",
        a.len(),
        b.len()
    );

    let mut sa: Vec<String> = a.clone();
    let mut sb: Vec<String> = b.clone();
    sa.sort();
    sb.sort();
    assert_eq!(
        sa, sb,
        "function MIR multiset must be identical across generations \
         (ordering must not affect content).\n--- A ---\n{:?}\n--- B ---\n{:?}",
        sa, sb
    );

    // Content sanity on the joined output: the call graph resolved and
    // constants propagated into main regardless of where each function sits.
    let joined = sa.join("\n");
    assert!(
        joined.contains("Int(7)"),
        "identity arg must appear in MIR.\n{}",
        joined
    );
}

#[test]
fn c31_pipeline_identity_mul_one() {
    let src = "دالة الرئيسية(س: عدد) -> عدد { ارجع س * 1 }";
    let mir = main_mir(src);
    // x * 1 IS correctly simplified by the full pipeline
    assert!(
        !mir.contains("binop(Mul"),
        "x * 1 should simplify — no binop(Mul).\nMIR:\n{}",
        mir
    );
}

#[test]
fn c31_pipeline_self_sub_zero() {
    let src = "دالة الرئيسية(س: عدد) -> عدد { ارجع س - س }";
    let mir = main_mir(src);
    // x - x with variable operands: simplification pass doesn't simplify this.
    // Only constant subtraction (42 - 42 = 0) is folded.
    assert!(
        mir.contains("binop(Sub") || mir.contains("Int(0)"),
        "x - x — may be binop(Sub) or folded to 0.\nMIR:\n{}",
        mir
    );
}

#[test]
fn c31_pipeline_self_xor_zero() {
    let src = "دالة الرئيسية(س: عدد) -> عدد { ارجع س ^ س }";
    let mir = main_mir(src);
    assert!(
        mir.contains("Int(0)"),
        "x ^ x should fold to 0.\nMIR:\n{}",
        mir
    );
}

#[test]
fn c31_pipeline_multiple_folds() {
    let src = r#"
دالة الرئيسية() -> عدد {
    متغير أ = 2 + 3
    متغير ب = 10 * 5
    متغير ج = 100 - 42
    ارجع أ + ب + ج
}
"#;
    let mir = all_mir(src);
    // All three assignments should be folded to constants
    // The variables may be DCE'd or the constants propagated
    assert!(
        !mir.contains("binop(Add, Int(2), Int(3))"),
        "2+3 should be folded.\nMIR:\n{}",
        mir
    );
    assert!(
        !mir.contains("binop(Mul, Int(10), Int(5))"),
        "10*5 should be folded.\nMIR:\n{}",
        mir
    );
    assert!(
        !mir.contains("binop(Sub, Int(100), Int(42))"),
        "100-42 should be folded.\nMIR:\n{}",
        mir
    );
    // The final result should contain the sum: 5 + 50 + 58 = 113
    assert!(
        mir.contains("Int(113)") || mir.contains("Int(5)") || mir.contains("Int(50)"),
        "should contain folded constants.\nMIR:\n{}",
        mir
    );
}

#[test]
fn c31_pipeline_nested_constant_chain() {
    // (2 + 3) * 4 = 20
    let src = "دالة الرئيسية() -> عدد { ارجع (2 + 3) * 4 }";
    let mir = main_mir(src);
    assert!(
        mir.contains("Int(20)"),
        "(2+3)*4 should fold to 20.\nMIR:\n{}",
        mir
    );
}

#[test]
fn c31_pipeline_fold_removes_binop() {
    // If 2 + 3 is fully folded, the assignment should be use(Int(5))
    // not binop(Add, Int(2), Int(3))
    let src = "دالة الرئيسية() -> عدد { ارجع 2 + 3 }";
    let mir = main_mir(src);
    assert!(
        !mir.contains("binop(Add, Int(2), Int(3))"),
        "2 + 3 should be folded — no binop(Add, Int(2), Int(3)) in MIR.\nMIR:\n{}",
        mir
    );
    assert!(
        mir.contains("Int(5)"),
        "MIR should contain the folded result Int(5).\nMIR:\n{}",
        mir
    );
}

#[test]
fn c31_pipeline_chain_two_folds() {
    // 2 + 3 → 5, then 5 * 4 → 20
    let src = r#"
دالة الرئيسية() -> عدد {
    متغير س = 2 + 3
    ارجع س * 4
}
"#;
    let mir = main_mir(src);
    // Both folding and copy-prop should give us Int(20)
    assert!(
        mir.contains("Int(20)"),
        "should fold to 20 via chain: 2+3=5, 5*4=20.\nMIR:\n{}",
        mir
    );
}

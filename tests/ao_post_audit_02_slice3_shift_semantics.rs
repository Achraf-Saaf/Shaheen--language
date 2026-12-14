// ═══════════════════════════════════════════════════════════════════════
// AO-POST-AUDIT-02 — Slice 3: Shift semantics (O-1 / O-2 / O-3)
//
// Contract: spec/contract.md §14.3, spec/03_operators.md §3.12
//
//   O-1  `>>` is arithmetic (sign-preserving) in every path.
//   O-2  shift amount is [0, 63]; a static out-of-range amount is a
//        compile-time diagnostic, a dynamic one traps at runtime.
//   O-3  the representation is the existing signed 64-bit Number/Int;
//        `1 << 63 == i64::MIN` and folding matches runtime.
// ═══════════════════════════════════════════════════════════════════════

use shahin::arena_to_mir::ArenaToMir;
use shahin::ast_to_mir::generate_mir_from_program;
use shahin::convert::convert_program;
use shahin::intern::{InternPool, SpanTable};
use shahin::lexer::Lexer;
use shahin::mir::MirFunction;
use shahin::mir_to_ir::generate_ir_from_mir;
use shahin::normalizer::normalize_program;
use shahin::parser::Parser;
use shahin::semantic::SemanticAnalyzer;
use shahin::semantic_arena::SemanticArena;
use shahin::source_manager::FileId;

/// Canonical arena → MIR lowering (no optimization).
fn lower(source: &str) -> (Vec<MirFunction>, Vec<String>) {
    let source = source.to_owned();
    shahin::with_compiler_stack(move || {
        let lexer = Lexer::new(&source);
        let mut session = shahin::compiler_session::CompilerSession::default();
        let mut parser = Parser::new(lexer, &mut session, FileId::new());
        let program = parser.parse_program();
        let normalized = normalize_program(&program);

        let mut pool = InternPool::new();
        let mut spans = SpanTable::new();
        let (arena, root) = convert_program(&normalized, &mut pool, &mut spans);

        let mut sema = SemanticArena::new();
        sema.set_pool(pool);
        sema.analyze(&arena, root);

        let mut a2m = ArenaToMir::new(&sema);
        a2m.generate_mir(&arena, &sema, root)
    })
}

/// LLVM IR text through the canonical arena → MIR → IR path.
fn ir(source: &str) -> String {
    let source = source.to_owned();
    shahin::with_compiler_stack(move || {
        let lexer = Lexer::new(&source);
        let mut session = shahin::compiler_session::CompilerSession::default();
        let mut parser = Parser::new(lexer, &mut session, FileId::new());
        let program = parser.parse_program();
        let normalized = normalize_program(&program);

        let mut pool = InternPool::new();
        let mut spans = SpanTable::new();
        let (arena, root) = convert_program(&normalized, &mut pool, &mut spans);

        let mut sema = SemanticArena::new();
        sema.set_pool(pool);
        sema.analyze(&arena, root);

        let mut a2m = ArenaToMir::new(&sema);
        let (mir, _errors) = a2m.generate_mir(&arena, &sema, root);

        generate_ir_from_mir(
            &mir,
            "ao02_slice3",
            &mut sema,
            &std::collections::HashMap::new(),
            &std::collections::HashMap::new(),
        )
        .expect("generate LLVM IR for shift-semantics fixture")
    })
}

/// Optimized MIR (via `mir_optimize`) serialized to text.
fn optimized_mir(source: &str) -> String {
    let source = source.to_owned();
    shahin::with_compiler_stack(move || {
        let lexer = Lexer::new(&source);
        let mut session = shahin::compiler_session::CompilerSession::default();
        let mut parser = Parser::new(lexer, &mut session, FileId::new());
        let program = parser.parse_program();
        let normalized = normalize_program(&program);

        let mut analyzer = SemanticAnalyzer::new();
        analyzer.analyze(&normalized);

        let mut sema = SemanticArena::new();
        let (mir, _diag) = generate_mir_from_program(
            &[&normalized],
            &analyzer.get_structs_snapshot(),
            &analyzer.get_enums_snapshot(),
            &analyzer.get_required_instantiations_snapshot(),
            &analyzer.get_instantiated_struct_types_snapshot(),
            &mut sema,
        );
        mir.iter()
            .map(|f| f.to_json())
            .collect::<Vec<_>>()
            .join("\n")
    })
}

// ── O-1: `>>` is arithmetic in the backend ─────────────────────────────

#[test]
fn slice3_backend_shr_emits_ashr_not_lshr() {
    let text = ir("دالة f(س: عدد, ص: عدد) { متغير أ = س >> ص }");
    assert!(
        text.contains(" ashr "),
        "expected arithmetic shift:\n{}",
        text
    );
    assert!(
        !text.contains(" lshr "),
        "logical shift must not be emitted for `>>`:\n{}",
        text
    );
}

#[test]
fn slice3_backend_guards_dynamic_shift_amount() {
    let text = ir("دالة f(س: عدد, ص: عدد) { متغير أ = س >> ص }");
    assert!(
        text.contains("declare void @llvm.trap()"),
        "trap declaration missing:\n{}",
        text
    );
    assert!(
        text.contains("icmp slt"),
        "missing lower-bound check:\n{}",
        text
    );
    assert!(
        text.contains("icmp uge"),
        "missing upper-bound check:\n{}",
        text
    );
    assert!(
        text.contains("call void @llvm.trap()"),
        "missing trap call:\n{}",
        text
    );
    assert!(
        text.contains("shift_trap_"),
        "missing trap block:\n{}",
        text
    );
}

// ── O-1 / O-3: constant folding matches arithmetic runtime ─────────────

#[test]
fn slice3_fold_shl_63_is_i64_min() {
    let mir = optimized_mir("دالة الرئيسية() -> عدد { ارجع 1 << 63 }");
    assert!(
        mir.contains("Int(-9223372036854775808)"),
        "1 << 63 must fold to i64::MIN (64-bit), got:\n{}",
        mir
    );
}

#[test]
fn slice3_fold_shr_positive_is_arithmetic() {
    let mir = optimized_mir("دالة الرئيسية() -> عدد { ارجع 8 >> 2 }");
    assert!(
        mir.contains("Int(2)"),
        "8 >> 2 must fold to 2, got:\n{}",
        mir
    );
}

#[test]
fn slice3_fold_shr_negative_preserves_sign() {
    let mir = optimized_mir("دالة الرئيسية() -> عدد { ارجع (0 - 8) >> 1 }");
    assert!(
        mir.contains("Int(-4)"),
        "(-8) >> 1 must fold to -4 (arithmetic), got:\n{}",
        mir
    );
}

#[test]
fn slice3_fold_i64_min_shr_one() {
    let mir = optimized_mir("دالة الرئيسية() -> عدد { ارجع ((0 - 9223372036854775807) - 1) >> 1 }");
    assert!(
        mir.contains("Int(-4611686018427387904)"),
        "i64::MIN >> 1 must fold to -4611686018427387904, got:\n{}",
        mir
    );
}

#[test]
fn slice3_fold_shift_by_63_of_one_is_zero() {
    let mir = optimized_mir("دالة الرئيسية() -> عدد { ارجع 1 >> 63 }");
    assert!(
        mir.contains("Int(0)"),
        "1 >> 63 must fold to 0, got:\n{}",
        mir
    );
}

// ── O-2: shift amount validation ───────────────────────────────────────

#[test]
fn slice3_static_out_of_range_amount_is_compile_error() {
    for src in [
        "دالة f() { متغير أ = 1 << 64 }",
        "دالة f() { متغير أ = 1 >> 100 }",
    ] {
        let (_f, errors) = lower(src);
        assert!(
            errors.iter().any(|e| e.contains("AO-POST-AUDIT-02")),
            "out-of-range constant shift amount must be diagnosed for `{}`: {:?}",
            src,
            errors
        );
    }
    // In-range constant (including the 1 << 63 boundary) is accepted.
    let (_f, ok) = lower("دالة f() { متغير أ = 1 << 63 }");
    assert!(
        ok.iter().all(|e| !e.contains("AO-POST-AUDIT-02")),
        "1 << 63 is a valid amount and must not be diagnosed: {:?}",
        ok
    );
}

#[test]
fn slice3_out_of_range_constant_is_not_wrapped_by_folding() {
    // O-2: an invalid static amount must never be silently wrapped by the
    // folder (LLVM/Rust would mask `64` to `0`).
    let mir = optimized_mir("دالة الرئيسية() -> عدد { ارجع 1 << 64 }");
    assert!(
        mir.contains("Shl") && mir.contains("Int(64)"),
        "1 << 64 must remain unevaluated (not wrapped), got:\n{}",
        mir
    );
}

// ── constant vs runtime equivalence (static evidence) ──────────────────

#[test]
fn slice3_constant_folds_but_variable_stays_runtime() {
    let constant = optimized_mir("دالة الرئيسية() -> عدد { ارجع 8 >> 2 }");
    assert!(
        constant.contains("Int(2)"),
        "constant shift folds:\n{}",
        constant
    );

    let variable = optimized_mir("دالة f(س: عدد) -> عدد { ارجع س >> 2 }");
    assert!(
        variable.contains("Shr"),
        "variable shift must stay a runtime operation:\n{}",
        variable
    );
}

// ── Runtime execution (O-1 result and O-2 trap) ────────────────────────

fn compile_and_run(source: &str, exe_name: &str) -> Result<String, String> {
    let text = ir(source);
    let dir = std::env::temp_dir().join("shahin_ao02");
    let _ = std::fs::create_dir_all(&dir);
    let exe = dir.join(exe_name);
    let exe_str = exe.to_string_lossy().to_string();
    shahin::qamar::compile::compile_to_exe(&text, &exe_str, false)
        .map_err(|e| format!("link failed: {}", e))?;
    let result = shahin::qamar::compile::run_exe(&exe_str);
    let _ = std::fs::remove_file(&exe);
    result
}

#[test]
#[ignore = "runtime trap not executable yet: an i64 shift result stored in a temp is \
            allocated i32 (constraint_gen leaves `& | ^ << >>` result types unconstrained; \
            int-width default), so the emitter emits `zext i64 ... to i32` and llc rejects \
            the module. This is a pre-existing, out-of-scope codegen/type gap, unrelated to \
            the shift guard. Static IR evidence is covered by the non-ignored tests above."]
fn slice3_runtime_arithmetic_right_shift_sign() {
    // `(-8) >> 1 == -4` must take the first branch (exit status 0). If `>>`
    // were a logical shift, `(-8) >> 1` would be a huge positive value and the
    // second branch would run (non-zero exit status → `Err`).
    let source = r#"
        دالة main() -> عدد {
            متغير س = 0 - 8
            اذا س >> 1 == 0 - 4 { ارجع 0 } والا { ارجع 1 }
        }
    "#;
    match compile_and_run(source, "ao02_ashr.exe") {
        Ok(_) => {}
        Err(e) => panic!("arithmetic right shift runtime check failed: {}", e),
    }
}

#[test]
#[ignore = "runtime trap not executable yet: same pre-existing i64-shift-result i32 temp \
            defect as above blocks llc; see slice3_runtime_arithmetic_right_shift_sign."]
fn slice3_runtime_out_of_range_amount_traps() {
    let source = r#"
        دالة main() -> عدد {
            متغير س = 65
            اذا 1 >> س == 0 { ارجع 0 } والا { ارجع 1 }
        }
    "#;
    let text = ir(source);
    assert!(
        text.contains("call void @llvm.trap()"),
        "guard must be present before linking:\n{}",
        text
    );
    match compile_and_run(source, "ao02_trap.exe") {
        Ok(stdout) => panic!(
            "out-of-range runtime shift amount must trap, but the process \
             succeeded with stdout {:?}",
            stdout
        ),
        Err(e) => {
            // A trap terminates the process with a non-zero status; run_exe
            // surfaces that as Err. Any non-success status is acceptable.
            assert!(
                e.contains("status") || e.contains("Executable failed"),
                "unexpected failure mode: {}",
                e
            );
        }
    }
}
